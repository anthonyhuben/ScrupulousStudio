use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::Path,
};

use scrupulous_studio_doc::{Document, MAX_FILE_BYTES, Paragraph};
use scrupulous_studio_engine::{Command, SceneDraftEdit, SceneDraftFormat, Session, scene_draft};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{digest, library::Entry, search::clip};
use crate::{
    ScreenplayScenePlan, ScreenplayStoryPlan, apply_screenplay_scene_plan,
    apply_screenplay_story_plan, bounded_read, screenplay_json_schema,
    screenplay_scene_plan_schema, screenplay_story_plan_schema,
};

const MAX_COMMANDS: usize = 30;
const MAX_CHANGES_SHOWN: usize = 12;
const COMMANDS: &[&str] = &[
    "set_text",
    "set_kind",
    "insert",
    "delete",
    "add_note",
    "update_note",
    "delete_note",
    "move_scene",
    "scene_meta",
    "dual_dialogue",
    "add_tag",
    "delete_tag",
    "set_production",
    "set_schedule",
    "add_beat",
    "update_beat",
    "delete_beat",
    "split",
    "merge_previous",
    "edit_scene_number",
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Proposal {
    #[serde(default)]
    commands: Vec<Command>,
    story_plan: Option<ScreenplayStoryPlan>,
    scene_plan: Option<ScreenplayScenePlan>,
    scene_draft: Option<DraftEdit>,
}

const MAX_DRAFT_BYTES: usize = 128 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DraftEdit {
    mode: DraftMode,
    scene_id: Option<u64>,
    #[serde(default)]
    format: DraftFormat,
    draft: Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum DraftMode {
    AppendScene,
    InsertAfter,
    AppendBody,
    ReplaceBody,
}

#[derive(Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum DraftFormat {
    #[default]
    Auto,
    Fountain,
    Scruple,
    Json,
}

pub(super) fn draft_bytes(draft: &Value) -> Result<Vec<u8>, String> {
    let bytes = match draft {
        Value::String(text) => text.as_bytes().to_vec(),
        Value::Object(_) => serde_json::to_vec(draft).map_err(|e| e.to_string())?,
        _ => return Err("Draft must be text or a structured screenplay JSON object.".into()),
    };
    if bytes.is_empty() || bytes.len() > MAX_DRAFT_BYTES {
        return Err("Draft must contain 1 to 131072 bytes.".into());
    }
    Ok(bytes)
}

pub(super) fn draft_format(format: DraftFormat) -> &'static str {
    match format {
        DraftFormat::Auto => "auto",
        DraftFormat::Fountain => "fountain",
        DraftFormat::Scruple => "scruple",
        DraftFormat::Json => "json",
    }
}

pub(super) fn draft_schema() -> Value {
    let mut schema = crate::screenplay_json_schema();
    if let Some(object) = schema.as_object_mut() {
        object.remove("$schema");
    }
    json!({"description": "Fountain or Scruple text, or a structured screenplay JSON object. Maximum 128 KiB.", "oneOf": [
        {"type": "string", "minLength": 1}, schema
    ]})
}

