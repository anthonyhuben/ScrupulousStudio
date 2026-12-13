//! Adobe Story (.astx) import adapter.
use crate::{Result, zip};
use scrupulous_studio_doc::{Document, Element, Paragraph, TextStyle};

pub fn read(bytes: &[u8]) -> Result<Document> {
    // ASTX is commonly a ZIP containing screenplay XML, but some exports contain the XML
    // directly; accept both before mapping vendor tags into Scrupulous paragraph kinds.
    let xml_text = if bytes.starts_with(&[0x50, 0x4b, 0x03, 0x04]) {
        let entries = zip::unpack(bytes)?;
        let entry = zip::find_entry_matching(&entries, |p| p.ends_with(".xml"))
            .ok_or_else(|| crate::Error::Invalid("No XML found in Adobe Story archive".into()))?;
        crate::decode_text(&entry.data)
    } else {
        crate::decode_text(bytes)
    };

    parse_astx_xml(&xml_text)
}

/// Writes an Adobe Story archive containing a screenplay XML document.
pub fn write(doc: &Document) -> Result<Vec<u8>> {
    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<story>\n");
    xml.push_str(&format!(
        "  <title>{}</title>\n  <author>{}</author>\n  <contact>{}</contact>\n  <script>\n",
        crate::xml_escape(&doc.title_page.title),
        crate::xml_escape(&doc.title_page.author),
        crate::xml_escape(&doc.title_page.contact),
    ));

    for paragraph in doc
        .paragraphs
        .iter()
        .filter(|paragraph| paragraph.kind.is_printed())
    {
        // The vendor schema has fewer paragraph types than Scrupulous. Map related kinds to
        // the closest supported tag while retaining the text and paragraph-level style.
        let tag = match paragraph.kind {
            Element::SceneHeading => "sceneheading",
            Element::Character => "character",
            Element::Parenthetical => "parenthetical",
            Element::Dialogue | Element::Lyrics => "dialogue",
            Element::Transition => "transition",
            Element::Shot => "shot",
            _ => "action",
        };
        let text = crate::export_style_runs(doc, paragraph, paragraph.style)
            .into_iter()
            .map(|(text, style)| crate::html::html_styled_text(&text, style, false, false))
            .collect::<String>();
        xml.push_str(&format!("    <{tag}>{text}</{tag}>\n"));
    }

    xml.push_str("  </script>\n</story>\n");
    zip::pack(&[("Screenplay.xml", xml.as_bytes(), true)])
}

pub fn parse_astx_xml(xml: &str) -> Result<Document> {
    let mut doc = Document::default();
    doc.paragraphs.clear();
    if let Some(title) = extract_simple_tag(xml, "title") {
        doc.title_page.title = title;
    }
    if let Some(author) = extract_simple_tag(xml, "author") {
        doc.title_page.author = author;
    }
    if let Some(contact) = extract_simple_tag(xml, "contact") {
        doc.title_page.contact = contact;
    }

    // Look for paragraph or element nodes in Adobe Story XML
    let mut cursor = 0;
    while cursor < xml.len() {
        if let Some(open) = xml[cursor..].find('<') {
            let start = cursor + open;
            if let Some(close) = xml[start..].find('>') {
                let end = start + close;
                let tag_raw = &xml[start + 1..end];
                cursor = end + 1;

                if tag_raw.starts_with('/') || tag_raw.starts_with('?') || tag_raw.starts_with('!')
                {
                    continue;
                }

                let lower_tag = tag_raw.to_lowercase();
                let tag_name = lower_tag.split_whitespace().next().unwrap_or("");

                if tag_name == "scene" || tag_name == "story" || tag_name == "document" {
                    continue;
                }

                let kind = if tag_name.contains("heading") || lower_tag.contains("scenenumber") {
                    Some(Element::SceneHeading)
                } else if tag_name.contains("character") || lower_tag.contains("character") {
                    Some(Element::Character)
                } else if tag_name.contains("parenthetical") {
                    Some(Element::Parenthetical)
                } else if tag_name.contains("dialogue") || tag_name.contains("dialog") {
                    Some(Element::Dialogue)
                } else if tag_name.contains("transition") {
                    Some(Element::Transition)
                } else if tag_name.contains("shot") {
                    Some(Element::Shot)
                } else if tag_name == "p" || tag_name.contains("action") {
                    Some(Element::Action)
                } else {
                    None
                };

                if let Some(elem_kind) = kind {
                    let close_marker = format!("</{tag_name}");
                    if let Some(content_end) = xml[cursor..].to_lowercase().find(&close_marker) {
                        let inner = &xml[cursor..cursor + content_end];
                        cursor += content_end;
                        let style = inline_style(inner);
                        let text = crate::html::decode_html_entities(inner);
                        // Clean inner XML tags if any
                        let clean = strip_tags(&text).trim().to_string();
                        if !clean.is_empty() {
                            let mut p = Paragraph::new(doc.allocate_id()?, elem_kind, clean);
                            p.style.bold |= style.bold;
                            p.style.italic = style.italic;
                            p.style.underline = style.underline;
                            p.style.strikethrough = style.strikethrough;
                            if elem_kind == Element::SceneHeading {
                                p.style.bold = true;
                            }
                            doc.paragraphs.push(p);
                        }
                    }
                }
            } else {
                break;
            }
        } else {
            break;
        }
    }

    if doc.paragraphs.is_empty() {
        // Fallback to text heuristic
        let clean = strip_tags(xml);
        return crate::text::read_unformatted(&clean);
    }

    Ok(doc)
}

fn inline_style(xml: &str) -> TextStyle {
    let lower = xml.to_ascii_lowercase();
    let has =
        |tag: &str| lower.contains(&format!("<{tag}>")) || lower.contains(&format!("<{tag} "));
    TextStyle {
        bold: has("b") && lower.contains("</b") || has("strong") && lower.contains("</strong"),
        italic: has("i") && lower.contains("</i") || has("em") && lower.contains("</em"),
        underline: has("u") && lower.contains("</u"),
        strikethrough: (has("s") && lower.contains("</s"))
            || (has("strike") && lower.contains("</strike"))
            || (has("del") && lower.contains("</del")),
        highlight: false,
    }
}

fn extract_simple_tag(xml: &str, tag: &str) -> Option<String> {
    let lower = xml.to_ascii_lowercase();
    let opening = format!("<{tag}");
    let start = lower.find(&opening)?;
    let content_start = xml[start..].find('>')? + start + 1;
    let closing = format!("</{tag}");
    let content_end = content_start + lower[content_start..].find(&closing)?;
    let decoded = crate::html::decode_html_entities(&xml[content_start..content_end]);
    let value = strip_tags(&decoded).trim().to_string();
    (!value.is_empty()).then_some(value)
}

fn strip_tags(input: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in input.chars() {
        if c == '<' {
            in_tag = true;
        } else if c == '>' {
            in_tag = false;
        } else if !in_tag {
            out.push(c);
        }
    }
    out
}
