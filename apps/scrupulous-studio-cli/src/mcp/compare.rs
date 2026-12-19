use std::collections::BTreeMap;

use scrupulous_studio_doc::{Document, Scene};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Page, library::Library, search::clip};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CompareArgs {
    before: String,
    after: String,
    #[serde(default)]
    match_by: MatchBy,
    page: Option<Page>,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum MatchBy {
    #[default]
    Heading,
    Id,
}

#[derive(Eq, Ord, PartialEq, PartialOrd)]
enum SceneKey {
    Heading(String, usize),
    Id(u64),
}

pub(super) fn compare(library: &Library, args: CompareArgs) -> Result<Value, String> {
    if args.before == args.after {
        return Err("Choose two different screenplay IDs from screenplay_list.".into());
    }
    let page = args.page.unwrap_or_default().validate()?;
    let before = library.select(Some(&args.before))?;
    let after = library.select(Some(&args.after))?;
    let (original, before_version) = before.snapshot()?;
    let (revised, after_version) = after.snapshot()?;
    let original_scenes = original.scenes();
    let revised_scenes = revised.scenes();
    let original_keys = scene_keys(&original_scenes, args.match_by);
    let revised_keys = scene_keys(&revised_scenes, args.match_by);
    let original_positions: BTreeMap<_, _> = original_keys
        .iter()
        .enumerate()
        .map(|(i, key)| (key, i))
        .collect();
    let revised_positions: BTreeMap<_, _> = revised_keys
        .iter()
        .enumerate()
        .map(|(i, key)| (key, i))
        .collect();
    let original_match_order: BTreeMap<_, _> = original_keys
        .iter()
        .filter(|key| revised_positions.contains_key(key))
        .enumerate()
        .map(|(rank, key)| (key, rank))
        .collect();

    let mut changes = Vec::new();
    let mut added = 0;
    let mut removed = 0;
    let mut changed = 0;
    let mut unchanged = 0;
    let mut matched_rank = 0;
    for (index, (key, scene)) in revised_keys.iter().zip(&revised_scenes).enumerate() {
        let Some(&prior_index) = original_positions.get(key) else {
            added += 1;
            changes.push(json!({"status": "added", "after": scene_reference(scene, index)}));
            continue;
        };
        let before_scene = &original_scenes[prior_index];
        let mut fields = changed_fields(&original, before_scene, &revised, scene);
        if original_match_order.get(key) != Some(&matched_rank) {
            fields.push("relative_order");
        }
        matched_rank += 1;
        if fields.is_empty() {
            unchanged += 1;
        } else {
            changed += 1;
            changes.push(json!({
                "status": "changed",
                "before": scene_reference(before_scene, prior_index),
                "after": scene_reference(scene, index),
                "fields": fields,
            }));
        }
    }
    for (index, (key, scene)) in original_keys.iter().zip(&original_scenes).enumerate() {
        if !revised_positions.contains_key(key) {
            removed += 1;
            changes.push(json!({"status": "removed", "before": scene_reference(scene, index)}));
        }
    }

    let range = page.range(changes.len());
    let document_changes: Vec<_> = [
        (
            original.title_page != revised.title_page
                || original.include_title_page != revised.include_title_page,
            "title_page",
        ),
        (
            original.story_embryo != revised.story_embryo,
            "story_embryo",
        ),
        (original.notes != revised.notes, "notes"),
        (original.beats != revised.beats, "beats"),
        (original.tags != revised.tags, "tags"),
        (original.production != revised.production, "production"),
        (original.schedule != revised.schedule, "schedule"),
        (original.revisions != revised.revisions, "revision_sets"),
    ]
    .into_iter()
    .filter_map(|(changed, field)| changed.then_some(field))
    .collect();
    let mut result = json!({
        "before": {"screenplay_id": before.id, "title": clip(before.title(&original), 160), "source_version": before_version},
        "after": {"screenplay_id": after.id, "title": clip(after.title(&revised), 160), "source_version": after_version},
        "document_changes": document_changes,
        "match_by": match args.match_by { MatchBy::Heading => "heading", MatchBy::Id => "id" },
        "summary": {"added": added, "removed": removed, "changed": changed, "unchanged": unchanged},
        "changes": changes[range.clone()],
    });
    page.report(&mut result, range, changes.len());
    Ok(result)
}

fn scene_keys(scenes: &[Scene], method: MatchBy) -> Vec<SceneKey> {
    let mut occurrences = BTreeMap::<String, usize>::new();
    scenes
        .iter()
        .map(|scene| match method {
            MatchBy::Heading => {
                let heading = scene
                    .heading
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_lowercase();
                let occurrence = occurrences.entry(heading.clone()).or_default();
                *occurrence += 1;
                SceneKey::Heading(heading, *occurrence)
            }
            MatchBy::Id => SceneKey::Id(scene.id),
        })
        .collect()
}

fn changed_fields(
    original: &Document,
    before: &Scene,
    revised: &Document,
    after: &Scene,
) -> Vec<&'static str> {
    let original_body = &original.paragraphs[before.start + 1..before.end];
    let revised_body = &revised.paragraphs[after.start + 1..after.end];
    let same_body = original_body.len() == revised_body.len()
        && original_body.iter().zip(revised_body).all(|(left, right)| {
            left.kind == right.kind
                && left.text == right.text
                && left.style == right.style
                && left.style_ranges == right.style_ranges
                && left.format_override == right.format_override
                && left.dual == right.dual
        });
    [
        (before.heading != after.heading, "heading"),
        (!same_body, "body"),
        (before.synopsis != after.synopsis, "synopsis"),
        (
            original.paragraphs[before.start].scene_number
                != revised.paragraphs[after.start].scene_number,
            "assigned_scene_number",
        ),
        (before.omitted != after.omitted, "omission"),
        (before.color != after.color, "color"),
        (
            original.production.get(&before.id) != revised.production.get(&after.id),
            "production",
        ),
        (
            original.scene_mappings.get(&before.id) != revised.scene_mappings.get(&after.id),
            "scene_mapping",
        ),
    ]
    .into_iter()
    .filter_map(|(changed, field)| changed.then_some(field))
    .collect()
}

fn scene_reference(scene: &Scene, index: usize) -> Value {
    json!({"scene_id": scene.id, "position": index + 1, "number": clip(&scene.number, 32), "heading": clip(&scene.heading, 160)})
}
