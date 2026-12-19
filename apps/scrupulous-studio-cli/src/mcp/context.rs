//! Focused, paginated screenplay context for agents and terminal clients.

use std::collections::{BTreeMap, BTreeSet};

use rmcp::model::Tool;
use scrupulous_studio_doc::{Document, Element, Id, Scene, character_name};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{Page, library::Library, parse, tool};

pub(super) const METADATA: &str = "screenplay_metadata";
pub(super) const PARAGRAPHS: &str = "screenplay_paragraphs";
pub(super) const DIALOGUE: &str = "screenplay_dialogue";
pub(super) const NOTES: &str = "screenplay_notes";
pub(super) const BEATS: &str = "screenplay_beats";
pub(super) const PRODUCTION: &str = "screenplay_production";
pub(super) const SCHEDULE: &str = "screenplay_schedule";
pub(super) const PAGES: &str = "screenplay_pages";

pub(super) const NAMES: &[&str] = &[
    METADATA, PARAGRAPHS, DIALOGUE, NOTES, BEATS, PRODUCTION, SCHEDULE, PAGES,
];

pub(super) fn tools(screenplay: &Value, scene: &Value, page: &Value) -> Vec<Tool> {
    let mut page_layout = page.clone();
    page_layout["properties"]["limit"]["default"] = json!(5);
    let kind =
        crate::screenplay_json_schema()["properties"]["paragraphs"]["items"]["properties"]["kind"]
            .clone();
    let argument = json!({"type": "string", "minLength": 1, "maxLength": 256});
    vec![
        tool(
            METADATA,
            "Screenplay metadata",
            "Get title, author, language, counts, planning status, and the source version hash. Use this before editing or paging through a draft.",
            json!({"screenplay_id": screenplay}),
            &[],
            true,
        ),
        tool(
            PARAGRAPHS,
            "Read or search screenplay paragraphs",
            "Read ordered typed paragraphs from the complete screenplay, including text outside scenes. Filter by scene, paragraph ID, element kind or case-insensitive literal text. Results contain stable IDs and scene context.",
            json!({"screenplay_id": screenplay, "scene_id": scene, "paragraph_id": {"type": "integer", "minimum": 1}, "kind": kind,
                "query": argument, "page": page, "text_page": {"type": "object", "description": "Read a Unicode-scalar slice of one paragraph’s text. Requires paragraph_id.", "additionalProperties": false, "properties": {"offset": {"type": "integer", "minimum": 0, "default": 0}, "limit": {"type": "integer", "minimum": 1, "maximum": 20000, "default": 4000}}}}),
            &[],
            true,
        ),
        tool(
            DIALOGUE,
            "Read character dialogue",
            "Read dialogue paragraphs in screenplay order, with normalized speaker names, raw cues, parentheticals and stable IDs. Filter by character or scene. Omitted scenes are excluded unless requested.",
            json!({"screenplay_id": screenplay, "scene_id": scene, "character": argument, "include_omitted": {"type": "boolean", "default": false}, "page": page}),
            &[],
            true,
        ),
        tool(
            NOTES,
            "Read screenplay notes",
            "Read notes across a draft, including their paragraph and scene IDs. Filter by scene or resolved status to review outstanding feedback.",
            json!({"screenplay_id": screenplay, "scene_id": scene, "resolved": {"type": "boolean"}, "page": page}),
            &[],
            true,
        ),
        tool(
            BEATS,
            "Read screenplay beats",
            "Read story beat cards, including linked scene IDs and unlinked beats. Filter by scene when needed.",
            json!({"screenplay_id": screenplay, "scene_id": scene, "page": page}),
            &[],
            true,
        ),
        tool(
            PRODUCTION,
            "Read scene production breakdown",
            "Read scene locations, cast, production properties and tagged items. Includes omitted scenes and distinguishes unset production metadata.",
            json!({"screenplay_id": screenplay, "scene_id": scene, "page": page}),
            &[],
            true,
        ),
        tool(
            SCHEDULE,
            "Read shooting schedule",
            "Read the saved shooting schedule, including breaks, shooting day, duration and linked scene details.",
            json!({"screenplay_id": screenplay, "page": page}),
            &[],
            true,
        ),
        tool(
            PAGES,
            "Read printed screenplay pages",
            "Read pages from Scrupulous print pagination, including page labels, rendered lines and source paragraph IDs. Use small page limits for context; offset is the zero-based physical page index.",
            json!({"screenplay_id": screenplay, "page": page_layout}),
            &[],
            true,
        ),
    ]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MetadataArgs {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PageArgs {
    page: Option<Page>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SceneArgs {
    scene_id: Option<Id>,
    page: Option<Page>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ParagraphArgs {
    scene_id: Option<Id>,
    paragraph_id: Option<Id>,
    kind: Option<Element>,
    query: Option<String>,
    page: Option<Page>,
    text_page: Option<TextPage>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct TextPage {
    offset: usize,
    limit: usize,
}

impl Default for TextPage {
    fn default() -> Self {
        Self {
            offset: 0,
            limit: 4000,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DialogueArgs {
    scene_id: Option<Id>,
    character: Option<String>,
    #[serde(default)]
    include_omitted: bool,
    page: Option<Page>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NotesArgs {
    scene_id: Option<Id>,
    resolved: Option<bool>,
    page: Option<Page>,
}

pub(super) fn call(
    library: &Library,
    name: &str,
    mut args: Map<String, Value>,
) -> Result<Value, String> {
    let id: Option<String> =
        serde_json::from_value(args.remove("screenplay_id").unwrap_or(Value::Null))
            .map_err(|error| format!("Invalid screenplay_id: {error}"))?;
    let entry = library.select(id.as_deref())?;
    let (document, version) = entry.snapshot()?;
    let scenes = document.scenes();
    let mut result = match name {
        METADATA => {
            let _: MetadataArgs = parse(args)?;
            metadata(&document, &scenes)
        }
        PARAGRAPHS => paragraphs(&document, &scenes, parse(args)?)?,
        DIALOGUE => dialogue(&document, &scenes, parse(args)?)?,
        NOTES => notes(&document, &scenes, parse(args)?)?,
        BEATS => beats(&document, &scenes, parse(args)?)?,
        PRODUCTION => production(&document, &scenes, parse(args)?)?,
        SCHEDULE => schedule(&document, &scenes, parse(args)?)?,
        PAGES => pages(&document, parse(args)?)?,
        _ => return Err("Unknown screenplay context tool.".into()),
    };
    result["schema_version"] = json!(1);
    result["screenplay_id"] = json!(entry.id);
    result["source_version"] = json!(version);
    Ok(result)
}

fn metadata(document: &Document, scenes: &[Scene]) -> Value {
    json!({
        "title": document.title_page.title,
        "author": document.title_page.author,
        "credit": document.title_page.credit,
        "source": document.title_page.source,
        "draft_date": document.title_page.draft_date,
        "language": document.language,
        "include_title_page": document.include_title_page,
        "paper": document.paper,
        "page_goal": document.page_goal,
        "paragraph_count": document.paragraphs.len(),
        "scene_count": scenes.len(),
        "omitted_scene_count": scenes.iter().filter(|s| s.omitted).count(),
        "word_count": document.word_count(),
        "note_count": document.notes.len(),
        "unresolved_note_count": document.notes.iter().filter(|note| !note.resolved).count(),
        "beat_count": document.beats.len(),
        "tag_count": document.tags.len(),
        "schedule_row_count": document.schedule.len(),
        "story_embryo": document.story_embryo,
        "scene_mapping_count": document.scene_mappings.len(),
    })
}

fn selected_scene(scenes: &[Scene], id: Option<Id>) -> Result<Option<&Scene>, String> {
    id.map(|id| {
        scenes
            .iter()
            .find(|scene| scene.id == id)
            .ok_or_else(|| format!("No scene with heading ID {id}"))
    })
    .transpose()
}

fn scene_at(scenes: &[Scene], index: usize) -> Option<&Scene> {
    let next = scenes.partition_point(|scene| scene.start <= index);
    next.checked_sub(1)
        .and_then(|i| scenes.get(i))
        .filter(|scene| index < scene.end)
}

fn paragraph_scenes(document: &Document, scenes: &[Scene]) -> BTreeMap<Id, Id> {
    scenes
        .iter()
        .flat_map(|scene| {
            document.paragraphs[scene.start..scene.end]
                .iter()
                .map(move |paragraph| (paragraph.id, scene.id))
        })
        .collect()
}

fn checked_text(value: Option<String>, label: &str) -> Result<Option<String>, String> {
    value
        .map(|value| {
            let trimmed = value.trim();
            if trimmed.is_empty() || trimmed.chars().count() > 256 {
                Err(format!("{label} must contain 1–256 characters."))
            } else {
                Ok(trimmed.to_owned())
            }
        })
        .transpose()
}

fn paged<T>(name: &str, items: &[T], page: Page, render: impl Fn(&T) -> Value) -> Value {
    let range = page.range(items.len());
    let mut result = json!({});
    result[name] = Value::Array(items[range.clone()].iter().map(render).collect());
    page.report(&mut result, range, items.len());
    result
}

fn paragraphs(document: &Document, scenes: &[Scene], args: ParagraphArgs) -> Result<Value, String> {
    let page = args.page.unwrap_or_default().validate()?;
    let scene = selected_scene(scenes, args.scene_id)?;
    if let Some(id) = args.paragraph_id
        && document.index(id).is_none()
    {
        return Err(format!("No paragraph with ID {id}"));
    }
    if let Some(text_page) = args.text_page {
        if args.paragraph_id.is_none() {
            return Err("text_page requires paragraph_id.".into());
        }
        if !(1..=20_000).contains(&text_page.limit) {
            return Err("Text page limit must be between 1 and 20000 Unicode scalars.".into());
        }
    }
    let query = checked_text(args.query, "query")?.map(|query| query.to_lowercase());
    let range = scene.map_or(0..document.paragraphs.len(), |scene| scene.start..scene.end);
    let matches: Vec<_> = range
        .filter(|&index| {
            let p = &document.paragraphs[index];
            args.paragraph_id.is_none_or(|id| p.id == id)
                && args.kind.is_none_or(|kind| p.kind == kind)
                && query
                    .as_ref()
                    .is_none_or(|query| p.text.to_lowercase().contains(query))
        })
        .collect();
    Ok(paged("paragraphs", &matches, page, |&index| {
        let mut item = crate::screenplay_paragraph_json(&document.paragraphs[index]);
        if let Some(text_page) = args.text_page {
            let text = &document.paragraphs[index].text;
            let total = text.chars().count();
            let start = text_page.offset.min(total);
            let end = start.saturating_add(text_page.limit).min(total);
            item["text"] = json!(
                text.chars()
                    .skip(start)
                    .take(end - start)
                    .collect::<String>()
            );
            item["text_offset"] = json!(start);
            item["text_total_chars"] = json!(total);
            item["next_text_offset"] = json!((end < total).then_some(end));
        }
        item["index"] = json!(index);
        item["scene_id"] = json!(scene_at(scenes, index).map(|scene| scene.id));
        item
    }))
}

fn dialogue(document: &Document, scenes: &[Scene], args: DialogueArgs) -> Result<Value, String> {
    let page = args.page.unwrap_or_default().validate()?;
    let scene = selected_scene(scenes, args.scene_id)?;
    let character = checked_text(args.character, "character")?.map(|name| character_name(&name));
    if character.as_deref() == Some("") {
        return Err("Provide a character name.".into());
    }
    let range = scene.map_or(0..document.paragraphs.len(), |scene| scene.start..scene.end);
    let mut cue = None;
    let mut parentheticals = Vec::new();
    let mut matches = Vec::new();
    for index in range {
        let paragraph = &document.paragraphs[index];
        match paragraph.kind {
            Element::Character => {
                let name = character_name(&paragraph.text);
                cue = (!name.is_empty()).then_some((paragraph, name));
                parentheticals.clear();
            }
            Element::Parenthetical if cue.is_some() => parentheticals.push(paragraph),
            Element::Dialogue => {
                let context = scene_at(scenes, index);
                if (args.include_omitted || context.is_none_or(|scene| !scene.omitted))
                    && character
                        .as_ref()
                        .is_none_or(|name| cue.as_ref().is_some_and(|(_, speaker)| speaker == name))
                {
                    matches.push((
                        paragraph,
                        cue.clone(),
                        parentheticals.clone(),
                        context.map(|scene| scene.id),
                    ));
                }
                parentheticals.clear();
            }
            _ => {
                cue = None;
                parentheticals.clear();
            }
        }
    }
    Ok(paged(
        "dialogue",
        &matches,
        page,
        |(paragraph, cue, parentheticals, scene_id)| {
            json!({
                "paragraph_id": paragraph.id,
                "scene_id": scene_id,
                "character": cue.as_ref().map(|(_, name)| name),
                "cue_id": cue.as_ref().map(|(cue, _)| cue.id),
                "cue": cue.as_ref().map(|(cue, _)| &cue.text),
                "parentheticals": parentheticals.iter().map(|p| json!({"paragraph_id": p.id, "text": p.text})).collect::<Vec<_>>(),
                "text": paragraph.text,
                "word_count": paragraph.text.split_whitespace().count(),
            })
        },
    ))
}

fn notes(document: &Document, scenes: &[Scene], args: NotesArgs) -> Result<Value, String> {
    let page = args.page.unwrap_or_default().validate()?;
    let scene = selected_scene(scenes, args.scene_id)?;
    let by_paragraph = paragraph_scenes(document, scenes);
    let matches: Vec<_> = document
        .notes
        .iter()
        .filter(|note| {
            args.resolved
                .is_none_or(|resolved| note.resolved == resolved)
                && scene.is_none_or(|scene| by_paragraph.get(&note.paragraph) == Some(&scene.id))
        })
        .collect();
    Ok(paged(
        "notes",
        &matches,
        page,
        |note| json!({"id": note.id, "paragraph_id": note.paragraph, "scene_id": by_paragraph.get(&note.paragraph), "text": note.text, "resolved": note.resolved}),
    ))
}

fn beats(document: &Document, scenes: &[Scene], args: SceneArgs) -> Result<Value, String> {
    let page = args.page.unwrap_or_default().validate()?;
    let scene = selected_scene(scenes, args.scene_id)?;
    let matches: Vec<_> = document
        .beats
        .iter()
        .filter(|beat| scene.is_none_or(|scene| beat.scene == Some(scene.id)))
        .collect();
    Ok(paged("beats", &matches, page, |beat| json!(beat)))
}

fn production(document: &Document, scenes: &[Scene], args: SceneArgs) -> Result<Value, String> {
    let page = args.page.unwrap_or_default().validate()?;
    let scene = selected_scene(scenes, args.scene_id)?;
    let by_paragraph = paragraph_scenes(document, scenes);
    let mut tags = BTreeMap::<Id, Vec<_>>::new();
    for tag in &document.tags {
        if let Some(id) = by_paragraph.get(&tag.paragraph) {
            tags.entry(*id).or_default().push(tag);
        }
    }
    let matches: Vec<_> = scenes
        .iter()
        .filter(|candidate| scene.is_none_or(|scene| scene.id == candidate.id))
        .collect();
    Ok(paged("scenes", &matches, page, |scene| {
        json!({
            "scene_id": scene.id, "number": scene.number, "heading": scene.heading, "omitted": scene.omitted,
            "location": scrupulous_studio_analysis::appearances::location_name(&scene.heading), "characters": scene.characters,
            "production": document.production.get(&scene.id), "tags": tags.get(&scene.id).map(Vec::as_slice).unwrap_or_default(),
        })
    }))
}

fn schedule(document: &Document, scenes: &[Scene], args: PageArgs) -> Result<Value, String> {
    let page = args.page.unwrap_or_default().validate()?;
    let by_id: BTreeMap<_, _> = scenes.iter().map(|scene| (scene.id, scene)).collect();
    Ok(paged("schedule", &document.schedule, page, |row| {
        use scrupulous_studio_doc::ScheduleEntry;
        match row {
            ScheduleEntry::Scene {
                scene,
                day,
                minutes,
            } => {
                json!({"type": "scene", "scene_id": scene, "day": day, "minutes": minutes, "heading": by_id.get(scene).map(|scene| &scene.heading), "number": by_id.get(scene).map(|scene| &scene.number)})
            }
            ScheduleEntry::Break {
                label,
                day,
                minutes,
            } => json!({"type": "break", "label": label, "day": day, "minutes": minutes}),
        }
    }))
}

fn pages(document: &Document, args: PageArgs) -> Result<Value, String> {
    let page = args
        .page
        .unwrap_or(Page {
            offset: 0,
            limit: 5,
        })
        .validate()?;
    let layout = scrupulous_studio_layout::paginate(document);
    Ok(paged("pages", &layout.pages, page, |page| {
        let mut seen = BTreeSet::new();
        let ids: Vec<_> = page
            .lines
            .iter()
            .filter(|line| !line.generated && seen.insert(line.paragraph))
            .map(|line| line.paragraph)
            .collect();
        json!({"number": page.number, "label": page.label, "paragraph_ids": ids, "lines": page.lines.iter().map(|line| json!({"paragraph_id": line.paragraph, "text": line.text, "generated": line.generated})).collect::<Vec<_>>()})
    }))
}
