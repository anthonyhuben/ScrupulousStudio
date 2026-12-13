//! Bounded Org-mode import and export.
//!
//! This adapter reads Org as text. It does not evaluate Babel blocks, macros,
//! includes, or other executable extensions.
use crate::{Error, Result};
use scrupulous_studio_doc::{
    Document, DocumentKind, Element, MAX_FILE_BYTES, MAX_PARAGRAPHS, Note, Paragraph, Tag,
    TextStyle,
};

const TODO_NOTE_PREFIX: &str = "Org TODO: ";
const PROPERTY_NOTE_PREFIX: &str = "Org property: ";

#[derive(Default)]
struct TodoStates {
    todo: Vec<String>,
    done: Vec<String>,
}

impl TodoStates {
    fn standard() -> Self {
        Self {
            todo: ["TODO", "NEXT", "WAITING", "HOLD", "IN-PROGRESS"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            done: ["DONE", "CANCELED", "CANCELLED"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
        }
    }

    fn contains(&self, state: &str) -> bool {
        self.todo
            .iter()
            .chain(self.done.iter())
            .any(|candidate| candidate.eq_ignore_ascii_case(state))
    }

    fn is_done(&self, state: &str) -> bool {
        self.done
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(state))
    }

    fn parse_directive(value: &str) -> Option<Self> {
        let value = value.trim();
        let (todo, done) = value.split_once('|')?;
        let todo: Vec<String> = todo.split_whitespace().map(todo_state_name).collect();
        let done: Vec<String> = done.split_whitespace().map(todo_state_name).collect();
        (!todo.is_empty() || !done.is_empty()).then_some(Self { todo, done })
    }
}

fn todo_state_name(token: &str) -> String {
    token
        .split('(')
        .next()
        .unwrap_or(token)
        .trim_end_matches(|ch| ch == '!' || ch == '@')
        .to_owned()
}

pub fn read(source: &str) -> Result<Document> {
    if source.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid("Org input exceeds 16 MiB".into()));
    }
    let normalized = source
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let lines: Vec<&str> = normalized.lines().collect();
    let explicit_kind = lines.iter().find_map(|line| {
        let (key, value) = keyword(line.trim())?;
        key.eq_ignore_ascii_case("SCRIPTCRAFT_KIND")
            .then(|| value.trim().to_ascii_lowercase())
    });
    let initial_todo_states = lines
        .iter()
        .find_map(|line| {
            let (key, value) = keyword(line.trim())?;
            matches!(key.to_ascii_uppercase().as_str(), "TODO" | "SEQ_TODO")
                .then(|| TodoStates::parse_directive(value))
                .flatten()
        })
        .unwrap_or_else(TodoStates::standard);
    let has_screenplay_heading = lines.iter().any(|line| {
        parse_heading(line, &initial_todo_states)
            .is_some_and(|(_, _, _, text)| is_scene_heading(text))
    });
    let kind = match explicit_kind.as_deref() {
        Some("novel") | Some("book") => DocumentKind::Novel,
        Some("screenplay") | Some("script") => DocumentKind::Screenplay,
        _ if has_screenplay_heading => DocumentKind::Screenplay,
        _ => DocumentKind::Novel,
    };
    // Org headings become novel parts/chapters or screenplay scenes/outline sections according
    // to the document-kind keyword; attached properties preserve fields Org cannot model.
    let mut doc = if kind == DocumentKind::Novel {
        Document::new_novel()
    } else {
        Document::default()
    };
    doc.paragraphs.clear();
    doc.notes.clear();
    doc.tags.clear();
    doc.next_id = 1;
    doc.title_page.title.clear();
    doc.title_page.credit.clear();
    doc.include_title_page = false;

    let mut todo_states = initial_todo_states;
    let mut current_heading: Option<u64> = None;
    let mut pending_element: Option<String> = None;
    let mut pending_notes: Vec<(String, bool)> = Vec::new();
    let mut pending_tags: Vec<(String, String)> = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let raw = lines[index];
        let line = raw.trim();
        if line.is_empty() {
            index += 1;
            continue;
        }

        if line.eq_ignore_ascii_case(":PROPERTIES:") {
            index += 1;
            let mut properties = Vec::new();
            while index < lines.len() && !lines[index].trim().eq_ignore_ascii_case(":END:") {
                if let Some((name, value)) = property(lines[index].trim()) {
                    properties.push((name.to_owned(), value.to_owned()));
                }
                index += 1;
            }
            if index < lines.len() {
                index += 1;
            }
            if let Some(paragraph_id) = current_heading {
                apply_properties(&mut doc, paragraph_id, &properties)?;
            }
            continue;
        }

        if let Some((key, value)) = keyword(line) {
            match key.to_ascii_uppercase().as_str() {
                "TITLE" => {
                    doc.title_page.title = plain_text(value);
                    doc.include_title_page = true;
                }
                "AUTHOR" => {
                    doc.title_page.author = plain_text(value);
                    doc.include_title_page = true;
                }
                "DATE" | "DRAFT_DATE" => {
                    doc.title_page.draft_date = plain_text(value);
                    doc.include_title_page = true;
                }
                "SCRIPTCRAFT_CREDIT" => {
                    doc.title_page.credit = plain_text(value);
                    doc.include_title_page = true;
                }
                "SCRIPTCRAFT_SOURCE" => {
                    doc.title_page.source = plain_text(value);
                    doc.include_title_page = true;
                }
                "SCRIPTCRAFT_CONTACT" => {
                    doc.title_page.contact = plain_text(value);
                    doc.include_title_page = true;
                }
                "TODO" | "SEQ_TODO" => {
                    if let Some(states) = TodoStates::parse_directive(value) {
                        todo_states = states;
                    }
                }
                "SCRIPTCRAFT_ELEMENT" => pending_element = Some(value.trim().to_owned()),
                "SCRIPTCRAFT_NOTE" => pending_notes.push(parse_note_value(value)),
                "SCRIPTCRAFT_TAG" => {
                    if let Some((category, item)) = value.split_once('|') {
                        pending_tags.push((category.trim().to_owned(), item.trim().to_owned()));
                    } else if !value.trim().is_empty() {
                        pending_tags.push(("Org".into(), value.trim().to_owned()));
                    }
                }
                "SCRIPTCRAFT_PAGE_BREAK" if value.trim().eq_ignore_ascii_case("true") => {
                    add_paragraph(&mut doc, Element::PageBreak, String::new(), None)?;
                }
                "LATEX" if value.trim() == "\\newpage" => {
                    add_paragraph(&mut doc, Element::PageBreak, String::new(), None)?;
                }
                _ => {}
            }
            index += 1;
            continue;
        }

        if let Some((level, todo, tags, text)) = parse_heading(line, &todo_states) {
            if text.eq_ignore_ascii_case("COMMENT") || text.starts_with("COMMENT ") {
                index += 1;
                continue;
            }
            let (text, style) = inline_text(text);
            let (kind, definition) = heading_element(&doc, level, &text);
            let paragraph_id = add_paragraph(&mut doc, kind, text, definition)?;
            doc.paragraphs
                .last_mut()
                .expect("paragraph was appended")
                .style = style;
            current_heading = Some(paragraph_id);
            for tag in tags {
                add_tag(&mut doc, paragraph_id, "Org", tag)?;
            }
            if let Some(state) = todo.filter(|state| todo_states.contains(state)) {
                add_note(
                    &mut doc,
                    paragraph_id,
                    format!("{TODO_NOTE_PREFIX}{state}"),
                    todo_states.is_done(&state),
                )?;
            }
            for (category, item) in pending_tags.drain(..) {
                add_tag(&mut doc, paragraph_id, &category, item)?;
            }
            for (text, resolved) in pending_notes.drain(..) {
                add_note(&mut doc, paragraph_id, text, resolved)?;
            }
            pending_element = None;
            index += 1;
            continue;
        }

        if line.starts_with("#") && !line.starts_with("#+BEGIN_") {
            if let Some(value) = line.strip_prefix("# SCRIPTCRAFT_ELEMENT:") {
                pending_element = Some(value.trim().to_owned());
            } else if let Some(value) = line.strip_prefix("# SCRIPTCRAFT_NOTE:") {
                pending_notes.push(parse_note_value(value));
            } else if let Some(value) = line.strip_prefix("# SCRIPTCRAFT_TAG:") {
                if let Some((category, item)) = value.split_once('|') {
                    pending_tags.push((category.trim().to_owned(), item.trim().to_owned()));
                }
            } else if line.eq_ignore_ascii_case("# SCRIPTCRAFT_PAGE_BREAK") {
                add_paragraph(&mut doc, Element::PageBreak, String::new(), None)?;
            }
            index += 1;
            continue;
        }

        if line.starts_with("#+BEGIN_") {
            let end_marker = format!("#+END_{}", &line[8..]);
            index += 1;
            let mut code_lines = Vec::new();
            while index < lines.len() && !lines[index].trim().eq_ignore_ascii_case(&end_marker) {
                code_lines.push(lines[index]);
                index += 1;
            }
            if index < lines.len() {
                index += 1;
            }
            if !code_lines.is_empty() {
                add_text_paragraph(
                    &mut doc,
                    code_lines.join("\n"),
                    pending_element.take(),
                    std::mem::take(&mut pending_notes),
                    std::mem::take(&mut pending_tags),
                )?;
            }
            continue;
        }

        if line == "\\\\" || line == "\\newpage" {
            add_paragraph(&mut doc, Element::PageBreak, String::new(), None)?;
            index += 1;
            continue;
        }

        let mut paragraph_lines = Vec::new();
        while index < lines.len() {
            let current = lines[index].trim();
            if current.is_empty()
                || current.starts_with('*') && parse_heading(current, &todo_states).is_some()
                || current.starts_with("#+")
                || current.starts_with('#')
                || current.eq_ignore_ascii_case(":PROPERTIES:")
                || current.starts_with("\\newpage")
            {
                break;
            }
            paragraph_lines.push(current.to_owned());
            index += 1;
        }
        if paragraph_lines.is_empty() {
            index += 1;
            continue;
        }
        let text = flatten_org_block(&paragraph_lines);
        add_text_paragraph(
            &mut doc,
            text,
            pending_element.take(),
            std::mem::take(&mut pending_notes),
            std::mem::take(&mut pending_tags),
        )?;
        current_heading = None;
    }

    doc.validate()?;
    Ok(doc)
}

