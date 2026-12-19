use rmcp::{
    ErrorData,
    model::{MetaObject, ReadResourceResponse, ReadResourceResult, Resource, ResourceContents},
};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::screenplay_scene_by_id;

use super::{library::Library, positive_id};

const URI: &str = "ui://scrupulous/screenplay-browser-v1.html";
pub(super) const MIME_TYPE: &str = "text/html;profile=mcp-app";
const HTML: &str = include_str!("screenplay_browser.html");

pub(super) fn tool_meta() -> MetaObject {
    MetaObject(Map::from_iter([(
        "ui".into(),
        json!({"resourceUri": URI, "visibility": ["model"]}),
    )]))
}

pub(super) fn resource() -> Resource {
    Resource::new(URI, "screenplay-browser")
        .with_title("Scrupulous Screenplay Browser")
        .with_description(
            "Browse configured screenplay drafts, search scenes, and read their text and notes.",
        )
        .with_mime_type(MIME_TYPE)
        .with_size(HTML.len() as u64)
}

pub(super) fn read(uri: &str) -> Result<ReadResourceResponse, ErrorData> {
    if uri != URI {
        return Err(ErrorData::resource_not_found(
            "Unknown Scrupulous resource",
            None,
        ));
    }
    let meta = MetaObject(Map::from_iter([(
        "ui".into(),
        json!({"prefersBorder": true, "csp": {"connectDomains": [], "resourceDomains": []}}),
    )]));
    let content = ResourceContents::text(HTML, URI)
        .with_mime_type(MIME_TYPE)
        .with_meta(meta);
    Ok(ReadResourceResult::new(vec![content]).into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BrowseArgs {
    screenplay_id: Option<String>,
    scene_id: Option<u64>,
}

pub(super) fn open(library: &Library, args: BrowseArgs) -> Result<Value, String> {
    let entry = if args.screenplay_id.is_some() || args.scene_id.is_some() {
        Some(library.select(args.screenplay_id.as_deref())?)
    } else {
        None
    };
    if let Some(entry) = &entry {
        let document = entry.load()?;
        if let Some(scene_id) = args.scene_id {
            screenplay_scene_by_id(&document, positive_id(scene_id)?)?;
        }
    }
    let mut result = library.list();
    result["initial_screenplay_id"] = json!(entry.map(|entry| entry.id));
    result["initial_scene_id"] = json!(args.scene_id);
    Ok(result)
}
