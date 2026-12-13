//! Bounded reStructuredText import and export for Scrupulous documents.
//!
//! Sphinx directives are read as text only. Includes, code execution, extensions,
//! and external document references are never evaluated.
use crate::{Error, Result};
use scrupulous_studio_doc::{
    Document, DocumentKind, Element, MAX_FILE_BYTES, MAX_PARAGRAPHS, Paragraph, TextStyle,
};
use std::collections::HashMap;

#[derive(Clone, Debug)]
enum Block {
    Heading(usize, String),
    Field(String, String),
    Paragraph(String),
    Quote(String),
    List(Vec<String>),
    Table(Vec<String>),
    Code(String),
    Rule,
}

pub fn read(source: &str) -> Result<Document> {
    if source.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid(
            "reStructuredText input exceeds 16 MiB".into(),
        ));
    }
    let normalized = source
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let lines: Vec<&str> = normalized.lines().collect();
    // Extract fields and parse the block structure before choosing screenplay vs novel, since
    // document-kind fields and scene-heading syntax are both useful disambiguating signals.
    let (mut metadata, body_lines) = extract_preamble(&lines);
    let (blocks, _adornments) = parse_blocks(&body_lines);
    for block in &blocks {
        if let Block::Field(name, value) = block {
            metadata.insert(normalize_field(name), value.to_owned());
        }
    }

    let explicit_kind = metadata
        .get("scriptcraft_kind")
        .or_else(|| metadata.get("document_kind"))
        .or_else(|| metadata.get("kind"))
        .map(|value| value.to_ascii_lowercase());
    let has_scene_heading = blocks
        .iter()
        .any(|block| matches!(block, Block::Heading(_, text) if is_scene_heading(text)));
    let kind = match explicit_kind.as_deref() {
        Some("screenplay") | Some("script") => DocumentKind::Screenplay,
        Some("novel") | Some("book") | Some("document") => DocumentKind::Novel,
        _ if has_scene_heading => DocumentKind::Screenplay,
        _ => DocumentKind::Novel,
    };
    let mut doc = if kind.is_novel() {
        Document::new_novel()
    } else {
        Document::default()
    };
    doc.paragraphs.clear();
    doc.notes.clear();
    doc.tags.clear();
    doc.next_id = 1;
    doc.include_title_page = false;
    if let Some(title) = metadata.get("title") {
        doc.title_page.title = rst_plain(title);
        doc.include_title_page = true;
    }
    for (key, destination) in [
        ("author", "author"),
        ("date", "draft_date"),
        ("draft_date", "draft_date"),
        ("credit", "credit"),
        ("source", "source"),
        ("contact", "contact"),
    ] {
        if let Some(value) = metadata.get(key) {
            set_title_field(&mut doc, destination, &rst_plain(value));
            doc.include_title_page = true;
        }
    }

    let explicit_scriptcraft_kind = explicit_kind.is_some();
    let has_title_metadata = metadata.contains_key("title");
    let mut body_started = false;
    let mut first_heading = true;
    let mut title_offset = 0usize;
    for (index, block) in blocks.iter().enumerate() {
        match block {
            Block::Heading(level, text)
                if first_heading
                    && *level == 1
                    && (!explicit_scriptcraft_kind || has_title_metadata)
                    && metadata.get("title").is_none_or(|title| {
                        rst_plain(text).eq_ignore_ascii_case(rst_plain(title).trim())
                    }) =>
            {
                if !has_title_metadata {
                    doc.title_page.title = rst_plain(text);
                    doc.include_title_page = true;
                }
                title_offset = 1;
                first_heading = false;
                continue;
            }
            Block::Field(name, value) if !body_started => {
                let field = normalize_field(name);
                if set_metadata_field(&mut doc, &field, value) {
                    doc.include_title_page = true;
                }
                first_heading = false;
                continue;
            }
            _ => {}
        }
        first_heading = false;
        body_started = true;
        match block {
            Block::Heading(level, raw_text) => {
                let text = rst_plain(raw_text);
                if doc.kind.is_novel() {
                    let body_level = level.saturating_sub(title_offset).max(1);
                    let name = novel_heading_name(body_level);
                    let definition = doc
                        .element_definitions
                        .iter()
                        .find(|definition| definition.name == name);
                    let kind = definition.map_or(Element::Section, |definition| definition.kind());
                    add(
                        &mut doc,
                        kind,
                        text,
                        rst_inline_text(raw_text).1,
                        Some(name.into()),
                    )?;
                } else {
                    let kind = if is_scene_heading(&text) {
                        Element::SceneHeading
                    } else {
                        Element::Section
                    };
                    let definition = if kind == Element::Section {
                        Some(format!(
                            "Outline {}",
                            level.saturating_sub(title_offset).clamp(1, 4)
                        ))
                    } else {
                        Some("Scene Heading".into())
                    };
                    add(
                        &mut doc,
                        kind,
                        text,
                        rst_inline_text(raw_text).1,
                        definition,
                    )?;
                }
            }
            Block::Field(_, _) => {}
            Block::Paragraph(text) => {
                let (text, style) = rst_inline_text(text);
                let next_is_quote = matches!(blocks.get(index + 1), Some(Block::Quote(_)));
                let kind = if style.bold
                    && is_uppercase_cue(&text)
                    && next_is_quote
                    && !crate::text::is_act_or_end_marker(&text)
                {
                    Element::Character
                } else if style.italic && text.trim().starts_with('(') {
                    Element::Parenthetical
                } else if style.bold && is_transition(&text) {
                    Element::Transition
                } else {
                    Element::Action
                };
                let style = if matches!(
                    kind,
                    Element::Character | Element::Parenthetical | Element::Transition
                ) {
                    TextStyle::default()
                } else {
                    style
                };
                add_body(&mut doc, kind, text, style)?;
            }
            Block::Quote(text) => {
                let (text, style) = rst_inline_text(text);
                let kind = if doc.paragraphs.last().is_some_and(|paragraph| {
                    matches!(
                        paragraph.kind,
                        Element::Character | Element::Parenthetical | Element::Dialogue
                    )
                }) {
                    Element::Dialogue
                } else {
                    Element::Action
                };
                add_body(&mut doc, kind, text, style)?;
            }
            Block::List(items) => {
                for item in items {
                    let (text, style) = rst_inline_text(&item);
                    add_body(&mut doc, Element::Action, format!("- {text}"), style)?;
                }
            }
            Block::Table(rows) => {
                for row in rows {
                    let (text, style) = rst_inline_text(&row);
                    add_body(&mut doc, Element::Action, text, style)?;
                }
            }
            Block::Code(text) => add_body(
                &mut doc,
                Element::Action,
                text.clone(),
                TextStyle::default(),
            )?,
            Block::Rule => {
                add(
                    &mut doc,
                    Element::PageBreak,
                    String::new(),
                    TextStyle::default(),
                    None,
                )?;
            }
        }
    }
    doc.validate()?;
    Ok(doc)
}