fn add_text_paragraph(
    doc: &mut Document,
    raw_text: String,
    element: Option<String>,
    notes: Vec<(String, bool)>,
    tags: Vec<(String, String)>,
) -> Result<()> {
    let (text, style) = inline_text(&raw_text);
    let (kind, definition) = element
        .as_deref()
        .and_then(|name| element_by_name(doc, name))
        .map(|definition| (definition.kind(), Some(definition.name.clone())))
        .unwrap_or_else(|| {
            if doc.kind.is_novel() {
                (Element::Action, Some("Body Text".into()))
            } else {
                (Element::Action, None)
            }
        });
    let paragraph_id = add_paragraph(doc, kind, text, definition)?;
    doc.paragraphs
        .last_mut()
        .expect("paragraph was appended")
        .style = style;
    for (text, resolved) in notes {
        add_note(doc, paragraph_id, text, resolved)?;
    }
    for (category, item) in tags {
        add_tag(doc, paragraph_id, &category, item)?;
    }
    Ok(())
}

fn add_paragraph(
    doc: &mut Document,
    kind: Element,
    text: String,
    definition: Option<String>,
) -> Result<u64> {
    if doc.paragraphs.len() >= MAX_PARAGRAPHS {
        return Err(Error::Invalid(
            "Org contains more than 50,000 paragraphs".into(),
        ));
    }
    let id = doc.allocate_id()?;
    let mut paragraph = Paragraph::new(id, kind, text);
    paragraph.definition = definition;
    doc.paragraphs.push(paragraph);
    Ok(id)
}

