//! StudioBinder (.sbx) screenplay import and export adapter.
use crate::{Error, Result, fdx, fountain, zip};
use scrupulous_studio_doc::{Document, Element, Paragraph};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
struct SbxManifest {
    format: String,
    version: String,
    generator: String,
    title: String,
}

#[derive(Serialize, Deserialize)]
struct SbxScript {
    title: String,
    #[serde(default)]
    author: String,
    elements: Vec<SbxElement>,
}

#[derive(Serialize, Deserialize)]
struct SbxElement {
    #[serde(rename = "type")]
    kind: String,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    scene_number: Option<String>,
    #[serde(default)]
    bold: bool,
    #[serde(default)]
    italic: bool,
    #[serde(default)]
    underline: bool,
    #[serde(default)]
    strikethrough: bool,
}

pub fn write(doc: &Document) -> Result<Vec<u8>> {
    doc.validate()?;

    let manifest = SbxManifest {
        format: "StudioBinder".into(),
        version: "1.0".into(),
        generator: "Scrupulous".into(),
        title: doc.title_page.title.clone(),
    };

    let projected = crate::project_export_emphasis(doc);
    let elements = projected
        .paragraphs
        .iter()
        .map(|p| {
            let kind = match p.kind {
                Element::SceneHeading => "scene_heading",
                Element::Action => "action",
                Element::Character => "character",
                Element::Dialogue => "dialogue",
                Element::Parenthetical => "parenthetical",
                Element::Transition => "transition",
                Element::Shot => "shot",
                Element::General => "general",
                Element::Centered => "centered",
                Element::Lyrics => "lyrics",
                Element::Section => "section",
                Element::Synopsis => "synopsis",
                Element::PageBreak => "page_break",
            };
            SbxElement {
                kind: kind.into(),
                text: p.text.clone(),
                scene_number: p.scene_number.clone(),
                bold: p.style.bold,
                italic: p.style.italic,
                underline: p.style.underline,
                strikethrough: p.style.strikethrough,
            }
        })
        .collect();

    let script = SbxScript {
        title: doc.title_page.title.clone(),
        author: doc.title_page.author.clone(),
        elements,
    };

    let manifest_bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|e| Error::Invalid(format!("Cannot serialize SBX manifest: {e}")))?;
    let script_bytes = serde_json::to_vec_pretty(&script)
        .map_err(|e| Error::Invalid(format!("Cannot serialize SBX script: {e}")))?;
    // SBX packages vary in which representation they expose. Include structured JSON for
    // StudioBinder-like readers and FDX as a richer screenplay fallback for other importers.
    let fdx_str = fdx::write(doc)?;

    let entries = [
        ("manifest.json", manifest_bytes.as_slice(), true),
        ("script.json", script_bytes.as_slice(), true),
        ("script.fdx", fdx_str.as_bytes(), true),
    ];

    zip::pack(&entries)
}

pub fn read(bytes: &[u8]) -> Result<Document> {
    // Check if it's a ZIP archive
    if let Ok(entries) = zip::unpack(bytes) {
        // Prefer the package's structured script model, then fall back to embedded interchange
        // text; this keeps native paragraph metadata when available without requiring it.
        // Try script.json or any *.json
        if let Some(json_entry) = zip::find_entry_matching(&entries, |p| {
            p.ends_with("script.json")
                || p.ends_with("document.json")
                || p.ends_with("project.json")
        }) {
            let text = crate::decode_text(&json_entry.data);
            if let Ok(doc) = parse_sbx_json(&text) {
                return Ok(doc);
            }
        }

        // Try embedded .fdx
        if let Some(fdx_entry) = zip::find_entry_matching(&entries, |p| p.ends_with(".fdx")) {
            if let Ok(imported) = fdx::read_bytes(&fdx_entry.data) {
                let doc = imported.document;
                return Ok(doc);
            }
        }

        // Try embedded .fountain
        if let Some(fountain_entry) =
            zip::find_entry_matching(&entries, |p| p.ends_with(".fountain"))
        {
            let text = crate::decode_text(&fountain_entry.data);
            if let Ok(doc) = fountain::read(&text) {
                return Ok(doc);
            }
        }
    }

    // Try reading as plain text (JSON, XML, or Fountain)
    let text = crate::decode_text(bytes);
    if text.contains("divtype") {
        return read_html_sbx(&text);
    }
    if text.trim_start().starts_with('{') {
        if let Ok(doc) = parse_sbx_json(&text) {
            return Ok(doc);
        }
    } else if text.trim_start().starts_with('<') {
        if text.contains("<FinalDraft") {
            return fdx::read_bytes(bytes).map(|imported| imported.document);
        }
        if text.contains("<screenplay") {
            return crate::osf::read(&text);
        }
    } else {
        return fountain::read(&text);
    }

    Err(Error::Invalid(
        "Cannot parse StudioBinder (.sbx) document".into(),
    ))
}

