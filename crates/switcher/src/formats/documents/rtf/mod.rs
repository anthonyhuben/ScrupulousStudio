//! Rich Text Format (RTF) screenplay and novel export, plus import adapter.
use crate::Result;
use scrupulous_studio_doc::{Document, Element, TextStyle, TitleAlignment, TitleField};

mod import;
pub use import::read_bytes;

pub fn write(doc: &Document) -> String {
    write_internal(doc, false)
}

pub fn write_scrivener(doc: &Document) -> String {
    write_internal(doc, true)
}

/// Writes RTF for Scrivener's Import and Split. With splitting enabled, a standalone `#`
/// marks each screenplay scene heading or each novel chapter and part heading.
pub fn write_scrivener_with_options(doc: &Document, split_at_scene_headings: bool) -> String {
    write_internal(doc, split_at_scene_headings)
}

fn write_internal(doc: &Document, scrivener_split: bool) -> String {
    if doc.kind.is_long_form() {
        return write_novel(doc, scrivener_split);
    }
    let mut out = String::new();
    // Declare Windows-1252 as the legacy byte code page, then let `rtf_escape` emit non-ASCII
    // characters as signed UTF-16 `\uN?` escapes so Unicode text survives older RTF readers.
    out.push_str("{\\rtf1\\ansi\\ansicpg1252\\deff0\\nouicompat\n");
    out.push_str(
        "{\\fonttbl{\\f0\\fnil\\fcharset0 Courier;}{\\f1\\fnil\\fcharset0 Courier-Bold;}}\n",
    );
    out.push_str("{\\colortbl ;\\red0\\green0\\blue0;}\n");
    out.push_str(&write_info(doc));
    let (paper_width, paper_height) = doc.paper.size();
    out.push_str(&format!(
        "\\viewkind4\\uc1\\paperw{}\\paperh{}\n",
        (paper_width * 20.0).round() as u32,
        (paper_height * 20.0).round() as u32
    ));
    out.push_str("\\f0\\fs24\n"); // 12pt Courier

    // Title page
    if doc.include_title_page && !doc.title_page.title.trim().is_empty() {
        out.push_str("\\pard\\qc\\sb1440\\sa240\\b\\ul\\fs28 ");
        out.push_str(&rtf_escape(&doc.title_page.title.to_uppercase()));
        out.push_str("\\b0\\ul0\\fs24\\par\n");

        if !doc.title_page.author.trim().is_empty() {
            out.push_str("\\pard\\qc\\sb240\\sa480 written by\\par\n");
            out.push_str("\\pard\\qc\\sb0\\sa1440 ");
            out.push_str(&rtf_escape(&doc.title_page.author));
            out.push_str("\\par\n");
        }
        if !doc.title_page.contact.trim().is_empty() {
            out.push_str("\\pard\\ql\\sb2880\\sa0\\fs20 ");
            out.push_str(&rtf_escape(&doc.title_page.contact).replace('\n', "\\line "));
            out.push_str("\\fs24\\par\n");
        }
        out.push_str("\\page\n");
    }

    for p in &doc.paragraphs {
        if !p.kind.is_printed() {
            continue;
        }

        if scrivener_split && p.kind == Element::SceneHeading {
            // Keep the delimiter in its own paragraph so Import and Split can consume it
            // while leaving the scene heading as text in the new section.
            out.push_str("\\pard\\qc\\sb480\\sa240\\b #\\b0\\par\n");
        }

        let formatted = crate::export_style_runs(doc, p, p.style)
            .into_iter()
            .map(|(text, mut style)| {
                if matches!(p.kind, Element::SceneHeading | Element::Shot) {
                    style.bold = false;
                }
                rtf_styled_text(&text, style, false, false)
            })
            .collect::<String>();

        // RTF carries screenplay layout through paragraph controls (indents/spacing) and text
        // controls (caps/emphasis); the importer uses those same signals to infer element roles.
        match p.kind {
            Element::SceneHeading => {
                out.push_str("\\pard\\sb240\\sa120\\li0\\ri0\\b\\caps ");
                if let Some(num) = &p.scene_number {
                    out.push_str(&format!("{num} "));
                }
                out.push_str(&formatted);
                out.push_str("\\b0\\caps0\\par\n");
            }
            Element::Action | Element::General => {
                out.push_str("\\pard\\sb0\\sa120\\li0\\ri0 ");
                out.push_str(&formatted);
                out.push_str("\\par\n");
            }
            Element::Character => {
                out.push_str("\\pard\\sb180\\sa0\\li2880\\ri0\\caps ");
                out.push_str(&formatted);
                out.push_str("\\caps0\\par\n");
            }
            Element::Parenthetical => {
                let trimmed = formatted.trim();
                let wrapped = if p.text.trim().starts_with('(') && p.text.trim().ends_with(')') {
                    trimmed.to_string()
                } else {
                    format!("({trimmed})")
                };
                out.push_str("\\pard\\sb0\\sa0\\li2160\\ri2160 ");
                out.push_str(&wrapped);
                out.push_str("\\par\n");
            }
            Element::Dialogue => {
                out.push_str("\\pard\\sb0\\sa120\\li1440\\ri2160 ");
                out.push_str(&formatted);
                out.push_str("\\par\n");
            }
            Element::Transition => {
                out.push_str("\\pard\\sb120\\sa120\\li5760\\ri0\\caps ");
                out.push_str(&formatted);
                out.push_str("\\caps0\\par\n");
            }
            Element::Shot => {
                out.push_str("\\pard\\sb180\\sa60\\li0\\ri0\\b\\caps ");
                out.push_str(&formatted);
                out.push_str("\\b0\\caps0\\par\n");
            }
            Element::PageBreak => {
                out.push_str("\\page\n");
            }
            _ => {
                out.push_str("\\pard\\sb0\\sa120\\li0\\ri0 ");
                out.push_str(&formatted);
                out.push_str("\\par\n");
            }
        }
    }

    out.push_str("}\n");
    out
}

