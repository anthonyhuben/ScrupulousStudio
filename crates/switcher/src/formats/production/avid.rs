//! Avid Media Composer Script-Based Editing text export and import adapter.
use crate::Result;
use scrupulous_studio_doc::{Document, Element, Paragraph};

pub fn write(doc: &Document) -> String {
    let projected = crate::project_export_emphasis(doc);
    let doc = projected.as_ref();
    let mut out = String::new();
    let mut scene_number = 1;

    for (i, p) in doc.paragraphs.iter().enumerate() {
        if !p.kind.is_printed() {
            continue;
        }
        if i > 0 && !out.ends_with("\n\n") {
            out.push('\n');
        }

        // Avid's text interchange encodes element roles through tab columns instead of tags;
        // these positions are intentionally paired with the indentation thresholds in `read`.
        match p.kind {
            Element::SceneHeading => {
                let text = p.text.to_uppercase();
                let heading = if !doc.show_scene_numbers {
                    text
                } else if let Some(num) = &p.scene_number {
                    format!("{num}\t{text}")
                } else {
                    let h = format!("{scene_number}\t{text}");
                    scene_number += 1;
                    h
                };
                out.push('\n');
                out.push_str(&heading);
                out.push('\n');
            }
            Element::Action | Element::General => {
                out.push_str(&p.text);
                out.push('\n');
            }
            Element::Character => {
                out.push_str("\t\t\t");
                out.push_str(&p.text.to_uppercase());
                out.push('\n');
            }
            Element::Parenthetical => {
                let raw = p.text.trim();
                out.push_str("\t\t");
                if raw.starts_with('(') && raw.ends_with(')') {
                    out.push_str(raw);
                } else {
                    out.push('(');
                    out.push_str(raw);
                    out.push(')');
                }
                out.push('\n');
            }
            Element::Dialogue => {
                out.push_str("\t\t");
                out.push_str(&p.text);
                out.push('\n');
            }
            Element::Transition => {
                out.push_str("\t\t\t\t\t");
                out.push_str(&p.text.to_uppercase());
                out.push('\n');
            }
            Element::Shot => {
                out.push_str(&p.text.to_uppercase());
                out.push('\n');
            }
            Element::PageBreak => {
                out.push_str("\n\t\t--- PAGE BREAK ---\n\n");
            }
            _ => {
                out.push_str(&p.text);
                out.push('\n');
            }
        }
    }

    out
}

pub fn read(text: &str) -> Result<Document> {
    let mut doc = Document::default();
    doc.paragraphs.clear();

    fn push_p(doc: &mut Document, kind: Element, text: impl Into<String>) -> Result<()> {
        let id = doc.allocate_id()?;
        let mut p = Paragraph::new(id, kind, text);
        if kind == Element::SceneHeading {
            p.style.bold = true;
        }
        doc.paragraphs.push(p);
        Ok(())
    }

    for line in text.lines() {
        let trimmed = line.trim_end();
        if trimmed.is_empty() {
            continue;
        }

        // Only leading tabs carry structural meaning. Spaces and paragraph sequence are not
        // reliable in Avid exports, so unindented lines fall back to scene-heading detection.
        let tabs = line.chars().take_while(|c| *c == '\t').count();
        let content = line.trim();

        if tabs >= 5 {
            push_p(&mut doc, Element::Transition, content.to_uppercase())?;
        } else if tabs >= 3 {
            push_p(&mut doc, Element::Character, content.to_uppercase())?;
        } else if tabs == 2 && content.starts_with('(') && content.ends_with(')') {
            push_p(&mut doc, Element::Parenthetical, content)?;
        } else if tabs == 2 {
            push_p(&mut doc, Element::Dialogue, content)?;
        } else {
            let is_heading = content.contains("INT.")
                || content.contains("EXT.")
                || content.starts_with("INT ")
                || content.starts_with("EXT ")
                || content.contains("INT/EXT")
                || content.contains("I/E");
            if is_heading {
                let (scene_num, heading_text) = if let Some((num, rest)) = content.split_once('\t')
                {
                    (Some(num.trim().to_string()), rest.trim())
                } else if let Some((num, rest)) = content.split_once(char::is_whitespace)
                    && num.chars().all(|c| c.is_ascii_digit())
                {
                    (Some(num.to_string()), rest.trim())
                } else {
                    (None, content)
                };
                let id = doc.allocate_id()?;
                let mut p = Paragraph::new(id, Element::SceneHeading, heading_text.to_uppercase());
                p.style.bold = true;
                p.scene_number = scene_num;
                doc.paragraphs.push(p);
            } else {
                push_p(&mut doc, Element::Action, content)?;
            }
        }
    }

    if doc.paragraphs.is_empty() {
        push_p(&mut doc, Element::Action, "")?;
    }

    Ok(doc)
}
