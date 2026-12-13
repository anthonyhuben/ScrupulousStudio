//! Open Screenplay Format XML export and import adapter.
use crate::{Result, xml_escape};
use scrupulous_studio_doc::{Document, Element, Paragraph};

pub fn write(doc: &Document) -> String {
    let projected = crate::project_export_emphasis(doc);
    let doc = projected.as_ref();
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<screenplay version=\"1.0\" xmlns=\"http://openscreenplayformat.org/schema\">\n");
    out.push_str("  <head>\n");
    out.push_str(&format!(
        "    <title>{}</title>\n",
        xml_escape(&doc.title_page.title)
    ));
    out.push_str(&format!(
        "    <author>{}</author>\n",
        xml_escape(&doc.title_page.author)
    ));
    out.push_str(&format!(
        "    <contact>{}</contact>\n",
        xml_escape(&doc.title_page.contact)
    ));
    out.push_str("  </head>\n");
    out.push_str("  <body>\n");

    let mut in_scene = false;
    let mut in_dialogue_block = false;
    let mut scene_num = 0;

    for p in &doc.paragraphs {
        if !p.kind.is_printed() {
            continue;
        }
        let escaped = xml_escape(&p.text);

        // OSF nests body text under scenes rather than using a flat paragraph list; keep each
        // heading as a scene boundary and group speaker turns into the format's dialogue block.
        if p.kind == Element::SceneHeading {
            if in_dialogue_block {
                out.push_str("      </dialogue-block>\n");
                in_dialogue_block = false;
            }
            if in_scene {
                out.push_str("    </scene>\n");
            }
            scene_num += 1;
            let num_attr = p
                .scene_number
                .as_ref()
                .map(|n| format!(" number=\"{}\"", xml_escape(n)))
                .unwrap_or_default();
            out.push_str(&format!("    <scene id=\"{scene_num}\"{num_attr}>\n"));
            out.push_str(&format!(
                "      <heading>{}</heading>\n",
                escaped.to_uppercase()
            ));
            in_scene = true;
            continue;
        }

        if !in_scene {
            scene_num += 1;
            out.push_str(&format!("    <scene id=\"{scene_num}\">\n"));
            in_scene = true;
        }

        match p.kind {
            Element::Character => {
                if in_dialogue_block {
                    out.push_str("      </dialogue-block>\n");
                }
                out.push_str("      <dialogue-block>\n");
                out.push_str(&format!(
                    "        <character>{}</character>\n",
                    escaped.to_uppercase()
                ));
                in_dialogue_block = true;
            }
            Element::Parenthetical => {
                let trimmed = escaped.trim();
                let wrapped = if trimmed.starts_with('(') && trimmed.ends_with(')') {
                    trimmed.to_string()
                } else {
                    format!("({trimmed})")
                };
                if in_dialogue_block {
                    out.push_str(&format!(
                        "        <parenthetical>{wrapped}</parenthetical>\n"
                    ));
                } else {
                    out.push_str(&format!("      <parenthetical>{wrapped}</parenthetical>\n"));
                }
            }
            Element::Dialogue => {
                if in_dialogue_block {
                    out.push_str(&format!("        <dialogue>{escaped}</dialogue>\n"));
                } else {
                    out.push_str(&format!("      <dialogue>{escaped}</dialogue>\n"));
                }
            }
            Element::Action | Element::General => {
                if in_dialogue_block {
                    out.push_str("      </dialogue-block>\n");
                    in_dialogue_block = false;
                }
                out.push_str(&format!("      <action>{escaped}</action>\n"));
            }
            Element::Transition => {
                if in_dialogue_block {
                    out.push_str("      </dialogue-block>\n");
                    in_dialogue_block = false;
                }
                out.push_str(&format!(
                    "      <transition>{}</transition>\n",
                    escaped.to_uppercase()
                ));
            }
            Element::Shot => {
                if in_dialogue_block {
                    out.push_str("      </dialogue-block>\n");
                    in_dialogue_block = false;
                }
                out.push_str(&format!("      <shot>{}</shot>\n", escaped.to_uppercase()));
            }
            Element::PageBreak => {
                if in_dialogue_block {
                    out.push_str("      </dialogue-block>\n");
                    in_dialogue_block = false;
                }
                out.push_str("      <page-break/>\n");
            }
            Element::SceneHeading => unreachable!(),
            _ => {
                if in_dialogue_block {
                    out.push_str("      </dialogue-block>\n");
                    in_dialogue_block = false;
                }
                out.push_str(&format!("      <action>{escaped}</action>\n"));
            }
        }
    }

    if in_dialogue_block {
        out.push_str("      </dialogue-block>\n");
    }
    if in_scene {
        out.push_str("    </scene>\n");
    }
    out.push_str("  </body>\n");
    out.push_str("</screenplay>\n");
    out
}

pub fn read(xml: &str) -> Result<Document> {
    // Fade In shares some XML vocabulary with OSF, so let its reader handle its own root and
    // project metadata before applying this simpler scene-oriented parser.
    if xml.contains("<document") && xml.contains("<paragraphs") {
        if let Ok(doc) = crate::fadein::read_xml(xml) {
            return Ok(doc);
        }
    }
    let mut doc = Document::default();
    doc.paragraphs.clear();

    // Parse head metadata
    if let Some(title) = extract_tag(xml, "title") {
        doc.title_page.title = title;
    }
    if let Some(author) = extract_tag(xml, "author") {
        doc.title_page.author = author;
    }
    if let Some(contact) = extract_tag(xml, "contact") {
        doc.title_page.contact = contact;
    }

    // Tokenize tags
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

                let tag_name = tag_raw
                    .split_whitespace()
                    .next()
                    .unwrap_or("")
                    .to_lowercase();
                if matches!(
                    tag_name.as_str(),
                    "heading"
                        | "action"
                        | "character"
                        | "parenthetical"
                        | "dialogue"
                        | "transition"
                        | "shot"
                ) {
                    let close_tag = format!("</{tag_name}>");
                    if let Some(content_end) = xml[cursor..].find(&close_tag) {
                        let content = &xml[cursor..cursor + content_end];
                        cursor += content_end + close_tag.len();
                        let decoded = crate::html::decode_html_entities(content)
                            .trim()
                            .to_string();
                        if !decoded.is_empty() {
                            let kind = match tag_name.as_str() {
                                "heading" => Element::SceneHeading,
                                "action" => Element::Action,
                                "character" => Element::Character,
                                "parenthetical" => Element::Parenthetical,
                                "dialogue" => Element::Dialogue,
                                "transition" => Element::Transition,
                                "shot" => Element::Shot,
                                _ => Element::Action,
                            };
                            let mut p = Paragraph::new(doc.allocate_id()?, kind, decoded);
                            if kind == Element::SceneHeading {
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
        let id = doc.allocate_id()?;
        doc.paragraphs.push(Paragraph::new(id, Element::Action, ""));
    }

    Ok(doc)
}

fn extract_tag(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&close)? + start;
    Some(
        crate::html::decode_html_entities(&xml[start..end])
            .trim()
            .to_string(),
    )
}