fn write_novel(doc: &Document, scrivener_split: bool) -> String {
    let mut out = String::new();
    let (page_width, page_height) = doc.paper.size();
    let page_width = (page_width * 20.0).round() as u32;
    let page_height = (page_height * 20.0).round() as u32;
    let page_width_inches = page_width as f32 / 1440.0;
    out.push_str("{\\rtf1\\ansi\\ansicpg1252\\deff0\\nouicompat\n");
    out.push_str("{\\fonttbl{\\f0\\froman\\fcharset0 Times New Roman;}}\n");
    out.push_str(&write_info(doc));
    out.push_str(&format!(
        "\\viewkind4\\uc1\\paperw{page_width}\\paperh{page_height}"
    ));
    out.push_str("\\margl1440\\margr1440\\margt1440\\margb1440\\headery720\n");
    if doc.kind.is_academic_writing()
        && doc.header_footer.show_header
        && !doc.header_footer.header.trim().is_empty()
    {
        out.push_str("{\\header\\pard\\qr\\sb0\\sa0\\sl240\\slmult1\\fs24 ");
        out.push_str(&rtf_header_text(&doc.header_footer.header, doc));
        out.push_str("\\par}\n");
    }
    out.push_str("\\f0\\fs24\\sl276\\slmult1\n");

    if doc.include_title_page && has_novel_title_page(doc) {
        for field in TitleField::ALL {
            let value = doc.title_page.text(field);
            if value.trim().is_empty() {
                continue;
            }
            let format = doc.title_page.format(field);
            let alignment = match format.alignment {
                TitleAlignment::Left => "\\ql",
                TitleAlignment::Center => "\\qc",
                TitleAlignment::Right => "\\qr",
                TitleAlignment::Justify => "\\qj",
            };
            let size = if field == TitleField::Title { 36 } else { 24 };
            out.push_str(&format!("\\pard{alignment}\\sb240\\sa240\\fs{size} "));
            out.push_str(&rtf_styled_text(
                value,
                format.style,
                format.uppercase,
                format.strikethrough,
            ));
            out.push_str("\\fs24\\par\n");
        }
        out.push_str("\\page\n");
    }

    let mut has_written_paragraph = false;
    for paragraph in &doc.paragraphs {
        if paragraph.kind == Element::PageBreak {
            out.push_str("\\page\n");
            has_written_paragraph = false;
            continue;
        }
        if !paragraph.kind.is_printed() {
            continue;
        }
        let name = doc.element_name(paragraph);
        let format = doc.element_format_ref(paragraph);
        if format.start_new_page && has_written_paragraph {
            out.push_str("\\page\n");
        }
        if scrivener_split && matches!(name, "Chapter Title" | "Part Heading") {
            out.push_str("\\pard\\qc\\sb480\\sa240 #\\par\n");
        }
        let style = doc.paragraph_style(paragraph);
        let size = (format.font_size * 2.0).round() as u16;
        let before = (format.space_before.max(0.0) * 1440.0).round() as u32;
        let line_spacing = (format.spacing.max(0.5) * 240.0).round() as i32;
        let formatted = crate::export_style_runs(doc, paragraph, style)
            .into_iter()
            .map(|(text, style)| rtf_styled_text(&text, style, format.uppercase, false))
            .collect::<String>();
        let align = match format.alignment {
            TitleAlignment::Left => "\\ql",
            TitleAlignment::Center => "\\qc",
            TitleAlignment::Right => "\\qr",
            TitleAlignment::Justify => "\\qj",
        };
        let left = ((format.left - 1.0).max(0.0) * 1440.0).round() as u32;
        let right = ((page_width_inches - format.right - 1.0).max(0.0) * 1440.0).round() as u32;
        let first_line = (format.first_line_indent * 1440.0).round() as i32;
        let paragraph_after = if doc.kind.is_academic_writing() {
            0
        } else {
            160
        };
        out.push_str(&format!(
            "\\pard{align}\\sb{before}\\sa{paragraph_after}\\li{left}\\ri{right}\\fi{first_line}\\sl{line_spacing}\\slmult1\\fs{size} "
        ));
        let force_italic = !doc.kind.is_academic_writing()
            && matches!(name, "Block Quote" | "Epigraph" | "Attribution");
        if force_italic && !style.italic {
            out.push_str("\\i ");
        }
        out.push_str(&formatted);
        if force_italic && !style.italic {
            out.push_str("\\i0 ");
        }
        out.push_str("\\fs24\\par\n");
        has_written_paragraph = true;
    }

    out.push_str("}\n");
    out
}