fn extract_preamble<'a>(lines: &[&'a str]) -> (HashMap<String, String>, Vec<&'a str>) {
    let mut metadata = HashMap::new();
    let mut index = 0;
    while index < lines.len() {
        let line = lines[index].trim();
        if line.is_empty() {
            index += 1;
            continue;
        }
        if let Some((name, value)) = scriptcraft_comment(line) {
            let key = if name == "kind" {
                "scriptcraft_kind".to_owned()
            } else {
                normalize_field(name)
            };
            metadata.insert(key, value.to_owned());
            index += 1;
            continue;
        }
        if let Some((name, value)) = field(line) {
            metadata.insert(normalize_field(name), value.to_owned());
            index += 1;
            continue;
        }
        if let Some((directive, argument)) = directive(line) {
            match directive.to_ascii_lowercase().as_str() {
                "title" => {
                    metadata.insert("title".into(), argument.to_owned());
                    index += 1;
                    continue;
                }
                "scriptcraft-kind" => {
                    metadata.insert("scriptcraft_kind".into(), argument.to_owned());
                    index += 1;
                    continue;
                }
                "meta" => {
                    index += 1;
                    while index < lines.len()
                        && (lines[index].starts_with(' ') || lines[index].starts_with('\t'))
                    {
                        if let Some((name, value)) = field(lines[index].trim()) {
                            metadata.insert(normalize_field(name), value.to_owned());
                        }
                        index += 1;
                    }
                    continue;
                }
                _ => {}
            }
        }
        break;
    }
    (metadata, lines[index..].to_vec())
}

