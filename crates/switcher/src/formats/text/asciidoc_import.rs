//! Bounded AsciiDoc text import for screenplay and novel documents.
//!
//! This reader handles Scrupulous's exported roles and common AsciiDoc
//! document structure. It deliberately treats the input as text; it does not
//! execute attributes, includes, macros, or extensions.
use crate::{Error, Result};
use scrupulous_studio_doc::{
    Document, DocumentKind, Element, MAX_FILE_BYTES, MAX_PARAGRAPHS, Paragraph, TextStyle,
    TitleAlignment, TitleField, TitleFormat,
};

#[derive(Default)]
struct BlockInfo {
    role: Option<String>,
    alignment: Option<TitleAlignment>,
    open_block: bool,
}

pub fn read(source: &str) -> Result<Document> {
    if source.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid("AsciiDoc input exceeds 16 MiB".into()));
    }
    let normalized = source
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let lines: Vec<&str> = normalized.lines().collect();
    // The exporter marks novels with the book doctype and custom paragraph/title roles; generic
    // AsciiDoc without those hints is treated as screenplay-like content.
    let is_novel = lines.iter().any(|line| {
        let line = line.trim();
        line.eq_ignore_ascii_case(":doctype: book")
            || line.starts_with("[.novel-paragraph.")
            || line.starts_with("[.novel-title-field.")
    });
    let mut doc = if is_novel {
        Document::new_novel()
    } else {
        Document::default()
    };
    doc.paragraphs.clear();
    doc.next_id = 1;
    doc.include_title_page = false;

    let mut info = BlockInfo::default();
    let mut in_title_page = false;
    let mut body_started = false;
    let mut first_title_seen = false;
    let mut index = 0;
    while index < lines.len() {
        let raw = lines[index];
        let line = raw.trim();
        if line.is_empty() || line.starts_with("//") {
            index += 1;
            continue;
        }
        if line == "--" {
            info.open_block = !info.open_block;
            index += 1;
            continue;
        }
        if let Some((role, alignment)) = block_attribute(line) {
            info.role = role.or(info.role);
            info.alignment = alignment.or(info.alignment);
            if info.role.as_deref() == Some("title-page")
                || info.role.as_deref() == Some("novel-title-page")
            {
                in_title_page = true;
                doc.include_title_page = true;
            }
            index += 1;
            continue;
        }
        if let Some(title) = document_title(line) {
            if !first_title_seen {
                let (text, style) = inline_text(title);
                doc.title_page.title = text;
                doc.title_page.set_format(
                    TitleField::Title,
                    TitleFormat {
                        style,
                        ..doc.title_page.format(TitleField::Title)
                    },
                );
                doc.include_title_page = true;
                first_title_seen = true;
                index += 1;
                continue;
            }
        }
        if line == "<<<" {
            push(
                &mut doc,
                Element::PageBreak,
                String::new(),
                TextStyle::default(),
            )?;
            body_started = true;
            info = BlockInfo::default();
            in_title_page = false;
            index += 1;
            continue;
        }
        if let Some((level, heading)) = section_heading(line) {
            let (text, style) = inline_text(heading);
            if is_title_metadata_role(info.role.as_deref()) {
                set_title_field(&mut doc, info.role.as_deref().unwrap_or_default(), &text);
                if let Some(alignment) = info.alignment {
                    set_title_alignment(
                        &mut doc,
                        info.role.as_deref().unwrap_or_default(),
                        alignment,
                    );
                }
            } else if doc.kind == DocumentKind::Novel {
                let name = match info.role.as_deref() {
                    Some("chapter-title") => "Chapter Title",
                    Some("part-heading") => "Part Heading",
                    Some("chapter-subtitle") => "Chapter Subtitle",
                    _ if level == 1 => "Part Heading",
                    _ if level == 2 => "Chapter Title",
                    _ => "Chapter Subtitle",
                };
                push_novel(&mut doc, name, text, style)?;
                body_started = true;
            } else {
                let kind = if is_scene_heading(&text) {
                    Element::SceneHeading
                } else {
                    Element::Section
                };
                push(&mut doc, kind, text, style)?;
                body_started = true;
            }
            info = BlockInfo::default();
            in_title_page = false;
            index += 1;
            continue;
        }
        if line.starts_with(':')
            && let Some((name, value)) = attribute(line)
        {
            if !body_started {
                match name.to_ascii_lowercase().as_str() {
                    "author" => {
                        doc.title_page.author = inline_text(value).0;
                        doc.include_title_page = true;
                    }
                    "revdate" | "date" => {
                        doc.title_page.draft_date = inline_text(value).0;
                        doc.include_title_page = true;
                    }
                    _ => {}
                }
            }
            index += 1;
            continue;
        }
        if line.starts_with('=') && line.trim_start_matches('=').starts_with(' ') {
            index += 1;
            continue;
        }

        let start = index;
        let mut paragraph_lines = Vec::new();
        while index < lines.len() {
            let current = lines[index].trim();
            if current.is_empty()
                || current.starts_with("//")
                || current == "<<<"
                || current == "--"
                || block_attribute(current).is_some()
                || section_heading(current).is_some()
                || document_title(current).is_some()
            {
                break;
            }
            paragraph_lines.push(lines[index].trim());
            index += 1;
        }
        if index == start {
            index += 1;
            continue;
        }
        let text = join_lines(&paragraph_lines);
        if in_title_page || is_title_metadata_role(info.role.as_deref()) {
            let (plain, style) = inline_text(&text);
            match info.role.as_deref() {
                Some("title-page-field.title") | Some("novel-title-field.title") => {
                    doc.title_page.title = plain;
                    set_title_style(&mut doc, TitleField::Title, style);
                }
                Some("title-page-field.credit") | Some("novel-title-field.credit") => {
                    doc.title_page.credit = plain;
                    set_title_style(&mut doc, TitleField::Credit, style);
                }
                Some("title-page-field.author") | Some("novel-title-field.author") => {
                    doc.title_page.author = plain;
                    set_title_style(&mut doc, TitleField::Author, style);
                }
                Some("title-page-field.source") | Some("novel-title-field.source") => {
                    doc.title_page.source = plain;
                    set_title_style(&mut doc, TitleField::Source, style);
                }
                Some("title-page-field.draft-date") | Some("novel-title-field.draft-date") => {
                    doc.title_page.draft_date = plain;
                    set_title_style(&mut doc, TitleField::DraftDate, style);
                }
                Some("title-page-field.contact") | Some("novel-title-field.contact") => {
                    doc.title_page.contact = plain;
                    set_title_style(&mut doc, TitleField::Contact, style);
                }
                _ => {}
            }
            if let Some(alignment) = info.alignment {
                if let Some(field) = title_field(info.role.as_deref().unwrap_or_default()) {
                    set_title_alignment(
                        &mut doc,
                        info.role.as_deref().unwrap_or_default(),
                        alignment,
                    );
                    if field == TitleField::Title {
                        doc.include_title_page = true;
                    }
                }
            }
            doc.include_title_page = true;
        } else if let Some(role) = info.role.as_deref().and_then(screenplay_role) {
            let (text, mut style) = inline_text(&text);
            style.bold |= role.1.bold;
            style.italic |= role.1.italic;
            style.underline |= role.1.underline;
            style.strikethrough |= role.1.strikethrough;
            push(&mut doc, role.0, text, style)?;
            body_started = true;
        } else if let Some(role) = info.role.as_deref().and_then(novel_role) {
            let (text, style) = inline_text(&text);
            push_novel(&mut doc, role, text, style)?;
            body_started = true;
        } else if let Some(item) = text.strip_prefix("* ").or_else(|| text.strip_prefix("- ")) {
            let (text, style) = inline_text(item);
            push(&mut doc, Element::Action, format!("- {text}"), style)?;
            body_started = true;
        } else {
            let (text, style) = inline_text(&text);
            let kind = if is_scene_heading(&text) {
                Element::SceneHeading
            } else if !doc.paragraphs.is_empty()
                && is_uppercase_cue(&text)
                && lines
                    .get(index)
                    .is_some_and(|next| next.trim_start().starts_with('>'))
            {
                Element::Character
            } else {
                Element::Action
            };
            push(&mut doc, kind, text, style)?;
            body_started = true;
        }
        info = BlockInfo::default();
        if !info.open_block {
            in_title_page = false;
        }
    }
    doc.validate()?;
    Ok(doc)
}