fn add_note(doc: &mut Document, paragraph: u64, text: String, resolved: bool) -> Result<()> {
    let id = doc.allocate_id()?;
    doc.notes.push(Note {
        id,
        paragraph,
        text,
        resolved,
    });
    Ok(())
}

fn add_tag(doc: &mut Document, paragraph: u64, category: &str, item: String) -> Result<()> {
    if category.trim().is_empty() || item.trim().is_empty() {
        return Ok(());
    }
    let id = doc.allocate_id()?;
    doc.tags.push(Tag {
        id,
        paragraph,
        category: category.trim().to_owned(),
        item: item.trim().to_owned(),
    });
    Ok(())
}

fn apply_properties(
    doc: &mut Document,
    paragraph_id: u64,
    properties: &[(String, String)],
) -> Result<()> {
    for (name, value) in properties {
        let upper = name.to_ascii_uppercase();
        match upper.as_str() {
            "DESCRIPTION" | "SCRIPTCRAFT_SYNOPSIS" => {
                if let Some(paragraph) = doc.paragraphs.iter_mut().find(|p| p.id == paragraph_id) {
                    paragraph.synopsis = plain_text(value);
                }
            }
            "SCRIPTCRAFT_SCENE_NUMBER" => {
                if let Some(paragraph) = doc.paragraphs.iter_mut().find(|p| p.id == paragraph_id) {
                    paragraph.scene_number = Some(plain_text(value));
                }
            }
            "SCRIPTCRAFT_ELEMENT" => {
                if let Some((kind, definition_name)) = element_by_name(doc, value)
                    .map(|definition| (definition.kind(), definition.name.clone()))
                {
                    if let Some(paragraph) =
                        doc.paragraphs.iter_mut().find(|p| p.id == paragraph_id)
                    {
                        paragraph.kind = kind;
                        paragraph.definition = Some(definition_name);
                    }
                } else {
                    add_note(
                        doc,
                        paragraph_id,
                        format!("{PROPERTY_NOTE_PREFIX}{name} = {value}"),
                        false,
                    )?;
                }
            }
            "SCRIPTCRAFT_TODO" => {
                add_note(
                    doc,
                    paragraph_id,
                    format!("{TODO_NOTE_PREFIX}{}", value.trim()),
                    matches!(
                        value.trim().to_ascii_uppercase().as_str(),
                        "DONE" | "CANCELLED" | "CANCELED"
                    ),
                )?;
            }
            "SCRIPTCRAFT_NOTE" => {
                let (text, resolved) = parse_note_value(value);
                add_note(doc, paragraph_id, text, resolved)?;
            }
            _ if upper.starts_with("SCRIPTCRAFT_TAG_") => {
                if let Some((category, item)) = value.split_once('|') {
                    let category = category.trim();
                    let item = item.trim();
                    if let Some(tag) = doc.tags.iter_mut().find(|tag| {
                        tag.paragraph == paragraph_id
                            && tag.category == "Org"
                            && (tag.item == item || tag.item == org_tag(item))
                    }) {
                        tag.item = item.to_owned();
                        tag.category = if category.is_empty() {
                            "Org".into()
                        } else {
                            category.into()
                        };
                    } else {
                        add_tag(doc, paragraph_id, category, item.to_owned())?;
                    }
                }
            }
            _ if upper.starts_with("SCRIPTCRAFT_NOTE_") => {
                let (text, resolved) = parse_note_value(value);
                add_note(doc, paragraph_id, text, resolved)?;
            }
            _ => add_note(
                doc,
                paragraph_id,
                format!("{PROPERTY_NOTE_PREFIX}{name} = {value}"),
                false,
            )?,
        }
    }
    Ok(())
}