fn apply_draft(document: &mut Document, draft: DraftEdit) -> Result<(), String> {
    if document.story_embryo.is_none() {
        return Err("Apply a complete Story Embryo before drafting scenes.".into());
    }
    let edit = match (draft.mode, draft.scene_id) {
        (DraftMode::AppendScene, None) => SceneDraftEdit::InsertAfter(None),
        (DraftMode::InsertAfter, Some(id)) if id > 0 => SceneDraftEdit::InsertAfter(Some(id)),
        (DraftMode::AppendBody, Some(id)) if id > 0 => SceneDraftEdit::AppendTo(id),
        (DraftMode::ReplaceBody, Some(id)) if id > 0 => SceneDraftEdit::ReplaceBody(id),
        _ => return Err("Use a positive scene_id for insert_after, append_body or replace_body, and omit it for append_scene.".into()),
    };
    let complete = matches!(edit, SceneDraftEdit::InsertAfter(_));
    let bytes = draft_bytes(&draft.draft)?;
    let format = draft_format(draft.format);
    if draft.draft.is_object() && !matches!(format, "auto" | "json") {
        return Err("Structured draft objects require auto or json format.".into());
    }
    let auto_json = format == "auto"
        && std::str::from_utf8(&bytes).is_ok_and(|text| {
            text.trim_start().starts_with('{') && !scrupulous_switcher::scruple::looks_like(text)
        });
    let source = if format == "json" || auto_json {
        let fragment = crate::screenplay_json_document(&bytes).map_err(|e| e.to_string())?;
        if fragment.include_title_page {
            return Err("Scene drafts must omit title-page fields.".into());
        }
        scrupulous_switcher::scruple::write(&fragment).map_err(|e| e.to_string())?
    } else {
        String::from_utf8(bytes).map_err(|e| e.to_string())?
    };
    let scruple = scrupulous_switcher::scruple::looks_like(&source);
    if (format == "fountain" && scruple) || (format == "scruple" && !scruple) {
        return Err("The draft content does not match the selected format.".into());
    }
    let format = match format {
        "fountain" => SceneDraftFormat::Fountain,
        "scruple" => SceneDraftFormat::Scruple,
        "auto" if scruple => SceneDraftFormat::Scruple,
        "auto" => SceneDraftFormat::Fountain,
        "json" => SceneDraftFormat::Scruple,
        _ => return Err("Unsupported draft format.".into()),
    };
    scene_draft::validate_as(&source, complete, format).map_err(|e| e.to_string())?;
    let mut session = Session::new(document.clone()).map_err(|e| e.to_string())?;
    session
        .execute(Command::ApplySceneDraft { edit, source })
        .map_err(|e| e.to_string())?;
    *document = session.document;
    Ok(())
}

