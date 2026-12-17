use std::{collections::BTreeMap, fs, io::Write, path::Path};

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
                    command_schema("update_note", [("id", id), ("text", text), ("resolved", json!({"type": "boolean"}))]),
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
    save: Option<(&Path, &str)>,
) -> Result<Value, String> {
    let (original, source_version) = entry.snapshot()?;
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
            json!({"screenplay_id": entry.id, "preview_id": preview_id, "filename": filename, "changes": changes}),
        );
    }
    Ok(json!({"screenplay_id": entry.id, "preview_id": preview_id, "changes": changes}))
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
    json!({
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
    json!({"kind": paragraph.kind, "text": clip(&paragraph.text, 360), "synopsis": clip(&paragraph.synopsis, 360)})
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