fn parse_blocks(lines: &[&str]) -> (Vec<Block>, Vec<char>) {
    let mut blocks = Vec::new();
    let mut adornments = Vec::new();
    let mut adornment_levels = HashMap::<char, usize>::new();
    let mut index = 0;
    while index < lines.len() {
        let raw = lines[index];
        let line = raw.trim();
        if line.is_empty() {
            index += 1;
            continue;
        }
        if is_adornment_line(line)
            && let Some(title) = lines.get(index + 1).map(|line| line.trim())
            && !title.is_empty()
            && lines
                .get(index + 2)
                .is_some_and(|bottom| bottom.trim() == line)
        {
            let character = line.chars().next().unwrap_or('=');
            let level = adornment_level(character, &mut adornments, &mut adornment_levels);
            blocks.push(Block::Heading(level, title.to_owned()));
            index += 3;
            continue;
        }
        if let Some(underline) = lines.get(index + 1).map(|line| line.trim())
            && adornment_for_title(line, underline)
        {
            let character = underline.chars().next().unwrap_or('=');
            let level = adornment_level(character, &mut adornments, &mut adornment_levels);
            blocks.push(Block::Heading(level, line.to_owned()));
            index += 2;
            continue;
        }
        if let Some((name, argument)) = directive(line) {
            let name = name.to_ascii_lowercase();
            index += 1;
            if matches!(
                name.as_str(),
                "code" | "code-block" | "sourcecode" | "parsed-literal"
            ) {
                blocks.push(Block::Code(collect_indented_block(lines, &mut index)));
            } else if matches!(
                name.as_str(),
                "note" | "warning" | "tip" | "important" | "caution" | "danger" | "admonition"
            ) {
                let body = collect_indented_block(lines, &mut index);
                let label = if argument.is_empty() {
                    title_case(&name)
                } else {
                    argument.to_owned()
                };
                blocks.push(Block::Quote(if body.is_empty() {
                    label
                } else {
                    format!("{label}: {body}")
                }));
            } else {
                skip_indented_block(lines, &mut index);
            }
            continue;
        }
        if line.starts_with(".. ") {
            index += 1;
            skip_indented_block(lines, &mut index);
            continue;
        }
        if let Some(rows) = grid_table(lines, &mut index) {
            blocks.push(Block::Table(rows));
            continue;
        }
        if let Some((name, value)) = field(line) {
            blocks.push(Block::Field(name.to_owned(), value.to_owned()));
            index += 1;
            continue;
        }
        if is_rule(line) {
            blocks.push(Block::Rule);
            index += 1;
            continue;
        }
        if let Some(item) = list_item(line) {
            let mut items = vec![item.to_owned()];
            index += 1;
            while index < lines.len() {
                if let Some(item) = list_item(lines[index].trim()) {
                    items.push(item.to_owned());
                    index += 1;
                } else if lines[index].trim().is_empty()
                    && lines
                        .get(index + 1)
                        .is_some_and(|next| list_item(next.trim()).is_some())
                {
                    index += 1;
                } else {
                    break;
                }
            }
            blocks.push(Block::List(items));
            continue;
        }
        let indent = raw.len() - raw.trim_start().len();
        if indent >= 2 && index > 0 && lines[index - 1].trim().is_empty() {
            let mut quote = Vec::new();
            while index < lines.len()
                && (lines[index].starts_with("  ") || lines[index].starts_with('\t'))
            {
                quote.push(lines[index].trim());
                index += 1;
            }
            blocks.push(Block::Quote(quote.join(" ")));
            continue;
        }
        if line.starts_with('|') && line.ends_with('|') {
            let mut rows = Vec::new();
            while index < lines.len() && lines[index].trim().starts_with('|') {
                let row = lines[index].trim().trim_matches('|');
                let cells: Vec<&str> = row.split('|').map(str::trim).collect();
                if !cells
                    .iter()
                    .all(|cell| cell.chars().all(|ch| matches!(ch, '-' | '=' | '+' | ' ')))
                {
                    rows.push(cells.join(" | "));
                }
                index += 1;
            }
            if !rows.is_empty() {
                blocks.push(Block::Table(rows));
            }
            continue;
        }

        let mut paragraph = vec![line.to_owned()];
        index += 1;
        while index < lines.len() {
            let next = lines[index].trim();
            let is_next_heading = is_adornment_line(next)
                && paragraph
                    .last()
                    .is_some_and(|text| next.chars().count() >= text.chars().count());
            if next.is_empty()
                || is_next_heading
                || directive(next).is_some()
                || next.starts_with(".. ")
                || field(next).is_some()
                || list_item(next).is_some()
                || is_rule(next)
            {
                break;
            }
            paragraph.push(next.to_owned());
            index += 1;
        }
        blocks.push(Block::Paragraph(paragraph.join(" ")));
    }
    (blocks, adornments)
}