fn rtf_header_text(template: &str, doc: &Document) -> String {
    let last_name = doc
        .paragraphs
        .iter()
        .find(|paragraph| doc.element_name(paragraph) == "MLA Name")
        .map(|paragraph| paragraph.text.trim())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| doc.title_page.author.trim())
        .split_whitespace()
        .last()
        .unwrap_or("");
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        out.push_str(&rtf_escape(&rest[..start]));
        let token_start = &rest[start + 2..];
        let Some(end) = token_start.find("}}") else {
            out.push_str(&rtf_escape(&rest[start..]));
            return out;
        };
        let key = token_start[..end].trim();
        match key {
            "Last Name" => out.push_str(&rtf_escape(last_name)),
            "Page" | "Page #" | "Label" => out.push_str(&format!(
                "{{\\field{{\\*\\fldinst PAGE}}{{\\fldrslt {}}}}}",
                doc.header_footer.starting_page.max(1)
            )),
            "Title" | "File Name" | "FileName" => {
                out.push_str(&rtf_escape(doc.title_page.title.trim()))
            }
            "Author" => out.push_str(&rtf_escape(doc.title_page.author.trim())),
            "Date" | "Last Revised" => out.push_str(&rtf_escape(doc.title_page.draft_date.trim())),
            "Scene" | "Recipient" => {}
            _ => out.push_str(&rtf_escape(&rest[start..end + 4])),
        }
        rest = &token_start[end + 2..];
    }
    out.push_str(&rtf_escape(rest));
    out
}

fn has_novel_title_page(doc: &Document) -> bool {
    TitleField::ALL
        .iter()
        .any(|field| !doc.title_page.text(*field).trim().is_empty())
}

fn write_info(doc: &Document) -> String {
    let mut out = String::from("{\\info\\uc1");
    if !doc.title_page.title.trim().is_empty() {
        out.push_str("{\\title ");
        out.push_str(&rtf_escape(&doc.title_page.title));
        out.push('}');
    }
    if !doc.title_page.author.trim().is_empty() {
        out.push_str("{\\author ");
        out.push_str(&rtf_escape(&doc.title_page.author));
        out.push('}');
    }
    out.push_str("}\n");
    out
}

fn rtf_styled_text(text: &str, style: TextStyle, uppercase: bool, strikethrough: bool) -> String {
    let text = if uppercase {
        text.to_uppercase()
    } else {
        text.to_owned()
    };
    let mut value = rtf_escape(&text);
    if style.bold {
        value = format!("\\b {value}\\b0 ");
    }
    if style.italic {
        value = format!("\\i {value}\\i0 ");
    }
    if style.underline {
        value = format!("\\ul {value}\\ul0 ");
    }
    if style.strikethrough || strikethrough {
        value = format!("\\strike {value}\\strike0 ");
    }
    value
}

/// Import RTF already supplied as UTF-8 text, including RTF embedded in XML strings.
/// Use [`read_bytes`] for files so the parser can apply legacy code pages to the original bytes.
pub fn read(rtf: &str) -> Result<Document> {
    import::read_string(rtf)
}

fn rtf_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '\t' => out.push_str("\\tab "),
            '\n' => out.push_str("\\line "),
            '\r' => {}
            _ if c.is_ascii_control() => {}
            _ if c.is_ascii() => out.push(c),
            _ => {
                // RTF's `\u` values are signed UTF-16 code units. A non-BMP character
                // uses two escapes, each followed by one fallback character under `\uc1`.
                let mut units = [0_u16; 2];
                for unit in c.encode_utf16(&mut units) {
                    out.push_str(&format!("\\u{}?", *unit as i16));
                }
            }
        }
    }
    out
}