fn document_title(line: &str) -> Option<&str> {
    let title = line.strip_prefix("= ")?;
    (!title.starts_with('=')).then_some(title)
}

fn section_heading(line: &str) -> Option<(usize, &str)> {
    let level = line.bytes().take_while(|byte| *byte == b'=').count();
    if !(2..=6).contains(&level)
        || !line
            .as_bytes()
            .get(level)
            .is_some_and(u8::is_ascii_whitespace)
    {
        return None;
    }
    Some((level, line[level..].trim()))
}

fn block_attribute(line: &str) -> Option<(Option<String>, Option<TitleAlignment>)> {
    let inside = line.strip_prefix("[.")?.strip_suffix(']')?;
    let tokens: Vec<&str> = inside
        .split(['.', ','])
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .collect();
    let mut role = None;
    let mut alignment = None;
    for (index, token) in tokens.iter().enumerate() {
        if matches!(
            *token,
            "screenplay-element" | "novel-paragraph" | "title-page-field" | "novel-title-field"
        ) {
            if let Some(value) = tokens.get(index + 1) {
                role = Some(format!("{token}.{value}"));
            }
        } else if matches!(*token, "title-page" | "novel-title-page") {
            role = Some((*token).to_owned());
        } else if let Some(value) = token.strip_prefix("screenplay-element-") {
            role = Some(format!("screenplay-element.{value}"));
        } else if let Some(value) = token.strip_prefix("novel-paragraph-") {
            role = Some(format!("novel-paragraph.{value}"));
        } else if let Some(value) = token.strip_prefix("title-page-field-") {
            role = Some(format!("title-page-field.{value}"));
        } else if let Some(value) = token.strip_prefix("novel-title-field-") {
            role = Some(format!("novel-title-field.{value}"));
        } else if matches!(
            *token,
            "chapter-title" | "part-heading" | "chapter-subtitle"
        ) {
            role = Some((*token).to_owned());
        }
        alignment = match *token {
            "text-left" => Some(TitleAlignment::Left),
            "text-center" => Some(TitleAlignment::Center),
            "text-right" => Some(TitleAlignment::Right),
            "text-justify" => Some(TitleAlignment::Justify),
            _ => alignment,
        };
    }
    Some((role, alignment))
}