fn adornment_level(
    character: char,
    order: &mut Vec<char>,
    levels: &mut HashMap<char, usize>,
) -> usize {
    if let Some(level) = levels.get(&character) {
        *level
    } else {
        let level = order.len() + 1;
        order.push(character);
        levels.insert(character, level);
        level
    }
}

fn is_adornment_line(line: &str) -> bool {
    let Some(first) = line.chars().next() else {
        return false;
    };
    line.chars().count() >= 4
        && matches!(
            first,
            '=' | '-' | '~' | '^' | '"' | '`' | ':' | '#' | '*' | '+' | '_'
        )
        && line.chars().all(|character| character == first)
}

fn adornment_for_title(title: &str, underline: &str) -> bool {
    let title = title.trim();
    let underline = underline.trim();
    is_adornment_line(underline)
        && !title.is_empty()
        && underline.chars().count() >= title.chars().count()
}

fn directive(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix(".. ")?;
    let (name, argument) = rest.split_once("::")?;
    (!name.trim().is_empty()).then_some((name.trim(), argument.trim()))
}

fn scriptcraft_comment(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix(".. scriptcraft-")?;
    let (name, value) = rest.split_once(':')?;
    (!name.trim().is_empty()).then_some((name.trim(), value.trim()))
}

fn field(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix(':')?;
    let (name, value) = rest.split_once(':')?;
    (!name.trim().is_empty()).then_some((name.trim(), value.trim()))
}

fn normalize_field(name: &str) -> String {
    name.trim()
        .to_ascii_lowercase()
        .replace(' ', "_")
        .replace('-', "_")
}

fn set_metadata_field(doc: &mut Document, field: &str, value: &str) -> bool {
    match field {
        "title" => doc.title_page.title = rst_plain(value),
        "author" => doc.title_page.author = rst_plain(value),
        "date" | "draft_date" => doc.title_page.draft_date = rst_plain(value),
        "credit" => doc.title_page.credit = rst_plain(value),
        "source" => doc.title_page.source = rst_plain(value),
        "contact" => doc.title_page.contact = rst_plain(value),
        "scriptcraft_kind" | "document_kind" | "kind" => return false,
        _ => return false,
    }
    true
}

fn set_title_field(doc: &mut Document, field: &str, value: &str) {
    match field {
        "credit" => doc.title_page.credit = value.to_owned(),
        "author" => doc.title_page.author = value.to_owned(),
        "source" => doc.title_page.source = value.to_owned(),
        "draft_date" => doc.title_page.draft_date = value.to_owned(),
        "contact" => doc.title_page.contact = value.to_owned(),
        _ => {}
    }
}