fn heading_element(doc: &Document, level: usize, text: &str) -> (Element, Option<String>) {
    if doc.kind.is_novel() {
        let name = match level {
            1 => "Part Heading",
            2 => "Chapter Title",
            3 => "Chapter Subtitle",
            _ => match (level - 4).min(3) {
                0 => "Outline 1",
                1 => "Outline 2",
                2 => "Outline 3",
                _ => "Outline 4",
            },
        };
        let definition = doc
            .element_definitions
            .iter()
            .find(|item| item.name == name);
        return (
            definition.map_or(Element::Section, |item| item.kind()),
            Some(name.into()),
        );
    }
    if is_scene_heading(text) {
        let definition = doc
            .element_definitions
            .iter()
            .find(|item| item.name.eq_ignore_ascii_case("Scene Heading"));
        (
            Element::SceneHeading,
            definition.map(|item| item.name.clone()),
        )
    } else {
        let name = format!("Outline {}", level.clamp(1, 4));
        let definition = doc
            .element_definitions
            .iter()
            .find(|item| item.name == name);
        (Element::Section, definition.map(|item| item.name.clone()))
    }
}

fn element_by_name<'a>(
    doc: &'a Document,
    name: &str,
) -> Option<&'a scrupulous_studio_doc::ElementDefinition> {
    doc.element_definitions
        .iter()
        .find(|definition| definition.name.eq_ignore_ascii_case(name.trim()))
}

