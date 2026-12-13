//! AsciiDoc screenplay and novel export.
use scrupulous_studio_doc::{Document, Element, Paragraph, TextStyle, TitleAlignment, TitleField};

pub fn write(doc: &Document) -> String {
    let projected = crate::project_export_emphasis(doc);
    let doc = projected.as_ref();
    if doc.kind.is_long_form() {
        return write_novel(doc);
    }
    // Standard AsciiDoc has headings and inline styles but no screenplay roles; paragraph
    // attributes emitted below provide a reversible Scrupulous role hint.
    let mut out = String::new();
    let title = doc.title_page.title.trim();
    if !title.is_empty() {
        let format = doc.title_page.format(TitleField::Title);
        out.push_str("= ");
        out.push_str(&styled_text(
            title,
            format.style,
            format.uppercase,
            format.strikethrough,
        ));
        out.push('\n');
    }
    out.push_str(":doctype: article\n:lang: en\n\n");

    if doc.include_title_page {
        if has_title_metadata(doc) {
            write_title_metadata(&mut out, doc);
        }
        if has_title_page(doc) {
            out.push_str("<<<\n\n");
        }
    }

    for paragraph in &doc.paragraphs {
        write_paragraph(&mut out, paragraph);
    }
    out
}

fn write_novel(doc: &Document) -> String {
    let mut out = String::new();
    let title = doc.title_page.title.trim();
    if !title.is_empty() {
        let format = doc.title_page.format(TitleField::Title);
        out.push_str("= ");
        out.push_str(&styled_text(
            title,
            format.style,
            format.uppercase,
            format.strikethrough,
        ));
        out.push('\n');
    }
    out.push_str(":doctype: book\n:lang: en\n:toc:\n\n");
    if doc.include_title_page && has_title_metadata(doc) {
        out.push_str("[.novel-title-page]\n--\n");
        for (field, role) in [
            (TitleField::Credit, "credit"),
            (TitleField::Author, "author"),
            (TitleField::Source, "source"),
            (TitleField::DraftDate, "draft-date"),
            (TitleField::Contact, "contact"),
        ] {
            let text = doc.title_page.text(field);
            if text.trim().is_empty() {
                continue;
            }
            let format = doc.title_page.format(field);
            out.push_str(&format!(
                "[.novel-title-field.{role}.{}]\n",
                title_alignment_role(format.alignment)
            ));
            out.push_str(&styled_text(
                text,
                format.style,
                format.uppercase,
                format.strikethrough,
            ));
            out.push_str("\n\n");
        }
        out.push_str("--\n\n");
    }
    if doc.include_title_page && has_title_page(doc) {
        out.push_str("<<<\n\n");
    }

    for paragraph in &doc.paragraphs {
        if paragraph.kind == Element::PageBreak {
            out.push_str("<<<\n\n");
            continue;
        }
        if !paragraph.kind.is_printed() {
            continue;
        }
        let name = doc.element_name(paragraph);
        let text = doc.paragraph_text(paragraph);
        let style = doc.paragraph_style(paragraph);
        let content = styled_text(&text, style, false, false);
        match name {
            "Chapter Title" => {
                out.push_str("[.chapter-title]\n== ");
                out.push_str(&content);
                out.push_str("\n\n");
            }
            "Part Heading" => {
                out.push_str("[.part-heading]\n== ");
                out.push_str(&content);
                out.push_str("\n\n");
            }
            "Chapter Subtitle" => {
                out.push_str("[.chapter-subtitle]\n=== ");
                out.push_str(&content);
                out.push_str("\n\n");
            }
            "Poetry / Verse" => write_novel_role(&mut out, "poetry", &content),
            "Block Quote" | "Epigraph" => write_novel_role(&mut out, "block-quote", &content),
            "Attribution" => write_novel_role(&mut out, "attribution", &content),
            "Scene Break" => write_novel_role(&mut out, "scene-break", &content),
            _ => write_novel_role(&mut out, novel_role(name), &content),
        }
    }
    out
}

fn write_novel_role(out: &mut String, role: &str, content: &str) {
    out.push_str(&format!("[.novel-paragraph.{role}]\n{content}\n\n"));
}

fn novel_role(name: &str) -> &'static str {
    match name {
        "First Paragraph" => "first-paragraph",
        "Body Text" => "body-text",
        "Flush Paragraph" => "flush-paragraph",
        "Chapter Subtitle" => "chapter-subtitle",
        _ => "body-text",
    }
}

fn title_alignment_role(alignment: TitleAlignment) -> &'static str {
    match alignment {
        TitleAlignment::Left => "text-left",
        TitleAlignment::Center => "text-center",
        TitleAlignment::Right => "text-right",
        TitleAlignment::Justify => "text-justify",
    }
}