fn collect_indented_block(lines: &[&str], index: &mut usize) -> String {
    let mut content: Vec<&str> = Vec::new();
    while *index < lines.len() && lines[*index].trim().is_empty() {
        *index += 1;
    }
    while *index < lines.len() {
        let line = lines[*index];
        if line.starts_with(' ') || line.starts_with('\t') {
            let trimmed = line.trim_start();
            if !trimmed.starts_with(':') || !content.is_empty() {
                content.push(line);
            }
            *index += 1;
        } else if line.trim().is_empty() {
            content.push(line);
            *index += 1;
        } else {
            break;
        }
    }
    let indent = content
        .iter()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start().len())
        .min()
        .unwrap_or(0);
    content
        .iter()
        .map(|line| {
            if line.trim().is_empty() {
                ""
            } else {
                &line[indent.min(line.len())..]
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

fn skip_indented_block(lines: &[&str], index: &mut usize) {
    while *index < lines.len() {
        if lines[*index].trim().is_empty()
            || lines[*index].starts_with(' ')
            || lines[*index].starts_with('\t')
        {
            *index += 1;
        } else {
            break;
        }
    }
}

fn grid_table(lines: &[&str], index: &mut usize) -> Option<Vec<String>> {
    if !grid_border(lines.get(*index)?.trim()) {
        return None;
    }
    let mut rows = Vec::new();
    while *index < lines.len() {
        let line = lines[*index].trim();
        if !line.starts_with('|') && !grid_border(line) {
            break;
        }
        if line.starts_with('|') {
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            rows.push(cells.join(" | "));
        }
        *index += 1;
    }
    (!rows.is_empty()).then_some(rows)
}

fn grid_border(line: &str) -> bool {
    line.starts_with('+')
        && line.ends_with('+')
        && line
            .chars()
            .all(|character| matches!(character, '+' | '-' | '=' | ' '))
}

fn list_item(line: &str) -> Option<&str> {
    let trimmed = line.trim_start();
    if let Some(item) = ["- ", "+ ", "* ", "• "]
        .iter()
        .find_map(|marker| trimmed.strip_prefix(marker))
    {
        return Some(item);
    }
    let marker_end = trimmed
        .char_indices()
        .find_map(|(index, character)| matches!(character, '.' | ')' | '#').then_some(index))?;
    let marker = &trimmed[..marker_end];
    let suffix = trimmed[marker_end..]
        .strip_prefix('.')
        .or_else(|| trimmed[marker_end..].strip_prefix(')'))
        .or_else(|| trimmed[marker_end..].strip_prefix('#'))?;
    if !suffix.starts_with(' ')
        || marker.is_empty()
        || !marker
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '#')
    {
        return None;
    }
    Some(suffix.trim_start())
}

fn is_rule(line: &str) -> bool {
    line.len() >= 4
        && line
            .chars()
            .next()
            .is_some_and(|first| matches!(first, '-' | '=' | '*' | '_'))
        && line
            .chars()
            .all(|character| character == line.chars().next().unwrap_or_default())
}

fn add(
    doc: &mut Document,
    kind: Element,
    text: String,
    style: TextStyle,
    definition: Option<String>,
) -> Result<u64> {
    if doc.paragraphs.len() >= MAX_PARAGRAPHS {
        return Err(Error::Invalid(
            "reStructuredText contains more than 50,000 paragraphs".into(),
        ));
    }
    let id = doc.allocate_id()?;
    let mut paragraph = Paragraph::new(id, kind, text);
    paragraph.style = style;
    paragraph.definition = definition;
    doc.paragraphs.push(paragraph);
    Ok(id)
}

fn add_body(doc: &mut Document, kind: Element, text: String, style: TextStyle) -> Result<()> {
    let definition = if doc.kind.is_novel() {
        Some("Body Text".into())
    } else {
        None
    };
    add(doc, kind, text, style, definition)?;
    Ok(())
}

fn novel_heading_name(level: usize) -> &'static str {
    match level {
        1 => "Part Heading",
        2 => "Chapter Title",
        3 => "Chapter Subtitle",
        _ => match (level - 4).min(3) {
            0 => "Outline 1",
            1 => "Outline 2",
            2 => "Outline 3",
            _ => "Outline 4",
        },
    }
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

fn is_transition(text: &str) -> bool {
    let upper = text.trim().to_ascii_uppercase();
    upper.ends_with(" TO:")
        || matches!(
            upper.as_str(),
            "FADE OUT." | "FADE TO BLACK." | "FADE TO TITLE." | "SMASH CUT TO BLACK."
        )
}

fn rst_inline_text(source: &str) -> (String, TextStyle) {
    let mut text = source.trim().to_owned();
    let mut style = TextStyle::default();
    loop {
        if text.starts_with(":underline:`") && text.ends_with('`') {
            text = text[":underline:`".len()..text.len() - 1].to_owned();
            style.underline = true;
        } else if text.starts_with(":strike:`") && text.ends_with('`') {
            text = text[9..text.len() - 1].to_owned();
            style.strikethrough = true;
        } else if text.len() >= 4 && text.starts_with("**") && text.ends_with("**") {
            text = text[2..text.len() - 2].to_owned();
            style.bold = true;
        } else if text.len() >= 3 && text.starts_with('*') && text.ends_with('*') {
            text = text[1..text.len() - 1].to_owned();
            style.italic = true;
        } else if text.len() >= 4 && text.starts_with("``") && text.ends_with("``") {
            text = text[2..text.len() - 2].to_owned();
        } else {
            break;
        }
    }
    (rst_plain(&text), style)
}

fn rst_plain(source: &str) -> String {
    let mut text = source.to_owned();
    // reStructuredText inline links and roles retain their visible label.
    while let Some(start) = text.find("` ") {
        let Some(end) = text[start + 2..].find("`_") else {
            break;
        };
        let end = start + 2 + end;
        let label = text[start + 1..end].trim();
        let visible = label
            .split_once(" <")
            .map_or(label, |(label, _)| label)
            .to_owned();
        text.replace_range(start..end + 2, &visible);
    }
    for role in [
        "ref",
        "doc",
        "term",
        "class",
        "meth",
        "func",
        "mod",
        "attr",
        "underline",
        "strike",
    ] {
        let marker = format!(":{role}:`");
        while let Some(start) = text.find(&marker) {
            let value_start = start + marker.len();
            let Some(end_relative) = text[value_start..].find('`') else {
                break;
            };
            let end = value_start + end_relative;
            let value = &text[value_start..end];
            let visible = value
                .split_once(" <")
                .map_or(value, |(label, _)| label)
                .to_owned();
            text.replace_range(start..end + 1, &visible);
        }
    }
    text = strip_delimited(text, "**");
    text = strip_delimited(text, "* ");
    text = strip_delimited(text, "*");
    text = strip_delimited(text, "``");
    unescape_rst(&text)
}

fn strip_delimited(mut text: String, marker: &str) -> String {
    if marker == "* " {
        return text;
    }
    let mut search = 0;
    while let Some(start_relative) = text[search..].find(marker) {
        let start = search + start_relative;
        let content_start = start + marker.len();
        let Some(end_relative) = text[content_start..].find(marker) else {
            break;
        };
        let end = content_start + end_relative;
        if end == content_start {
            search = end + marker.len();
            continue;
        }
        text.replace_range(end..end + marker.len(), "");
        text.replace_range(start..content_start, "");
        search = start;
    }
    text
}

fn unescape_rst(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        if character == '\\' && chars.peek().is_some_and(|next| next.is_ascii_punctuation()) {
            if let Some(escaped) = chars.next() {
                out.push(escaped);
            }
        } else {
            out.push(character);
        }
    }
    out
}

pub fn write(doc: &Document) -> String {
    let projected = crate::project_export_emphasis(doc);
    let doc = projected.as_ref();
    let mut out = String::new();
    if doc.include_title_page {
        for (name, value) in [
            ("title", doc.title_page.title.as_str()),
            ("author", doc.title_page.author.as_str()),
            ("date", doc.title_page.draft_date.as_str()),
            ("credit", doc.title_page.credit.as_str()),
            ("source", doc.title_page.source.as_str()),
            ("contact", doc.title_page.contact.as_str()),
        ] {
            if !value.trim().is_empty() {
                out.push_str(".. scriptcraft-");
                out.push_str(name);
                out.push_str(": ");
                out.push_str(&field_value(value));
                out.push('\n');
            }
        }
    }
    // Custom fields record the model kind and title-page data; conventional RST headings and
    // inline roles remain readable to other tools and map back to the same paragraph roles.
    out.push_str(if doc.kind.is_academic_writing() {
        ".. scriptcraft-kind: academic\n\n"
    } else if doc.kind.is_novel() {
        ".. scriptcraft-kind: novel\n\n"
    } else {
        ".. scriptcraft-kind: screenplay\n\n"
    });
    if doc.include_title_page && !doc.title_page.title.trim().is_empty() {
        write_heading(&doc.title_page.title, 1, &mut out);
    }
    if doc.include_title_page {
        for (name, value) in [
            ("Author", doc.title_page.author.as_str()),
            ("Date", doc.title_page.draft_date.as_str()),
        ] {
            if !value.trim().is_empty() {
                out.push(':');
                out.push_str(name);
                out.push_str(": ");
                out.push_str(&field_value(value));
                out.push('\n');
            }
        }
        if out.ends_with('\n') && !out.ends_with("\n\n") {
            out.push('\n');
        }
    }
    let needs_underline_role = doc
        .paragraphs
        .iter()
        .any(|paragraph| doc.paragraph_style(paragraph).underline);
    let needs_strike_role = doc
        .paragraphs
        .iter()
        .any(|paragraph| doc.paragraph_style(paragraph).strikethrough);
    if needs_underline_role {
        out.push_str(".. role:: underline\n\n");
    }
    if needs_strike_role {
        out.push_str(".. role:: strike\n\n");
    }
    if doc.kind.is_long_form() {
        write_novel(doc, &mut out);
    } else {
        write_screenplay(doc, &mut out);
    }
    out
}

fn write_novel(doc: &Document, out: &mut String) {
    let title_offset =
        usize::from(doc.include_title_page && !doc.title_page.title.trim().is_empty());
    for paragraph in &doc.paragraphs {
        if paragraph.kind == Element::PageBreak {
            out.push_str("----\n\n");
            continue;
        }
        let name = doc.element_name(paragraph);
        let base = match name {
            "Part Heading" => Some(1),
            "Chapter Title" => Some(2),
            "Chapter Subtitle" => Some(3),
            "Outline 1" => Some(4),
            "Outline 2" => Some(5),
            "Outline 3" => Some(6),
            "Outline 4" => Some(7),
            _ if paragraph.kind == Element::Section => Some(4),
            _ => None,
        };
        if let Some(level) = base {
            write_heading(&doc.paragraph_text(paragraph), level + title_offset, out);
        } else if paragraph.kind.is_printed() {
            out.push_str(&styled_text(
                &doc.paragraph_text(paragraph),
                doc.paragraph_style(paragraph),
            ));
            out.push_str("\n\n");
        }
    }
}

fn write_screenplay(doc: &Document, out: &mut String) {
    let title_offset =
        usize::from(doc.include_title_page && !doc.title_page.title.trim().is_empty());
    for paragraph in &doc.paragraphs {
        match paragraph.kind {
            Element::PageBreak => out.push_str("----\n\n"),
            Element::SceneHeading => {
                write_heading(&doc.paragraph_text(paragraph), 2 + title_offset, out)
            }
            Element::Section => {
                write_heading(&doc.paragraph_text(paragraph), 1 + title_offset, out)
            }
            Element::Character | Element::Transition | Element::Shot => {
                out.push_str(&styled_text(
                    &doc.paragraph_text(paragraph),
                    TextStyle {
                        bold: true,
                        ..doc.paragraph_style(paragraph)
                    },
                ));
                out.push_str("\n\n");
            }
            Element::Parenthetical => {
                out.push_str(&styled_text(
                    &doc.paragraph_text(paragraph),
                    TextStyle {
                        italic: true,
                        ..doc.paragraph_style(paragraph)
                    },
                ));
                out.push_str("\n\n");
            }
            _ => {
                out.push_str(&styled_text(
                    &doc.paragraph_text(paragraph),
                    doc.paragraph_style(paragraph),
                ));
                out.push_str("\n\n");
            }
        }
    }
}

fn write_heading(text: &str, level: usize, out: &mut String) {
    let adornment = ['=', '-', '~', '^', '"', '`', ':', '#', '*', '+'];
    let character = adornment[level.saturating_sub(1).min(adornment.len() - 1)];
    out.push_str(text);
    out.push('\n');
    out.extend(std::iter::repeat(character).take(text.chars().count().max(4)));
    out.push_str("\n\n");
}

fn styled_text(text: &str, style: TextStyle) -> String {
    let mut text = text.to_owned();
    if style.bold && style.italic {
        text = format!("***{text}***");
    } else if style.bold {
        text = format!("**{text}**");
    } else if style.italic {
        text = format!("*{text}*");
    }
    if style.underline {
        text = format!(":underline:`{text}`");
    }
    if style.strikethrough {
        text = format!(":strike:`{text}`");
    }
    text
}

fn field_value(value: &str) -> String {
    value.lines().map(str::trim).collect::<Vec<_>>().join(" ")
}

fn title_case(value: &str) -> String {
    let mut chars = value.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + chars.as_str()
    })
}