pub(crate) fn proposal_schema() -> Value {
    let mut story = screenplay_story_plan_schema();
    let mut scene = screenplay_scene_plan_schema();
    for plan in [&mut story, &mut scene] {
        if let Some(schema) = plan.as_object_mut() {
            schema.remove("$schema");
        }
        plan["properties"]["schema_version"]["type"] = json!("integer");
    }
    let kind =
        screenplay_json_schema()["properties"]["paragraphs"]["items"]["properties"]["kind"].clone();
    let id = json!({"type": "integer", "minimum": 1});
    let text = json!({"type": "string"});
    let color = json!({"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": "integer", "minimum": 0, "maximum": 255}});
    let boolean = json!({"type": "boolean"});
    let unsigned = json!({"type": "integer", "minimum": 0});
    let coordinate = json!({"type": "number", "minimum": -100000, "maximum": 100000});
    let beat = json!({"type": "object", "additionalProperties": false,
        "required": ["id", "title", "body", "color", "x", "y", "page", "scene"],
        "properties": {"id": id, "title": text, "body": text, "color": color, "x": coordinate, "y": coordinate,
            "page": {"type": ["integer", "null"], "minimum": 1}, "scene": {"type": ["integer", "null"], "minimum": 1}}});
    let production = json!({"type": "object", "additionalProperties": false,
        "description": "Replaces all production properties for a scene; include existing values that should be retained.",
        "properties": {"story_day": {"type": "integer", "minimum": 0, "maximum": 100000}, "time_of_day": text, "story_date": text, "studio": boolean,
            "running_seconds": {"type": "integer", "minimum": 0, "maximum": 86400}, "extras": text, "notes": text, "budget": text, "act": text}});
    let schedule = json!({"type": "array", "description": "Complete replacement shooting schedule, in order.", "items": {"anyOf": [
        {"type": "object", "additionalProperties": false, "required": ["type", "scene", "day", "minutes"],
            "properties": {"type": {"const": "Scene"}, "scene": id, "day": {"type": "integer", "minimum": 0, "maximum": 100000}, "minutes": {"type": "integer", "minimum": 0, "maximum": 1440}}},
        {"type": "object", "additionalProperties": false, "required": ["type", "label", "day", "minutes"],
            "properties": {"type": {"const": "Break"}, "label": text, "day": {"type": "integer", "minimum": 0, "maximum": 100000}, "minutes": {"type": "integer", "minimum": 0, "maximum": 1440}}}
    ]}});
    json!({
        "type": "object",
        "additionalProperties": false,
        "properties": {
            "commands": {
                "type": "array",
                "maxItems": MAX_COMMANDS,
                "description": "Apply in order before plans. Use existing paragraph IDs from screenplay_scene. Set insert.after to null to insert at the start.",
                "items": {"anyOf": [
                    command_schema("set_text", [("id", id.clone()), ("text", text.clone())]),
                    command_schema("set_kind", [("id", id.clone()), ("kind", kind.clone())]),
                    command_schema("insert", [("after", json!({"type": ["integer", "null"], "minimum": 1})), ("kind", kind), ("text", text.clone())]),
                    command_schema("delete", [("id", id.clone())]),
                    command_schema("add_note", [("paragraph", id.clone()), ("text", text.clone())]),
                    command_schema("update_note", [("id", id.clone()), ("text", text.clone()), ("resolved", boolean.clone())]),
                    command_schema("delete_note", [("id", id.clone())]),
                    command_schema("move_scene", [("id", id.clone()), ("before", json!({"type": ["integer", "null"], "minimum": 1}))]),
                    command_schema("scene_meta", [("id", id.clone()), ("synopsis", text.clone()), ("color", color.clone()), ("omitted", boolean.clone())]),
                    command_schema("dual_dialogue", [("id", id.clone()), ("enabled", boolean)]),
                    command_schema("add_tag", [("paragraph", id.clone()), ("category", text.clone()), ("item", text.clone())]),
                    command_schema("delete_tag", [("id", id.clone())]),
                    command_schema("set_production", [("scene", id.clone()), ("properties", production)]),
                    command_schema("set_schedule", [("rows", schedule)]),
                    command_schema("add_beat", [("title", text.clone()), ("body", text.clone()), ("color", color), ("x", coordinate.clone()), ("y", coordinate)]),
                    command_schema("update_beat", [("beat", beat)]),
                    command_schema("delete_beat", [("id", id.clone())]),
                    command_schema("split", [("id", id.clone()), ("offset", unsigned)]),
                    command_schema("merge_previous", [("id", id.clone())]),
                    command_schema("edit_scene_number", [("id", id), ("number", json!({"type": ["string", "null"]}))]),
                ]}
            },
            "story_plan": story,
            "scene_plan": scene,
            "scene_draft": {
                "type": "object", "additionalProperties": false,
                "required": ["mode", "draft"],
                "properties": {
                    "mode": {"type": "string", "enum": ["append_scene", "insert_after", "append_body", "replace_body"]},
                    "scene_id": {"type": "integer", "minimum": 1},
                    "format": {"type": "string", "enum": ["auto", "fountain", "scruple", "json"], "default": "auto"},
                    "draft": draft_schema()
                },
                "description": "Requires a saved Story Embryo. Scene modes require one heading and body; body modes omit the heading. replace_body reanchors attached notes and tags to the heading."
            },
        }
    })
}

fn command_schema<const N: usize>(name: &str, fields: [(&str, Value); N]) -> Value {
    let required: Vec<_> = std::iter::once("command")
        .chain(fields.iter().map(|(name, _)| *name))
        .collect();
    let properties: BTreeMap<_, _> =
        std::iter::once(("command", json!({"type": "string", "const": name})))
            .chain(fields)
            .collect();
    json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false})
}