fn has_title_page(doc: &Document) -> bool {
    TitleField::ALL
        .iter()
        .any(|field| !doc.title_page.text(*field).trim().is_empty())
}

fn has_title_metadata(doc: &Document) -> bool {
    [
        TitleField::Credit,
        TitleField::Author,
        TitleField::Source,
        TitleField::DraftDate,
        TitleField::Contact,
    ]
    .iter()
    .any(|field| !doc.title_page.text(*field).trim().is_empty())
}

fn write_title_metadata(out: &mut String, doc: &Document) {
    out.push_str("[.title-page]\n--\n");
    for (field, role) in [
        (TitleField::Credit, "credit"),
        (TitleField::Author, "author"),
        (TitleField::Source, "source"),
        (TitleField::DraftDate, "draft-date"),
        (TitleField::Contact, "contact"),
    ] {
        let text = doc.title_page.text(field);
        if text.trim().is_empty() {
            continue;
        }
        let format = doc.title_page.format(field);
        let alignment = match format.alignment {
            TitleAlignment::Left => "text-left",
            TitleAlignment::Center => "text-center",
            TitleAlignment::Right => "text-right",
            TitleAlignment::Justify => "text-justify",
        };
        out.push_str(&format!("[.title-page-field.{role}.{alignment}]\n"));
        out.push_str(&styled_text(
            text,
            format.style,
            format.uppercase,
            format.strikethrough,
        ));
        out.push_str("\n\n");
    }
    out.push_str("--\n\n");
}

fn write_paragraph(out: &mut String, paragraph: &Paragraph) {
    if paragraph.kind == Element::PageBreak {
        out.push_str("<<<\n\n");
        return;
    }

    let mut source = match paragraph.kind {
        Element::SceneHeading | Element::Character | Element::Transition | Element::Shot => {
            paragraph.text.to_uppercase()
        }
        _ => paragraph.text.clone(),
    };
    if paragraph.kind == Element::SceneHeading {
        if let Some(number) = paragraph
            .scene_number
            .as_deref()
            .filter(|n| !n.trim().is_empty())
        {
            if !source.starts_with(number) {
                source = format!("{number} {source}");
            }
        }
    }
    if paragraph.kind == Element::Parenthetical {
        let trimmed = source.trim();
        if !(trimmed.starts_with('(') && trimmed.ends_with(')')) {
            source = format!("({trimmed})");
        }
    }

    let role = match paragraph.kind {
        Element::SceneHeading => "scene-heading",
        Element::Action => "action",
        Element::General => "general",
        Element::Character => "character",
        Element::Parenthetical => "parenthetical",
        Element::Dialogue => "dialogue",
        Element::Transition => "transition",
        Element::Shot => "shot",
        Element::Centered => "centered",
        Element::Lyrics => "lyrics",
        Element::Section => "section",
        Element::Synopsis => "synopsis",
        Element::PageBreak => return,
    };

    out.push_str(&format!("[.screenplay-element.{role}]\n"));
    out.push_str(&styled_text(&source, paragraph.style, false, false));
    out.push_str("\n\n");
}

fn styled_text(text: &str, style: TextStyle, uppercase: bool, strikethrough: bool) -> String {
    let text = if uppercase {
        text.to_uppercase()
    } else {
        text.to_owned()
    };
    let mut value = escape_text(&text);
    let mut roles = Vec::new();
    if style.underline {
        roles.push("underline");
    }
    if style.strikethrough || strikethrough {
        roles.push("line-through");
    }
    if !roles.is_empty() {
        value = format!("[.{}]#{value}#", roles.join("."));
    }
    if style.italic {
        value = format!("__{value}__");
    }
    if style.bold {
        value = format!("**{value}**");
    }
    value
}

fn escape_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut line_start = true;
    for ch in text.chars() {
        if ch == '\n' {
            out.push_str(" +\n");
            line_start = true;
            continue;
        }
        if line_start && !ch.is_whitespace() {
            if matches!(ch, '=' | '.' | '-' | '|' | '/' | '>' | '<') {
                out.push('\\');
            }
            line_start = false;
        }
        match ch {
            '\\' => out.push_str("\\\\"),
            ':' => out.push_str("\\:"),
            '\'' => out.push_str("\\'"),
            '*' | '_' | '#' | '+' | '^' | '~' | '`' | '{' | '}' | '[' | ']' => {
                out.push('\\');
                out.push(ch);
            }
            '\r' => {}
            _ => out.push(ch),
        }
    }
    out
}