/// HTML `.sbx` export is an HTML fragment whose `divtype` classes
/// encode screenplay element types (rather than a StudioBinder ZIP package).
pub fn read_html_sbx(html: &str) -> Result<Document> {
    let mut doc = Document::default();
    doc.paragraphs.clear();
    let lower = html.to_ascii_lowercase();
    let mut cursor = 0;
    while let Some(relative) = lower[cursor..].find("<div") {
        let start = cursor + relative;
        let Some(close_tag) = lower[start..].find('>') else {
            break;
        };
        let content_start = start + close_tag + 1;
        let Some(relative_end) = lower[content_start..].find("</div>") else {
            break;
        };
        let content_end = content_start + relative_end;
        cursor = content_end + 6;
        let opening = &lower[start..content_start];
        let Some(class_pos) = opening.find("class=") else {
            continue;
        };
        let class_start = class_pos + 6;
        let quote = opening.as_bytes().get(class_start).copied();
        let Some(quote @ (b'\'' | b'"')) = quote else {
            continue;
        };
        let value_start = class_start + 1;
        let Some(value_end) = opening[value_start..].find(quote as char) else {
            continue;
        };
        let class = &opening[value_start..value_start + value_end];
        let kind = match class.trim() {
            "divtype0" => Element::SceneHeading,
            "divtype1" | "divtype2" => Element::Action,
            "divtype3" => Element::Character,
            "divtype4" => Element::Parenthetical,
            "divtype5" => Element::Dialogue,
            "divtype6" => Element::Transition,
            _ => continue,
        };
        let text = crate::html::decode_html_entities(&html[content_start..content_end]);
        let text = text.trim();
        let text = if kind == Element::Character {
            strip_continued_extension(text)
        } else {
            text
        };
        if text.is_empty() {
            continue;
        }
        let mut paragraph = Paragraph::new(doc.allocate_id()?, kind, text);
        if kind == Element::SceneHeading {
            paragraph.style.bold = true;
        }
        doc.paragraphs.push(paragraph);
    }
    if doc.paragraphs.is_empty() {
        return Err(Error::Invalid(
            "HTML .sbx file contains no recognized screenplay elements".into(),
        ));
    }
    doc.validate()?;
    Ok(doc)
}

fn strip_continued_extension(text: &str) -> &str {
    let upper = text.to_ascii_uppercase();
    for suffix in [" (CONT'D)", " (CONT’D)", " (CONTINUED)"] {
        if upper.ends_with(suffix) {
            return text[..text.len() - suffix.len()].trim_end();
        }
    }
    text
}

pub fn parse_sbx_json(text: &str) -> Result<Document> {
    if let Ok(parsed) = serde_json::from_str::<SbxScript>(text) {
        let mut doc = Document::default();
        doc.paragraphs.clear();
        doc.title_page.title = parsed.title;
        doc.title_page.author = parsed.author;

        for el in parsed.elements {
            let kind = match el.kind.to_lowercase().as_str() {
                "scene_heading" | "scene" | "slugline" | "heading" => Element::SceneHeading,
                "action" | "description" => Element::Action,
                "character" | "speaker" => Element::Character,
                "dialogue" | "speech" | "dialog" => Element::Dialogue,
                "parenthetical" | "paren" => Element::Parenthetical,
                "transition" => Element::Transition,
                "shot" => Element::Shot,
                "centered" => Element::Centered,
                "lyrics" => Element::Lyrics,
                "section" => Element::Section,
                "synopsis" => Element::Synopsis,
                "page_break" | "pagebreak" => Element::PageBreak,
                _ => Element::General,
            };
            let id = doc.allocate_id()?;
            let mut p = Paragraph::new(id, kind, el.text);
            p.style.bold |= el.bold;
            p.style.italic = el.italic;
            p.style.underline = el.underline;
            p.style.strikethrough = el.strikethrough;
            if let Some(num) = el.scene_number {
                p.scene_number = Some(num);
            }
            if kind == Element::SceneHeading {
                p.style.bold = true;
            }
            doc.paragraphs.push(p);
        }

        if doc.paragraphs.is_empty() {
            let id = doc.allocate_id()?;
            doc.paragraphs.push(Paragraph::new(id, Element::Action, ""));
        }

        doc.validate()?;
        return Ok(doc);
    }

    // Fallback: check if it's a generic JSON with scenes or blocks
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(text) {
        let mut doc = Document::default();
        doc.paragraphs.clear();

        if let Some(t) = val.get("title").and_then(|v| v.as_str()) {
            doc.title_page.title = t.to_string();
        }
        if let Some(a) = val.get("author").and_then(|v| v.as_str()) {
            doc.title_page.author = a.to_string();
        }

        if let Some(arr) = val
            .get("elements")
            .or_else(|| val.get("paragraphs"))
            .or_else(|| val.get("content"))
            .and_then(|v| v.as_array())
        {
            for item in arr {
                let kind_str = item
                    .get("type")
                    .or_else(|| item.get("kind"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("action");
                let text = item
                    .get("text")
                    .or_else(|| item.get("content"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let kind = match kind_str.to_lowercase().as_str() {
                    "scene_heading" | "scene" | "slugline" | "heading" => Element::SceneHeading,
                    "action" | "description" => Element::Action,
                    "character" | "speaker" => Element::Character,
                    "dialogue" | "speech" | "dialog" => Element::Dialogue,
                    "parenthetical" | "paren" => Element::Parenthetical,
                    "transition" => Element::Transition,
                    "shot" => Element::Shot,
                    "centered" => Element::Centered,
                    "lyrics" => Element::Lyrics,
                    "section" => Element::Section,
                    "synopsis" => Element::Synopsis,
                    "page_break" | "pagebreak" => Element::PageBreak,
                    _ => Element::General,
                };
                let id = doc.allocate_id()?;
                let mut p = Paragraph::new(id, kind, text);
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
                if let Some(num) = item.get("scene_number").and_then(|v| v.as_str()) {
                    p.scene_number = Some(num.to_string());
                }
                if kind == Element::SceneHeading {
                    p.style.bold = true;
                }
                doc.paragraphs.push(p);
            }
        }

        if doc.paragraphs.is_empty() {
            let id = doc.allocate_id()?;
            doc.paragraphs.push(Paragraph::new(id, Element::Action, ""));
        }

        doc.validate()?;
        return Ok(doc);
    }

    Err(Error::Invalid("Invalid StudioBinder JSON structure".into()))
}