fn parse_heading<'a>(
    line: &'a str,
    todo_states: &TodoStates,
) -> Option<(usize, Option<String>, Vec<String>, &'a str)> {
    let level = line.chars().take_while(|ch| *ch == '*').count();
    if level == 0
        || !line
            .as_bytes()
            .get(level)
            .is_some_and(u8::is_ascii_whitespace)
    {
        return None;
    }
    let mut text = line[level..].trim_start();
    let mut tags = Vec::new();
    if let Some(last_space) = text.rfind(char::is_whitespace) {
        let candidate = &text[last_space + 1..];
        if candidate.starts_with(':') && candidate.ends_with(':') {
            tags = candidate
                .split(':')
                .filter(|tag| !tag.is_empty())
                .map(str::to_owned)
                .collect();
            text = text[..last_space].trim_end();
        }
    }
    let mut words = text.splitn(2, char::is_whitespace);
    let first = words.next().unwrap_or_default();
    let remaining = words.next().unwrap_or_default();
    let (todo, text) = if todo_states.contains(first) {
        (Some(first.to_owned()), remaining)
    } else {
        (None, text)
    };
    Some((level, todo, tags, text.trim()))
}

fn keyword(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix("#+")?;
    let (key, value) = rest.split_once(':')?;
    if key.is_empty() || key.chars().any(char::is_whitespace) {
        return None;
    }
    Some((key, value.trim_start()))
}

fn property(line: &str) -> Option<(&str, &str)> {
    let rest = line.strip_prefix(':')?;
    let (name, value) = rest.split_once(':')?;
    if name.is_empty() || name.chars().any(char::is_whitespace) {
        return None;
    }
    Some((name, value.trim()))
}

fn parse_note_value(value: &str) -> (String, bool) {
    if let Some(text) = value.trim().strip_prefix("[resolved] ") {
        (text.to_owned(), true)
    } else {
        (value.trim().to_owned(), false)
    }
}

fn flatten_org_block(lines: &[String]) -> String {
    let joined = lines.join(" ");
    let trimmed = joined.trim();
    if let Some(text) = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("+ "))
    {
        return format!("- {}", plain_text(text));
    }
    if let Some(text) = trimmed.strip_prefix("* ") {
        return format!("- {}", plain_text(text));
    }
    plain_text(trimmed)
}

fn plain_text(source: &str) -> String {
    let (text, _) = inline_text(source);
    text
}