fn attribute(line: &str) -> Option<(&str, &str)> {
    let body = line.strip_prefix(':')?;
    let (name, value) = body.split_once(':')?;
    Some((name.trim(), value.trim()))
}

fn join_lines(lines: &[&str]) -> String {
    let mut output = String::new();
    let mut previous_hard_break = false;
    for line in lines {
        let hard_break = line.ends_with(" +");
        let content = if hard_break {
            &line[..line.len() - 2]
        } else {
            line
        };
        if !output.is_empty() {
            output.push(if previous_hard_break { '\n' } else { ' ' });
        }
        output.push_str(content);
        previous_hard_break = hard_break;
    }
    output
}

fn screenplay_role(role: &str) -> Option<(Element, TextStyle)> {
    let name = role.strip_prefix("screenplay-element.")?;
    let kind = match name {
        "scene-heading" => Element::SceneHeading,
        "action" => Element::Action,
        "general" => Element::General,
        "character" => Element::Character,
        "parenthetical" => Element::Parenthetical,
        "dialogue" => Element::Dialogue,
        "transition" => Element::Transition,
        "shot" => Element::Shot,
        "centered" => Element::Centered,
        "lyrics" => Element::Lyrics,
        "section" => Element::Section,
        "synopsis" => Element::Synopsis,
        _ => return None,
    };
    Some((kind, TextStyle::default()))
}

fn novel_role(role: &str) -> Option<&'static str> {
    let name = role.strip_prefix("novel-paragraph.")?;
    Some(match name {
        "chapter-title" => "Chapter Title",
        "part-heading" => "Part Heading",
        "chapter-subtitle" => "Chapter Subtitle",
        "poetry" => "Poetry / Verse",
        "block-quote" => "Block Quote",
        "attribution" => "Attribution",
        "scene-break" => "Scene Break",
        "first-paragraph" => "First Paragraph",
        "body-text" => "Body Text",
        "flush-paragraph" => "Flush Paragraph",
        _ => return None,
    })
}

fn is_title_metadata_role(role: Option<&str>) -> bool {
    role.is_some_and(|role| {
        role.starts_with("title-page-field.") || role.starts_with("novel-title-field.")
    })
}

fn title_field(role: &str) -> Option<TitleField> {
    let suffix = role
        .strip_prefix("title-page-field.")
        .or_else(|| role.strip_prefix("novel-title-field."))?;
    Some(match suffix.split('.').next()? {
        "title" => TitleField::Title,
        "credit" => TitleField::Credit,
        "author" => TitleField::Author,
        "source" => TitleField::Source,
        "draft-date" => TitleField::DraftDate,
        "contact" => TitleField::Contact,
        _ => return None,
    })
}

fn set_title_field(doc: &mut Document, role: &str, value: &str) {
    if let Some(field) = title_field(role) {
        *doc.title_page.text_mut(field) = value.to_owned();
        doc.include_title_page = true;
    }
}

fn set_title_style(doc: &mut Document, field: TitleField, style: TextStyle) {
    let mut format = doc.title_page.format(field);
    format.style = style;
    doc.title_page.set_format(field, format);
}

fn set_title_alignment(doc: &mut Document, role: &str, alignment: TitleAlignment) {
    if let Some(field) = title_field(role) {
        let mut format = doc.title_page.format(field);
        format.alignment = alignment;
        doc.title_page.set_format(field, format);
    }
}

