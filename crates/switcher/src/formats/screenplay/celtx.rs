//! Celtx (.celtx and .cxscript) import adapter.
use crate::{Result, zip};
use scrupulous_studio_doc::{Document, Element, Paragraph};

pub fn read(bytes: &[u8]) -> Result<Document> {
    if bytes.starts_with(&[0x50, 0x4b, 0x03, 0x04]) {
        // Zip container (.celtx)
        let entries = zip::unpack(bytes)?;
        // Project revisions differ in where the screenplay lives: prefer rendered editor HTML,
        // then fall back to a raw .cxscript or project text payload.
        // Find html script first
        if let Some(entry) = zip::find_entry_matching(&entries, |p| {
            p.ends_with(".html")
                || p.ends_with(".htm")
                || p.ends_with("script")
                || p.ends_with("editor.html")
        }) {
            let text = crate::decode_text(&entry.data);
            if text.contains("<p")
                || text.contains("<html")
                || text.contains("<!DOCTYPE")
                || text.contains("<div")
            {
                return parse_celtx_html(&text);
            }
            return parse_celtx_text(&text);
        }
        // Find xml or cxscript or project.rdf
        if let Some(entry) = zip::find_entry_matching(&entries, |p| {
            p.ends_with(".cxscript")
                || p.ends_with(".xml")
                || p.ends_with("project.rdf")
                || p.ends_with(".txt")
        }) {
            let text = crate::decode_text(&entry.data);
            return parse_celtx_text(&text);
        }
        Err(crate::Error::Invalid(
            "No screenplay data found in Celtx project".into(),
        ))
    } else {
        // Raw file (.cxscript)
        let text = crate::decode_text(bytes);
        parse_celtx_text(&text)
    }
}

/// Writes the screenplay as a Celtx-compatible JSON script (`.cxscript`).
pub fn write_cxscript(doc: &Document) -> Result<String> {
    // The JSON form stores one typed object per paragraph; title metadata remains at the root
    // because this interchange subset has no separate title-page layout model.
    let doc = crate::project_export_emphasis(doc);
    let paragraphs: Vec<_> = doc
        .paragraphs
        .iter()
        .filter(|paragraph| paragraph.kind.is_printed())
        .map(|paragraph| {
            let kind = match paragraph.kind {
                Element::SceneHeading => "sceneheading",
                Element::Character => "character",
                Element::Parenthetical => "parenthetical",
                Element::Dialogue | Element::Lyrics => "dialogue",
                Element::Transition => "transition",
                Element::Shot => "shot",
                _ => "action",
            };
            serde_json::json!({
                "type": kind,
                "text": paragraph.text,
                "bold": paragraph.style.bold,
                "italic": paragraph.style.italic,
                "underline": paragraph.style.underline,
                "strikethrough": paragraph.style.strikethrough,
            })
        })
        .collect();

    serde_json::to_string_pretty(&serde_json::json!({
        "title": doc.title_page.title,
        "author": doc.title_page.author,
        "contact": doc.title_page.contact,
        "paragraphs": paragraphs,
    }))
    .map_err(Into::into)
}

/// Writes a Celtx project archive containing a `.cxscript` screenplay.
pub fn write(doc: &Document) -> Result<Vec<u8>> {
    let script = write_cxscript(doc)?;
    zip::pack(&[("Screenplay.cxscript", script.as_bytes(), true)])
}

pub fn parse_celtx_html(html: &str) -> Result<Document> {
    // Celtx HTML uses tags like <p class="sceneheading">, <p class="character">, <p class="dialog">, <p class="parenthetical">, <p class="action">
    crate::html::read(html)
}

pub fn parse_celtx_text(text: &str) -> Result<Document> {
    let trimmed = text.trim();
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        // Try parsing JSON cxscript format
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(trimmed) {
            let mut doc = Document::default();
            doc.paragraphs.clear();
            if let Some(title) = json.get("title").and_then(|value| value.as_str()) {
                doc.title_page.title = title.into();
            }
            if let Some(author) = json.get("author").and_then(|value| value.as_str()) {
                doc.title_page.author = author.into();
            }
            if let Some(contact) = json.get("contact").and_then(|value| value.as_str()) {
                doc.title_page.contact = contact.into();
            }

            if let Some(items) = json
                .get("paragraphs")
                .or_else(|| json.get("items"))
                .and_then(|v| v.as_array())
            {
                for item in items {
                    let kind_str = item
                        .get("type")
                        .or_else(|| item.get("kind"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("action");
                    let text_str = item
                        .get("text")
                        .or_else(|| item.get("content"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let kind = match kind_str.to_lowercase().as_str() {
                        "sceneheading" | "scene_heading" | "scene" => Element::SceneHeading,
                        "character" => Element::Character,
                        "parenthetical" => Element::Parenthetical,
                        "dialogue" | "dialog" => Element::Dialogue,
                        "transition" => Element::Transition,
                        "shot" => Element::Shot,
                        _ => Element::Action,
                    };
                    let mut p = Paragraph::new(doc.allocate_id()?, kind, text_str);
                    p.style.bold |= item
                        .get("bold")
                        .and_then(|value| value.as_bool())
                        .unwrap_or(false);
                    p.style.italic = item
                        .get("italic")
                        .and_then(|value| value.as_bool())
                        .unwrap_or(false);
                    p.style.underline = item
                        .get("underline")
                        .and_then(|value| value.as_bool())
                        .unwrap_or(false);
                    p.style.strikethrough = item
                        .get("strikethrough")
                        .and_then(|value| value.as_bool())
                        .unwrap_or(false);
                    if kind == Element::SceneHeading {
                        p.style.bold = true;
                    }
                    doc.paragraphs.push(p);
                }
                if !doc.paragraphs.is_empty() {
                    return Ok(doc);
                }
            }
        }
    }

    if trimmed.starts_with('<') {
        return parse_celtx_html(trimmed);
    }

    crate::text::read_unformatted(text)
}