fn inline_text(source: &str) -> (String, TextStyle) {
    let mut text = source.trim().to_owned();
    let mut style = TextStyle::default();
    for (marker, field) in [('*', 0), ('/', 1), ('_', 2), ('+', 3)] {
        if text.len() > 2
            && text.starts_with(marker)
            && text.ends_with(marker)
            && !text[1..text.len() - 1].contains(marker)
        {
            match field {
                0 => style.bold = true,
                1 => style.italic = true,
                2 => style.underline = true,
                _ => style.strikethrough = true,
            }
            text = text[1..text.len() - 1].to_owned();
        }
    }
    (text, style)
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

pub fn write(doc: &Document) -> String {
    let projected = crate::project_export_emphasis(doc);
    let doc = projected.as_ref();
    let mut out = String::new();
    if !doc.title_page.title.trim().is_empty() {
        out.push_str("#+TITLE: ");
        out.push_str(&keyword_value(&doc.title_page.title));
        out.push('\n');
    }
    if !doc.title_page.author.trim().is_empty() {
        out.push_str("#+AUTHOR: ");
        out.push_str(&keyword_value(&doc.title_page.author));
        out.push('\n');
    }
    if !doc.title_page.draft_date.trim().is_empty() {
        out.push_str("#+DATE: ");
        out.push_str(&keyword_value(&doc.title_page.draft_date));
        out.push('\n');
    }
    for (name, value) in [
        ("CREDIT", doc.title_page.credit.as_str()),
        ("SOURCE", doc.title_page.source.as_str()),
        ("CONTACT", doc.title_page.contact.as_str()),
    ] {
        if !value.trim().is_empty() {
            out.push_str("#+SCRIPTCRAFT_");
            out.push_str(name);
            out.push_str(": ");
            out.push_str(&keyword_value(value));
            out.push('\n');
        }
    }
    // The kind keyword disambiguates heading levels on re-import; drawers/properties retain
    // element roles and annotations while remaining ignorable to general Org readers.
    out.push_str("#+SCRIPTCRAFT_KIND: ");
    out.push_str(if doc.kind.is_academic_writing() {
        "academic\n"
    } else if doc.kind.is_novel() {
        "novel\n"
    } else {
        "screenplay\n"
    });
    write_todo_directive(doc, &mut out);

    if doc.kind.is_long_form() {
        write_novel(doc, &mut out);
    } else {
        write_screenplay(doc, &mut out);
    }
    out
}

fn write_novel(doc: &Document, out: &mut String) {
    for paragraph in &doc.paragraphs {
        if paragraph.kind == Element::PageBreak {
            out.push_str("# SCRIPTCRAFT_PAGE_BREAK\n\n");
            continue;
        }
        let name = doc.element_name(paragraph);
        let level = match name {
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
        if let Some(level) = level {
            write_heading(doc, paragraph, level, out);
        } else {
            write_paragraph_markers(doc, paragraph, out);
            out.push_str("#+SCRIPTCRAFT_ELEMENT: ");
            out.push_str(&keyword_value(doc.element_name(paragraph)));
            out.push('\n');
            out.push_str(&styled_text(
                &doc.paragraph_text(paragraph),
                doc.paragraph_style(paragraph),
            ));
            out.push_str("\n\n");
        }
    }
}

fn write_screenplay(doc: &Document, out: &mut String) {
    for paragraph in &doc.paragraphs {
        match paragraph.kind {
            Element::PageBreak => out.push_str("# SCRIPTCRAFT_PAGE_BREAK\n\n"),
            Element::SceneHeading => write_heading(doc, paragraph, 2, out),
            Element::Section => write_heading(doc, paragraph, 1, out),
            _ => {
                write_paragraph_markers(doc, paragraph, out);
                out.push_str("#+SCRIPTCRAFT_ELEMENT: ");
                out.push_str(&keyword_value(doc.element_name(paragraph)));
                out.push('\n');
                out.push_str(&styled_text(
                    &doc.paragraph_text(paragraph),
                    doc.paragraph_style(paragraph),
                ));
                out.push_str("\n\n");
            }
        }
    }
}

fn write_heading(doc: &Document, paragraph: &Paragraph, level: usize, out: &mut String) {
    for _ in 0..level.clamp(1, 20) {
        out.push('*');
    }
    out.push(' ');
    let state = doc
        .notes
        .iter()
        .find(|note| note.paragraph == paragraph.id && note.text.starts_with(TODO_NOTE_PREFIX));
    if let Some(note) = state {
        out.push_str(note.text[TODO_NOTE_PREFIX.len()..].trim());
        out.push(' ');
    }
    out.push_str(&styled_text(
        &doc.paragraph_text(paragraph),
        doc.paragraph_style(paragraph),
    ));
    let tags = doc
        .tags
        .iter()
        .filter(|tag| tag.paragraph == paragraph.id)
        .collect::<Vec<_>>();
    if !tags.is_empty() {
        out.push_str(" :");
        for (index, tag) in tags.iter().enumerate() {
            if index > 0 {
                out.push(':');
            }
            out.push_str(&org_tag(&tag.item));
        }
        out.push(':');
    }
    out.push('\n');
    let has_synopsis = !paragraph.synopsis.trim().is_empty();
    let notes = doc
        .notes
        .iter()
        .filter(|note| note.paragraph == paragraph.id)
        .collect::<Vec<_>>();
    let properties = doc.tags.iter().any(|tag| tag.paragraph == paragraph.id)
        || has_synopsis
        || paragraph.scene_number.is_some()
        || notes
            .iter()
            .any(|note| !note.text.starts_with(TODO_NOTE_PREFIX));
    if properties {
        out.push_str(":PROPERTIES:\n");
        if has_synopsis {
            out.push_str(":DESCRIPTION: ");
            out.push_str(&property_value(&paragraph.synopsis));
            out.push('\n');
        }
        if let Some(scene_number) = paragraph.scene_number.as_deref() {
            out.push_str(":SCRIPTCRAFT_SCENE_NUMBER: ");
            out.push_str(&property_value(scene_number));
            out.push('\n');
        }
        out.push_str(":SCRIPTCRAFT_ELEMENT: ");
        out.push_str(&property_value(doc.element_name(paragraph)));
        out.push('\n');
        let mut note_index = 1;
        for note in notes
            .into_iter()
            .filter(|note| !note.text.starts_with(TODO_NOTE_PREFIX))
        {
            if let Some((name, value)) = note
                .text
                .strip_prefix(PROPERTY_NOTE_PREFIX)
                .and_then(|property| property.split_once(" = "))
                .filter(|(name, _)| {
                    !name.is_empty()
                        && name
                            .chars()
                            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
                })
            {
                out.push(':');
                out.push_str(name);
                out.push_str(": ");
                out.push_str(&property_value(value));
                out.push('\n');
                continue;
            }
            out.push_str(&format!(":SCRIPTCRAFT_NOTE_{note_index}: "));
            if note.resolved {
                out.push_str("[resolved] ");
            }
            out.push_str(&property_value(&note.text));
            out.push('\n');
            note_index += 1;
        }
        for tag in doc.tags.iter().filter(|tag| tag.paragraph == paragraph.id) {
            out.push_str(&format!(
                ":SCRIPTCRAFT_TAG_{:03}: {}|{}\n",
                tag.id,
                property_value(&tag.category),
                property_value(&tag.item)
            ));
        }
        out.push_str(":END:\n");
    }
    out.push('\n');
}

fn write_todo_directive(doc: &Document, out: &mut String) {
    let mut todo = vec![
        "TODO".to_owned(),
        "NEXT".to_owned(),
        "WAITING".to_owned(),
        "HOLD".to_owned(),
        "IN-PROGRESS".to_owned(),
    ];
    let mut done = vec!["DONE".to_owned(), "CANCELED".to_owned()];
    for note in &doc.notes {
        let Some(state) = note.text.strip_prefix(TODO_NOTE_PREFIX).map(str::trim) else {
            continue;
        };
        let states = if note.resolved { &mut done } else { &mut todo };
        if !states
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(state))
        {
            states.push(state.to_owned());
        }
    }
    out.push_str("#+TODO: ");
    out.push_str(&todo.join(" "));
    out.push_str(" | ");
    out.push_str(&done.join(" "));
    out.push_str("\n\n");
}

fn write_paragraph_markers(doc: &Document, paragraph: &Paragraph, out: &mut String) {
    for note in doc
        .notes
        .iter()
        .filter(|note| note.paragraph == paragraph.id)
    {
        out.push_str("#+SCRIPTCRAFT_NOTE: ");
        if note.resolved {
            out.push_str("[resolved] ");
        }
        out.push_str(&keyword_value(&note.text));
        out.push('\n');
    }
    for tag in doc.tags.iter().filter(|tag| tag.paragraph == paragraph.id) {
        out.push_str("#+SCRIPTCRAFT_TAG: ");
        out.push_str(&keyword_value(&tag.category));
        out.push('|');
        out.push_str(&keyword_value(&tag.item));
        out.push('\n');
    }
}

fn styled_text(text: &str, style: TextStyle) -> String {
    let mut value = text.to_owned();
    if style.bold {
        value = format!("*{value}*");
    }
    if style.italic {
        value = format!("/{value}/");
    }
    if style.underline {
        value = format!("_{value}_");
    }
    if style.strikethrough {
        value = format!("+{value}+");
    }
    value
}

fn keyword_value(value: &str) -> String {
    value.lines().map(str::trim).collect::<Vec<_>>().join(" ")
}

fn property_value(value: &str) -> String {
    value.lines().map(str::trim).collect::<Vec<_>>().join(" ")
}

fn org_tag(value: &str) -> String {
    let tag: String = value
        .chars()
        .map(|ch| {
            if ch.is_alphanumeric() || matches!(ch, '_' | '@' | '#' | '%' | '{' | '}' | '!') {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if tag.is_empty() { "tag".into() } else { tag }
}