fn push(doc: &mut Document, kind: Element, text: String, style: TextStyle) -> Result<()> {
    if text.is_empty() && kind != Element::PageBreak {
        return Ok(());
    }
    ensure_capacity(doc)?;
    let (text, scene_number) = split_scene_number(kind, text.trim());
    let mut paragraph = Paragraph::new(doc.allocate_id()?, kind, text);
    paragraph.scene_number = scene_number;
    paragraph.style = style;
    doc.paragraphs.push(paragraph);
    Ok(())
}

fn split_scene_number(kind: Element, text: &str) -> (&str, Option<String>) {
    if kind != Element::SceneHeading {
        return (text, None);
    }
    let Some((number, heading)) = text.split_once(char::is_whitespace) else {
        return (text, None);
    };
    let number = number.trim_matches(['[', ']', '(', ')', '.']);
    if !number.is_empty()
        && number
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
        && is_scene_heading(heading)
    {
        (heading.trim_start(), Some(number.to_owned()))
    } else {
        (text, None)
    }
}

fn push_novel(doc: &mut Document, name: &str, text: String, style: TextStyle) -> Result<()> {
    if doc.kind != DocumentKind::Novel {
        doc.kind = DocumentKind::Novel;
        doc.element_definitions = scrupulous_studio_doc::novel_elements();
    }
    if text.is_empty() {
        return Ok(());
    }
    ensure_capacity(doc)?;
    let definition = doc
        .element_definitions
        .iter()
        .find(|definition| definition.name == name);
    let kind = definition.map_or(Element::Action, |definition| definition.kind());
    let mut paragraph = Paragraph::new(doc.allocate_id()?, kind, text.trim());
    paragraph.definition = Some(name.to_owned());
    paragraph.style = style;
    doc.paragraphs.push(paragraph);
    Ok(())
}

fn ensure_capacity(doc: &Document) -> Result<()> {
    if doc.paragraphs.len() >= MAX_PARAGRAPHS {
        return Err(Error::Invalid(
            "AsciiDoc contains more than 50,000 paragraphs".into(),
        ));
    }
    Ok(())
}

fn is_scene_heading(text: &str) -> bool {
    let upper = text.trim().to_ascii_uppercase();
    [
        "INT.",
        "EXT.",
        "EST.",
        "INT./EXT.",
        "INT/EXT.",
        "EXT./INT.",
        "I/E.",
    ]
    .iter()
    .any(|prefix| upper.starts_with(prefix))
}

fn is_uppercase_cue(text: &str) -> bool {
    text.chars().any(char::is_alphabetic)
        && text
            .chars()
            .all(|character| !character.is_alphabetic() || !character.is_lowercase())
}

fn inline_text(source: &str) -> (String, TextStyle) {
    let mut value = source.trim().to_owned();
    let mut style = TextStyle::default();
    loop {
        if let Some(inner) = value
            .strip_prefix("**")
            .and_then(|value| value.strip_suffix("**"))
        {
            style.bold = true;
            value = inner.to_owned();
        } else if let Some(inner) = value
            .strip_prefix("__")
            .and_then(|value| value.strip_suffix("__"))
        {
            style.italic = true;
            value = inner.to_owned();
        } else if value.len() > 2
            && let Some(inner) = value
                .strip_prefix('*')
                .and_then(|value| value.strip_suffix('*'))
            && !inner.starts_with('*')
        {
            style.bold = true;
            value = inner.to_owned();
        } else if value.len() > 2
            && let Some(inner) = value
                .strip_prefix('_')
                .and_then(|value| value.strip_suffix('_'))
            && !inner.starts_with('_')
        {
            style.italic = true;
            value = inner.to_owned();
        } else if value.starts_with("[.") {
            if let Some((roles, inner)) = value.split_once("#")
                && let Some(roles) = roles.strip_prefix("[.")
                && let Some(roles) = roles.strip_suffix(']')
                && let Some(inner) = inner.strip_suffix('#')
            {
                style.underline |= roles.split('.').any(|role| role == "underline");
                style.strikethrough |= roles.split('.').any(|role| role == "line-through");
                value = inner.to_owned();
            } else {
                break;
            }
        } else {
            break;
        }
    }
    (unescape(&value), style)
}

fn unescape(source: &str) -> String {
    let mut output = String::with_capacity(source.len());
    let mut chars = source.chars().peekable();
    while let Some(character) = chars.next() {
        if character == '\\' {
            if let Some(next) = chars.next() {
                output.push(next);
            }
        } else {
            output.push(character);
        }
    }
    output
}