pub(super) fn revise(
    entry: &Entry,
    mut proposal: Value,
    expected_source: Option<&str>,
    save: Option<(&Path, &str)>,
) -> Result<Value, String> {
    let (original, source_version) = entry.snapshot()?;
    if expected_source.is_some_and(|expected| expected != source_version) {
        return Err("The saved screenplay changed since it was read. Refresh context before proposing edits.".into());
    }
    proposal.sort_all_objects();
    let key = serde_json::to_vec(&(
        "scrupulous-mcp-revision-v1",
        &entry.id,
        &source_version,
        &proposal,
    ))
    .map_err(|_| "Could not identify the proposed revision.")?;
    let preview_id = digest(&key);
    if save.is_some_and(|(_, expected_preview)| preview_id != expected_preview) {
        return Err(
            "The proposal or saved screenplay changed. Preview the revision again before saving."
                .into(),
        );
    }
    let revised = apply(&original, proposal)?;
    if revised == original {
        return Err("The proposal makes no changes to the screenplay.".into());
    }
    let filename = format!("{}-{}.scrupulous", entry.id, &preview_id[..24]);
    let bytes = scrupulous_switcher::encode_export(Path::new(&filename), &revised)
        .map_err(|error| error.to_string())?;
    let changes = summarize(&original, &revised);
    if let Some((directory, _)) = save {
        save_copy(directory, &filename, &bytes)?;
        return Ok(
            json!({"screenplay_id": entry.id, "source_version": source_version, "preview_id": preview_id, "filename": filename, "changes": changes}),
        );
    }
    Ok(
        json!({"screenplay_id": entry.id, "source_version": source_version, "preview_id": preview_id, "changes": changes}),
    )
}

pub(crate) fn apply(original: &Document, value: Value) -> Result<Document, String> {
    if let Some(commands) = value.get("commands").and_then(Value::as_array) {
        if commands.len() > MAX_COMMANDS {
            return Err(format!(
                "Use up to {MAX_COMMANDS} editing commands per revision."
            ));
        }
        for (index, command) in commands.iter().enumerate() {
            let name = command.get("command").and_then(Value::as_str);
            if !name.is_some_and(|name| COMMANDS.contains(&name)) {
                return Err(format!(
                    "Unsupported editing command at position {}. Use {}.",
                    index + 1,
                    COMMANDS.join(", ")
                ));
            }
            if name == Some("update_beat")
                && (command["beat"].get("scene").is_none() || command["beat"].get("page").is_none())
            {
                return Err(format!(
                    "Beat update at position {} requires scene and page. Use null for unlinked values.",
                    index + 1
                ));
            }
            if name == Some("set_production")
                && command["properties"].as_object().is_some_and(|properties| {
                    properties.keys().any(|key| {
                        !matches!(
                            key.as_str(),
                            "story_day"
                                | "time_of_day"
                                | "story_date"
                                | "studio"
                                | "running_seconds"
                                | "extras"
                                | "notes"
                                | "budget"
                                | "act"
                        )
                    })
                })
            {
                return Err(format!(
                    "Unknown production property at position {}.",
                    index + 1
                ));
            }
            if name == Some("edit_scene_number") && command.get("number").is_none() {
                return Err(format!(
                    "Scene numbering at position {} requires number. Use null to clear the assigned number.",
                    index + 1
                ));
            }
            if name == Some("move_scene") && command.get("before").is_none() {
                return Err(format!(
                    "Scene move at position {} requires before. Use null to move to the end.",
                    index + 1
                ));
            }
            if name == Some("insert") && command.get("after").is_none() {
                return Err(format!(
                    "Insertion at position {} requires after. Use null to insert at the start.",
                    index + 1
                ));
            }
        }
    }
    let proposal: Proposal = serde_json::from_value(value)
        .map_err(|error| format!("Invalid revision proposal: {error}"))?;
    let mut revised = original.clone();
    if !proposal.commands.is_empty() {
        let mut session = Session::new(revised).map_err(|error| error.to_string())?;
        session
            .execute_batch(proposal.commands)
            .map_err(|error| error.to_string())?;
        revised = session.document;
    }
    if let Some(plan) = proposal.story_plan {
        apply_screenplay_story_plan(&mut revised, plan).map_err(|error| error.to_string())?;
    }
    if let Some(draft) = proposal.scene_draft {
        apply_draft(&mut revised, draft)?;
    }
    if let Some(plan) = proposal.scene_plan {
        apply_screenplay_scene_plan(&mut revised, plan).map_err(|error| error.to_string())?;
    }
    revised.validate().map_err(|e| e.to_string())?;
    Ok(revised)
}

