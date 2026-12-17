//! Create a new native screenplay in the configured revision directory.

use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    digest,
    revision::{self, DraftFormat},
};
use crate::{ScreenplayStoryPlan, apply_screenplay_story_plan, screenplay_source_document};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CreateArgs {
    draft: Value,
    #[serde(default)]
    format: DraftFormat,
    story_plan: Option<ScreenplayStoryPlan>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SaveArgs {
    draft: Value,
    #[serde(default)]
    format: DraftFormat,
    story_plan: Option<ScreenplayStoryPlan>,
    preview_id: String,
}

pub(super) fn create(args: CreateArgs, save: Option<(&Path, &str)>) -> Result<Value, String> {
    if args.draft.is_object() && !matches!(args.format, DraftFormat::Auto | DraftFormat::Json) {
        return Err("Structured draft objects require auto or json format.".into());
    }
    let bytes = revision::draft_bytes(&args.draft)?;
    let format = revision::draft_format(args.format);
    let mut document = screenplay_source_document(&bytes, format).map_err(|e| e.to_string())?;
    if document.scenes().is_empty() {
        return Err("A new screenplay must contain at least one nonempty scene heading.".into());
    }
    if let Some(plan) = args.story_plan {
        apply_screenplay_story_plan(&mut document, plan).map_err(|e| e.to_string())?;
    }
    // Hash the native content so equivalent inputs that produce the same draft share an ID.
    let native = scrupulous_switcher::encode_export(Path::new("draft.scrupulous"), &document)
        .map_err(|e| e.to_string())?;
    let mut key = b"scrupulous-mcp-create-v1\0".to_vec();
    key.extend_from_slice(&native);
    let preview_id = digest(&key);
    if save.is_some_and(|(_, expected)| expected != preview_id) {
        return Err("The draft changed. Preview the new screenplay again before saving.".into());
    }
    let slug: String = document
        .title_page
        .title
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .take(48)
        .collect();
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "screenplay" } else { slug };
    let filename = format!("{slug}-{}.scrupulous", &preview_id[..24]);
    if let Some((directory, _)) = save {
        revision::save_copy(directory, &filename, &native)?;
    }
    let scenes = document.scenes();
    let outline: Vec<_> = scenes
        .iter()
        .take(20)
        .map(|scene| {
            json!({
                "id": scene.id,
                "heading": scene.heading.chars().take(160).collect::<String>(),
                "word_count": scene.word_count
            })
        })
        .collect();
    Ok(json!({
        "preview_id": preview_id,
        "filename": filename,
        "saved": save.is_some(),
        "title": document.title_page.title,
        "scene_count": scenes.len(),
        "outline": outline,
        "more_scenes": scenes.len() > outline.len(),
        "paragraph_count": document.paragraphs.len(),
        "word_count": document.word_count(),
        "has_story_embryo": document.story_embryo.is_some()
    }))
}

impl SaveArgs {
    pub(super) fn split(self) -> (CreateArgs, String) {
        (
            CreateArgs {
                draft: self.draft,
                format: self.format,
                story_plan: self.story_plan,
            },
            self.preview_id,
        )
    }
}