pub(crate) fn summarize(original: &Document, revised: &Document) -> Value {
    let before: BTreeMap<_, _> = original
        .paragraphs
        .iter()
        .map(|paragraph| (paragraph.id, paragraph))
        .collect();
    let after: BTreeMap<_, _> = revised
        .paragraphs
        .iter()
        .map(|paragraph| (paragraph.id, paragraph))
        .collect();
    let mut added = 0;
    let mut modified = 0;
    let mut removed = 0;
    let mut examples = Vec::new();
    for paragraph in &revised.paragraphs {
        let prior = before.get(&paragraph.id).copied();
        if prior == Some(paragraph) {
            continue;
        }
        if prior.is_some() {
            modified += 1;
        } else {
            added += 1;
        }
        if examples.len() < MAX_CHANGES_SHOWN {
            examples.push(json!({"id": paragraph.id, "before": prior.map(paragraph_preview), "after": paragraph_preview(paragraph)}));
        }
    }
    for paragraph in original
        .paragraphs
        .iter()
        .filter(|paragraph| !after.contains_key(&paragraph.id))
    {
        removed += 1;
        if examples.len() < MAX_CHANGES_SHOWN {
            examples.push(
                json!({"id": paragraph.id, "before": paragraph_preview(paragraph), "after": null}),
            );
        }
    }
    let original_order: Vec<_> = original.scenes().into_iter().map(|s| s.id).collect();
    let revised_order: Vec<_> = revised.scenes().into_iter().map(|s| s.id).collect();
    let before_ids: BTreeSet<_> = original_order.iter().copied().collect();
    let after_ids: BTreeSet<_> = revised_order.iter().copied().collect();
    let common_before: Vec<_> = original_order
        .iter()
        .filter(|id| after_ids.contains(id))
        .collect();
    let common_after: Vec<_> = revised_order
        .iter()
        .filter(|id| before_ids.contains(id))
        .collect();
    json!({
        "scene_order_changed": common_before != common_after,
        "scene_count_before": original_order.len(),
        "scene_count_after": revised_order.len(),
        "production_changed": original.production != revised.production,
        "tags_changed": original.tags != revised.tags,
        "beats_changed": original.beats != revised.beats,
        "schedule_changed": original.schedule != revised.schedule,
        "paragraphs_added": added,
        "paragraphs_modified": modified,
        "paragraphs_removed": removed,
        "paragraph_changes": examples,
        "more_paragraph_changes": added + modified + removed > examples.len(),
        "notes_changed": original.notes != revised.notes,
        "story_plan_changed": original.story_embryo != revised.story_embryo,
        "scene_plans_changed": original.scene_mappings != revised.scene_mappings,
    })
}

fn paragraph_preview(paragraph: &Paragraph) -> Value {
    json!({"kind": paragraph.kind, "text": clip(&paragraph.text, 360), "synopsis": clip(&paragraph.synopsis, 360), "color": paragraph.color, "scene_number": paragraph.scene_number, "omitted": paragraph.omitted, "dual": paragraph.dual})
}

pub(super) fn save_copy(directory: &Path, filename: &str, bytes: &[u8]) -> Result<(), String> {
    if !fs::symlink_metadata(directory).is_ok_and(|metadata| metadata.is_dir()) {
        return Err("The configured revision directory is unavailable.".into());
    }
    let path = directory.join(filename);
    let write_error = |_| "Could not write a revision in the configured directory.";
    let mut file = tempfile::NamedTempFile::new_in(directory).map_err(write_error)?;
    file.write_all(bytes).map_err(write_error)?;
    file.as_file().sync_all().map_err(write_error)?;
    match file.persist_noclobber(&path) {
        Ok(_) => Ok(()),
        Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
            let identical = fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_file())
                && bounded_read(&path, MAX_FILE_BYTES).is_ok_and(|saved| saved == bytes);
            if identical {
                Ok(())
            } else {
                Err("A different file already uses this revision name.".into())
            }
        }
        Err(_) => Err("Could not publish the revision copy in the configured directory.".into()),
    }
}
