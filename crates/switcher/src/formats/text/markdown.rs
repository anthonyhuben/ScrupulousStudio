//! Standard Markdown import and export.
use crate::{Error, Result};
use scrupulous_studio_doc::{
    Document, Element, Note, Paragraph, ParagraphFormatOverride, TextStyle, TitleAlignment,
};
use std::collections::HashMap;

const MARKDOWN_TASK_NOTE_PREFIX: &str = "Markdown task: ";

#[derive(Clone, Debug)]
enum Block {
    Heading(usize, String),
    Paragraph(String),
    Quote(String),
    Aligned(TitleAlignment, String),
    Directive(String),
    List(Vec<String>),
    Table(Vec<String>),
    Code(String),
    Rule,
}

pub fn write(doc: &Document) -> String {
    if !doc.kind.is_long_form()
        && doc.paragraphs.iter().any(|paragraph| {
            matches!(
                paragraph.kind,
                Element::SceneHeading
                    | Element::Character
                    | Element::Dialogue
                    | Element::Parenthetical
                    | Element::Transition
                    | Element::Lyrics
            )
        })
    {
        return crate::fountain::write(doc);
    }
    if doc.kind.is_long_form() {
        write_novel(doc)
    } else {
        write_screenplay(doc)
    }
}

fn write_screenplay(doc: &Document) -> String {
    let mut out = String::new();
    if doc.include_title_page {
        if !doc.title_page.title.trim().is_empty() {
            out.push_str("# ");
            out.push_str(&escape_inline(&doc.title_page.title));
            out.push_str("\n\n");
        }

        for (label, value) in [
            ("Credit", doc.title_page.credit.as_str()),
            ("Author", doc.title_page.author.as_str()),
            ("Source", doc.title_page.source.as_str()),
            ("Draft date", doc.title_page.draft_date.as_str()),
            ("Contact", doc.title_page.contact.as_str()),
        ] {
            if !value.trim().is_empty() {
                out.push_str("**");
                out.push_str(label);
                out.push_str(":** ");
                out.push_str(&escape_inline(value));
                out.push_str("\n\n");
            }
        }
    }

    crate::highland::write_directives(doc, &mut out);
    write_boneyards(doc, None, &mut out);
    for paragraph in &doc.paragraphs {
        if write_markup_block(doc, paragraph, &mut out) {
            append_notes(doc, paragraph, &mut out);
            write_boneyards(doc, Some(paragraph.id), &mut out);
            continue;
        }
        let render = |bold, italic, list| {
            styled_paragraph(doc, paragraph, paragraph.style, bold, italic, list)
        };
        match paragraph.kind {
            Element::PageBreak => out.push_str("===\n\n"),
            Element::SceneHeading => {
                out.push_str("## ");
                out.push_str(&render(false, false, false));
                out.push_str("\n\n");
            }
            Element::Section => {
                out.push_str("### ");
                out.push_str(&render(false, false, false));
                out.push_str("\n\n");
            }
            Element::Character => {
                out.push_str(&render(true, false, false));
                out.push_str("\n\n");
            }
            Element::Dialogue => {
                for line in render(false, false, false).split('\n') {
                    out.push_str("> ");
                    out.push_str(line);
                    out.push('\n');
                }
                out.push('\n');
            }
            Element::Parenthetical => {
                out.push_str(&render(false, true, false));
                out.push_str("\n\n");
            }
            Element::Transition | Element::Shot => {
                out.push_str(&render(true, false, false));
                out.push_str("\n\n");
            }
            Element::Action
            | Element::General
            | Element::Centered
            | Element::Lyrics
            | Element::Synopsis => {
                if paragraph.text.starts_with("- ") {
                    out.push_str(&task_list_prefix(doc, paragraph));
                    out.push_str(&render(false, false, true));
                } else {
                    out.push_str(&render(false, false, false));
                }
                out.push_str("\n\n");
            }
        }
        append_notes(doc, paragraph, &mut out);
        write_boneyards(doc, Some(paragraph.id), &mut out);
    }
    out
}

fn write_novel(doc: &Document) -> String {
    // This writer emits manuscript headings and prose without a document-kind declaration.
    // Adding `scriptcraft_kind: novel` in front matter would let the reader below select
    // the Novel model when reopening this export.
    let mut out = String::new();
    if doc.include_title_page {
        if !doc.title_page.title.trim().is_empty() {
            out.push_str("# ");
            out.push_str(&escape_inline(&doc.title_page.title));
            out.push_str("\n\n");
        }
        for (label, value) in [
            ("Credit", doc.title_page.credit.as_str()),
            ("Author", doc.title_page.author.as_str()),
            ("Source", doc.title_page.source.as_str()),
            ("Draft date", doc.title_page.draft_date.as_str()),
            ("Contact", doc.title_page.contact.as_str()),
        ] {
            if !value.trim().is_empty() {
                out.push_str("**");
                out.push_str(label);
                out.push_str(":** ");
                out.push_str(&escape_inline(value));
                out.push_str("\n\n");
            }
        }
    }

    crate::highland::write_directives(doc, &mut out);
    write_boneyards(doc, None, &mut out);
    for paragraph in &doc.paragraphs {
        if write_markup_block(doc, paragraph, &mut out) {
            append_notes(doc, paragraph, &mut out);
            write_boneyards(doc, Some(paragraph.id), &mut out);
            continue;
        }

        if paragraph.kind == Element::PageBreak {
            out.push_str("===\n\n");
            continue;
        }
        if !paragraph.kind.is_printed() {
            continue;
        }
        let name = doc.element_name(paragraph);
        let text = styled_paragraph(
            doc,
            paragraph,
            doc.paragraph_style(paragraph),
            false,
            false,
            false,
        );
        match name {
            "Chapter Title" => {
                out.push_str("## ");
                out.push_str(&text);
                out.push_str("\n\n");
            }
            "Part Heading" => {
                out.push_str("# ");
                out.push_str(&text);
                out.push_str("\n\n");
            }
            "Chapter Subtitle" => {
                out.push_str("### ");
                out.push_str(&text);
                out.push_str("\n\n");
            }
            "Scene Break" => out.push_str("* * *\n\n"),
            "Poetry / Verse" => {
                for line in text.lines() {
                    out.push_str(line);
                    out.push_str("  \n");
                }
                out.push('\n');
            }
            "Block Quote" | "Epigraph" => {
                for line in text.lines() {
                    out.push_str("> ");
                    out.push_str(line);
                    out.push('\n');
                }
                out.push('\n');
            }
            "Attribution" => {
                out.push_str("— ");
                out.push_str(&text);
                out.push_str("\n\n");
            }
            _ => {
                if paragraph.text.starts_with("- ") {
                    out.push_str(&task_list_prefix(doc, paragraph));
                    out.push_str(&styled_paragraph(
                        doc,
                        paragraph,
                        doc.paragraph_style(paragraph),
                        false,
                        false,
                        true,
                    ));
                } else {
                    out.push_str(&text);
                }
                out.push_str("\n\n");
            }
        }
        append_notes(doc, paragraph, &mut out);
        write_boneyards(doc, Some(paragraph.id), &mut out);
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MarkdownSource {
    Document,
    IncludedFile,
    Highland,
}

pub fn read(source: &str) -> Result<Document> {
    read_impl(source, MarkdownSource::Document)
}

pub(crate) fn read_fragment(source: &str) -> Result<Document> {
    read_impl(source, MarkdownSource::IncludedFile)
}

fn read_impl(source: &str, source_kind: MarkdownSource) -> Result<Document> {
    if source.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return Err(Error::Invalid("Markdown input exceeds 16 MiB".into()));
    }
    if source_kind == MarkdownSource::Document && !source.trim_start().starts_with("---") {
        let recovery = crate::screenplay_recovery::recover_source(source);
        if recovery.total_changes > 0 {
            return crate::fountain::read(&recovery.text);
        }
    }
    let normalized = source
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let lines: Vec<&str> = normalized.lines().collect();
    let (front_matter, body_lines) = extract_front_matter(&lines);
    let (footnotes, body_lines) = extract_footnotes(&body_lines);
    let (references, body_lines) = extract_references(&body_lines);
    let mut series = 1;
    let mut fence = None;
    let body_lines: Vec<_> = body_lines
        .iter()
        .map(|line| {
            if fenced_line(line, &mut fence) {
                return (*line).to_owned();
            }
            crate::markup::expand_series(
                &crate::markup::resolve_references(line, &references),
                &mut series,
            )
        })
        .collect();
    let body_lines: Vec<_> = body_lines.iter().map(String::as_str).collect();
    let blocks = parse_blocks(&body_lines);
    let is_screenplay = front_matter.is_empty()
        && footnotes.is_empty()
        && blocks.iter().any(|block| match block {
            Block::Paragraph(text) => {
                let mut lines = text.lines();
                let first = lines.next().unwrap_or_default();
                is_scene_heading(first)
                    || crate::fountain::forced_scene(first).is_some()
                    || first
                        .strip_prefix('@')
                        .is_some_and(|name| name.chars().any(char::is_alphabetic))
                    || (lines.next().is_some()
                        && crate::fountain::cue(first.trim_end_matches('^').trim()))
            }
            _ => false,
        });
    if is_screenplay {
        return crate::fountain::read(&body_lines.join("\n"));
    }
    // Front matter is parsed before blocks so a declared novel kind can select novel
    // paragraph definitions before heading levels are mapped to chapter/part roles.
    let kind = front_matter
        .get("scriptcraft_kind")
        .or_else(|| front_matter.get("document_kind"))
        .or_else(|| front_matter.get("kind"))
        .or_else(|| front_matter.get("type"))
        .map(|value| value.to_ascii_lowercase());
    let mut doc = if kind
        .as_deref()
        .is_some_and(|value| matches!(value, "novel" | "book"))
    {
        Document::new_novel()
    } else {
        Document::default()
    };
    doc.paragraphs.clear();
    doc.notes.clear();
    doc.next_id = 1;
    doc.include_title_page = false;
    if let Some(title) = front_matter.get("title") {
        doc.title_page.title = title.clone();
        doc.include_title_page = true;
    }
    for (key, field) in [
        ("author", "author"),
        ("date", "draft_date"),
        ("draft_date", "draft_date"),
        ("credit", "credit"),
        ("source", "source"),
        ("contact", "contact"),
    ] {
        if let Some(value) = front_matter.get(key) {
            set_title_field(&mut doc, field, value);
            doc.include_title_page = true;
        }
    }
    let mut body_started = false;
    let mut first_heading = true;
    let mut block_index = 0;
    let mut pending_notes = Vec::new();
    let mut explicit = std::collections::BTreeSet::new();
    while block_index < blocks.len() {
        let block = &blocks[block_index];
        match block {
            Block::Heading(level, text)
                if source_kind != MarkdownSource::IncludedFile
                    && first_heading
                    && *level == 1
                    && (front_matter
                        .get("title")
                        .map_or(source_kind == MarkdownSource::Highland, |title| {
                            inline_plain(text).eq_ignore_ascii_case(title.trim())
                        })
                        || matches!(blocks.get(block_index + 1), Some(Block::Paragraph(text)) if title_metadata(text).is_some())) =>
            {
                if front_matter.get("title").is_none() {
                    doc.title_page.title = inline_plain(text);
                    doc.include_title_page = true;
                }
                first_heading = false;
                block_index += 1;
                continue;
            }
            Block::Paragraph(text) if !body_started => {
                if let Some((field, value)) = title_metadata(text) {
                    set_title_field(&mut doc, field, &inline_plain(value));
                    doc.include_title_page = true;
                    block_index += 1;
                    continue;
                }
            }
            _ => {}
        }
        first_heading = false;
        body_started = true;

        let paragraph_count = doc.paragraphs.len();
        match block {
            Block::Directive(text) => {
                if !doc.paragraphs.is_empty()
                    || !crate::highland::apply_directive(&mut doc.header_footer, text)
                {
                    let id = add(
                        &mut doc,
                        Element::Action,
                        text.clone(),
                        TextStyle::default(),
                    )?;
                    if let Some(paragraph) = doc.paragraphs.last_mut() {
                        paragraph.markup_directive = true;
                    }
                    explicit.insert(id);
                }
            }
            Block::Aligned(alignment, text) => {
                let (text, annotations) = crate::fountain::markdown_annotations(text);
                let text = inline_content(&text, true);
                let kind = if *alignment == TitleAlignment::Right && crate::fountain::cue(&text) {
                    Element::Transition
                } else {
                    Element::Action
                };
                let id = add(&mut doc, kind, text, TextStyle::default())?;
                if let Some(paragraph) = doc.paragraphs.last_mut() {
                    paragraph.format_override = Some(ParagraphFormatOverride {
                        alignment: Some(*alignment),
                        ..Default::default()
                    });
                }
                explicit.insert(id);
                crate::fountain::attach_annotations(&mut doc, &annotations, &mut pending_notes)?;
            }
            Block::Heading(level, text) => {
                let (text, annotations) = crate::fountain::markdown_annotations(text);
                let (text, references) = strip_footnote_references(&text, &footnotes);
                let text = inline_content(&text, true);
                let (kind, definition) = if doc.kind.is_long_form() {
                    let name = novel_heading_name(*level);
                    let definition = doc
                        .element_definitions
                        .iter()
                        .find(|definition| definition.name == name);
                    (
                        definition.map_or(Element::Section, |definition| definition.kind()),
                        Some(name.to_owned()),
                    )
                } else {
                    (
                        if is_scene_heading(&crate::fountain::plain_text(&text)) {
                            Element::SceneHeading
                        } else {
                            Element::General
                        },
                        None,
                    )
                };
                let (text, number) = if kind == Element::SceneHeading
                    && definition.is_none()
                    && let Some((heading, number)) = crate::fountain::scene_suffix(&text)
                {
                    (heading.to_owned(), Some(number.to_owned()))
                } else {
                    (text, None)
                };
                let paragraph = add(&mut doc, kind, text, TextStyle::default())?;
                if let Some(entry) = doc.paragraphs.last_mut() {
                    entry.definition = definition;
                    entry.markup_heading_level = Some(*level as u8);
                    entry.scene_number = number;
                }
                attach_footnotes(&mut doc, paragraph, &references, &footnotes)?;
                crate::fountain::attach_annotations(&mut doc, &annotations, &mut pending_notes)?;
            }
            Block::Paragraph(text) => {
                let (text, annotations) = crate::fountain::markdown_annotations(text);
                let (text, references) =
                    strip_footnote_references(&text.replace('\n', " "), &footnotes);
                if text.trim().is_empty() {
                    crate::fountain::attach_annotations(
                        &mut doc,
                        &annotations,
                        &mut pending_notes,
                    )?;
                    block_index += 1;
                    continue;
                }
                let forced_action = text.starts_with('!') && !text.starts_with("![");
                let text = if forced_action { &text[1..] } else { &text };
                let raw = text;
                let (text, style) = inline_styled(raw);
                let next_is_quote = markdown_dialogue_follows(&blocks, block_index + 1);
                // Markdown can't say "Character" directly; infer screenplay cues only when
                // bold uppercase text is immediately followed by a blockquote dialogue block.
                let plain = crate::fountain::plain_text(&text);
                let kind = if forced_action {
                    Element::Action
                } else if text.starts_with('=') && !text.starts_with("==") {
                    Element::Synopsis
                } else if text.starts_with('~') && !text.starts_with("~~") {
                    Element::Lyrics
                } else if is_transition(&plain) {
                    Element::Transition
                } else if style.bold
                    && is_uppercase_cue(&plain)
                    && next_is_quote
                    && !crate::text::is_act_or_end_marker(&plain)
                {
                    Element::Character
                } else if style.bold && highland_shot_heading(&plain) {
                    Element::Shot
                } else if style.italic && plain.trim().starts_with('(') {
                    Element::Parenthetical
                } else if style.bold && highland_transition(&plain) {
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
                let (text, style) =
                    if matches!(kind, Element::Action | Element::Synopsis | Element::Lyrics) {
                        let body = if matches!(kind, Element::Synopsis | Element::Lyrics) {
                            raw[1..].trim_start()
                        } else {
                            raw
                        };
                        (inline_content(body, true), TextStyle::default())
                    } else {
                        (text, style)
                    };
                let paragraph = add(&mut doc, kind, text, style)?;
                if forced_action {
                    explicit.insert(paragraph);
                }
                attach_footnotes(&mut doc, paragraph, &references, &footnotes)?;
                crate::fountain::attach_annotations(&mut doc, &annotations, &mut pending_notes)?;
            }
            Block::Quote(text) => {
                let (text, annotations) = crate::fountain::markdown_annotations(text);
                let (text, references) = strip_footnote_references(&text, &footnotes);
                let text = inline_content(&text, true);
                let kind = if doc.paragraphs.last().is_some_and(|p| {
                    matches!(
                        p.kind,
                        Element::Character | Element::Parenthetical | Element::Dialogue
                    )
                }) {
                    Element::Dialogue
                } else {
                    Element::Action
                };
                let paragraph = add(&mut doc, kind, text, TextStyle::default())?;
                if kind == Element::Action
                    && let Some(entry) = doc.paragraphs.last_mut()
                {
                    crate::markup::format_quote(entry, doc.kind.is_long_form());
                    explicit.insert(paragraph);
                }
                attach_footnotes(&mut doc, paragraph, &references, &footnotes)?;
                crate::fountain::attach_annotations(&mut doc, &annotations, &mut pending_notes)?;
            }
            Block::List(items) => {
                for item in items {
                    let content = list_item(item).unwrap_or(item);
                    let prefix = &item[..item.len() - content.len()];
                    let (item, task_state) = task_item(content);
                    let (item, annotations) = crate::fountain::markdown_annotations(item);
                    let (item, references) = strip_footnote_references(&item, &footnotes);
                    let text = inline_content(&item, true);
                    let paragraph = add(
                        &mut doc,
                        Element::Action,
                        format!("{prefix}{text}"),
                        TextStyle::default(),
                    )?;
                    attach_footnotes(&mut doc, paragraph, &references, &footnotes)?;
                    crate::fountain::attach_annotations(
                        &mut doc,
                        &annotations,
                        &mut pending_notes,
                    )?;
                    if let Some(checked) = task_state {
                        add_note(
                            &mut doc,
                            paragraph,
                            format!(
                                "{MARKDOWN_TASK_NOTE_PREFIX}{}",
                                if checked { "checked" } else { "unchecked" }
                            ),
                            checked,
                        )?;
                    }
                }
            }
            Block::Table(rows) => {
                for (index, row) in rows.iter().enumerate() {
                    let (row, annotations) = crate::fountain::markdown_annotations(row);
                    let (row, references) = strip_footnote_references(&row, &footnotes);
                    let (row, style) = inline_styled(&row);
                    let style = TextStyle {
                        bold: index == 0 || style.bold,
                        ..style
                    };
                    let paragraph = add(&mut doc, Element::Action, row, style)?;
                    explicit.insert(paragraph);
                    attach_footnotes(&mut doc, paragraph, &references, &footnotes)?;
                    crate::fountain::attach_annotations(
                        &mut doc,
                        &annotations,
                        &mut pending_notes,
                    )?;
                }
            }
            Block::Code(text) => {
                add(
                    &mut doc,
                    Element::Action,
                    text.clone(),
                    TextStyle::default(),
                )?;
            }
            Block::Rule => {
                add(
                    &mut doc,
                    Element::PageBreak,
                    String::new(),
                    TextStyle::default(),
                )?;
            }
        }
        if doc.paragraphs.len() > paragraph_count {
            crate::fountain::attach_pending_notes(&mut doc, &mut pending_notes)?;
        }
        block_index += 1;
    }
    if doc.paragraphs.is_empty() && !pending_notes.is_empty() {
        add(
            &mut doc,
            Element::Action,
            String::new(),
            TextStyle::default(),
        )?;
        crate::fountain::attach_pending_notes(&mut doc, &mut pending_notes)?;
    }
    doc.show_scene_numbers = doc.paragraphs.iter().any(|p| p.scene_number.is_some());
    crate::text::classify_imported_screenplay_preserving(&mut doc, &explicit);
    doc.validate()?;
    Ok(doc)
}

/// Read Highland's Markdown screenplay text, where scene headings and dialogue
/// may be separated by soft line breaks instead of Markdown blocks.
pub(crate) fn read_highland(source: &str) -> Result<Document> {
    let normalized = source
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let structured = structure_highland_screenplay(&normalized);
    if structured.len() <= scrupulous_studio_doc::MAX_FILE_BYTES {
        read_impl(&structured, MarkdownSource::Highland)
    } else {
        read_impl(&normalized, MarkdownSource::Highland)
    }
}

fn structure_highland_screenplay(source: &str) -> String {
    let lines: Vec<_> = source.lines().collect();
    let scene_headings = lines
        .iter()
        .filter(|line| is_scene_heading(&inline_plain(line)))
        .count();
    // A lone INT./EXT. line in an essay is not enough evidence that the
    // Markdown file also contains a screenplay.
    if scene_headings < 2 {
        return source.to_owned();
    }

    let mut output = Vec::with_capacity(lines.len());
    let mut cursor = 0;
    while cursor < lines.len() {
        if lines[cursor].trim().is_empty() {
            output.push(String::new());
            cursor += 1;
            continue;
        }
        let start = cursor;
        while cursor < lines.len() && !lines[cursor].trim().is_empty() {
            cursor += 1;
        }
        let paragraph = &lines[start..cursor];
        let converted = if markdown_block(paragraph) {
            None
        } else {
            structure_highland_paragraph(paragraph)
        };
        if let Some(blocks) = converted {
            for (index, block) in blocks.iter().enumerate() {
                if index > 0 {
                    output.push(String::new());
                }
                output.extend(block.lines().map(str::to_owned));
            }
        } else {
            output.extend(paragraph.iter().map(|line| (*line).to_owned()));
        }
    }
    output.join("\n")
}

fn markdown_block(lines: &[&str]) -> bool {
    let Some(first) = lines.first().map(|line| line.trim_start()) else {
        return true;
    };
    heading(first).is_some()
        || first.starts_with('>')
        || code_fence(first).is_some()
        || list_item(first).is_some()
        || table_row(first).is_some()
        || is_rule(first)
        || first.starts_with("<!--")
}

fn structure_highland_paragraph(lines: &[&str]) -> Option<Vec<String>> {
    let mut blocks = Vec::new();
    let mut plain_lines = Vec::new();
    let mut cursor = 0;
    let mut changed = false;
    while cursor < lines.len() {
        let plain = inline_plain(lines[cursor]).trim().to_owned();
        if is_scene_heading(&plain) {
            flush_highland_lines(&mut plain_lines, &mut blocks);
            blocks.push(format!("## {plain}"));
            changed = true;
            cursor += 1;
            continue;
        }
        if highland_shot_heading(&plain) {
            flush_highland_lines(&mut plain_lines, &mut blocks);
            blocks.push(format!("**{plain}**"));
            changed = true;
            cursor += 1;
            continue;
        }
        if highland_cue(lines[cursor]) && cue_has_dialogue(lines, cursor) {
            flush_highland_lines(&mut plain_lines, &mut blocks);
            blocks.push(format!("**{plain}**"));
            changed = true;
            cursor += 1;
            if cursor < lines.len() && highland_parenthetical(lines[cursor]) {
                let parenthetical = inline_plain(lines[cursor]).trim().to_owned();
                blocks.push(format!("*{parenthetical}*"));
                cursor += 1;
            }
            let mut dialogue = Vec::new();
            while cursor < lines.len() {
                let next = inline_plain(lines[cursor]).trim().to_owned();
                if is_scene_heading(&next)
                    || highland_cue(lines[cursor]) && cue_has_dialogue(lines, cursor)
                    || highland_transition(&next)
                {
                    break;
                }
                dialogue.push(format!("> {}", lines[cursor].trim()));
                cursor += 1;
            }
            if !dialogue.is_empty() {
                blocks.push(dialogue.join("\n"));
            }
            continue;
        }
        if highland_transition(&plain) {
            flush_highland_lines(&mut plain_lines, &mut blocks);
            blocks.push(format!("**{plain}**"));
            changed = true;
            cursor += 1;
            continue;
        }
        plain_lines.push(lines[cursor]);
        cursor += 1;
    }
    flush_highland_lines(&mut plain_lines, &mut blocks);
    changed.then_some(blocks)
}

fn flush_highland_lines(lines: &mut Vec<&str>, blocks: &mut Vec<String>) {
    if !lines.is_empty() {
        blocks.push(lines.drain(..).collect::<Vec<_>>().join("\n"));
    }
}

fn cue_has_dialogue(lines: &[&str], cue: usize) -> bool {
    let next = cue + 1;
    if next >= lines.len() {
        return false;
    }
    if highland_parenthetical(lines[next]) {
        let dialogue = next + 1;
        dialogue < lines.len()
            && !is_scene_heading(&inline_plain(lines[dialogue]))
            && !highland_cue(lines[dialogue])
    } else {
        !is_scene_heading(&inline_plain(lines[next])) && !highland_cue(lines[next])
    }
}

fn highland_cue(line: &str) -> bool {
    let plain = inline_plain(line);
    let cue = plain.trim();
    cue.chars().count() <= 64
        && cue.chars().filter(|ch| ch.is_alphabetic()).count() >= 3
        && is_uppercase_cue(cue)
        && !crate::text::is_act_or_end_marker(cue)
        && !cue.ends_with(':')
        && cue.chars().all(|ch| {
            ch.is_alphanumeric() || matches!(ch, ' ' | '\'' | '’' | '-' | '.' | '(' | ')')
        })
}

fn highland_parenthetical(line: &str) -> bool {
    let plain = inline_plain(line);
    let value = plain.trim();
    value.starts_with('(') && value.ends_with(')')
}

fn highland_transition(line: &str) -> bool {
    let upper = line.trim().to_ascii_uppercase();
    is_transition(&upper) || upper == "INTO:" || upper == "FADE IN:"
}

fn highland_shot_heading(line: &str) -> bool {
    let upper = line.trim().to_ascii_uppercase();
    [
        "ESTABLISHING SHOT:",
        "SERIES OF SHOTS:",
        "CLOSE ON:",
        "INSERT:",
        "ANGLE ON:",
        "POV:",
    ]
    .iter()
    .any(|prefix| upper.starts_with(prefix))
}

fn extract_front_matter<'a>(lines: &[&'a str]) -> (HashMap<String, String>, Vec<&'a str>) {
    if lines.first().is_none_or(|line| line.trim() != "---") {
        return (HashMap::new(), lines.to_vec());
    }
    let Some(end) = lines
        .iter()
        .enumerate()
        .skip(1)
        .find_map(|(index, line)| matches!(line.trim(), "---" | "...").then_some(index))
    else {
        return (HashMap::new(), lines.to_vec());
    };
    let mut metadata = HashMap::new();
    for line in &lines[1..end] {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim().to_ascii_lowercase().replace('-', "_");
        if key.is_empty() {
            continue;
        }
        let value = yaml_scalar(value);
        if value.is_empty()
            || value.starts_with('[')
            || value.starts_with('{')
            || matches!(value.as_str(), "|" | ">")
        {
            continue;
        }
        metadata.insert(key, value);
    }
    (metadata, lines[end + 1..].to_vec())
}

fn yaml_scalar(value: &str) -> String {
    let original = value.trim();
    let mut value = original;
    let mut quote = None;
    let mut escaped = false;
    for (index, character) in original.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if character == '\\' && quote == Some('"') {
            escaped = true;
        } else if quote == Some(character) {
            quote = None;
        } else if quote.is_none() && matches!(character, '\'' | '"') {
            quote = Some(character);
        } else if quote.is_none()
            && character == '#'
            && index > 0
            && original[..index]
                .chars()
                .last()
                .is_some_and(char::is_whitespace)
        {
            value = original[..index].trim_end();
            break;
        }
    }
    if value.len() >= 2 && value.starts_with('"') && value.ends_with('"') {
        return value[1..value.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\\\", "\\");
    }
    if value.len() >= 2 && value.starts_with('\'') && value.ends_with('\'') {
        return value[1..value.len() - 1].replace("''", "'");
    }
    value.to_owned()
}

fn extract_footnotes<'a>(lines: &[&'a str]) -> (HashMap<String, String>, Vec<&'a str>) {
    let mut definitions = HashMap::new();
    let mut body = Vec::new();
    let mut index = 0;
    let mut fence: Option<(char, usize)> = None;
    while index < lines.len() {
        let line = lines[index];
        if let Some((mark, length)) = fence {
            body.push(line);
            if code_fence(line.trim_start())
                .is_some_and(|(close, size)| close == mark && size >= length)
            {
                fence = None;
            }
            index += 1;
            continue;
        }
        if let Some(opening) = code_fence(line.trim_start()) {
            fence = Some(opening);
            body.push(line);
            index += 1;
            continue;
        }
        if let Some((label, first_line)) = footnote_definition(line) {
            let mut content = vec![first_line.trim().to_owned()];
            index += 1;
            while index < lines.len() {
                let next = lines[index];
                if next.trim().is_empty()
                    && lines
                        .get(index + 1)
                        .is_some_and(|after| after.starts_with(' ') || after.starts_with('\t'))
                {
                    content.push(String::new());
                    index += 1;
                    continue;
                }
                if next.starts_with(' ') || next.starts_with('\t') {
                    content.push(next.trim().to_owned());
                    index += 1;
                } else {
                    break;
                }
            }
            definitions.insert(label.to_owned(), content.join(" ").trim().to_owned());
            body.push("");
            continue;
        }
        body.push(line);
        index += 1;
    }
    (definitions, body)
}

fn footnote_definition(line: &str) -> Option<(&str, &str)> {
    if line.trim_start() != line {
        return None;
    }
    let rest = line.strip_prefix("[^")?;
    let (label, content) = rest.split_once("]:")?;
    (!label.trim().is_empty()).then_some((label.trim(), content.trim_start()))
}

fn fenced_line(line: &str, fence: &mut Option<(char, usize)>) -> bool {
    let marker = code_fence(line);
    if let Some((mark, length)) = *fence {
        if marker.is_some_and(|(close, size)| close == mark && size >= length) {
            *fence = None;
        }
        true
    } else {
        *fence = marker;
        marker.is_some()
    }
}

fn extract_references<'a>(lines: &[&'a str]) -> (crate::markup::References, Vec<&'a str>) {
    let mut references = crate::markup::References::new();
    let mut fence = None;
    let body = lines
        .iter()
        .map(|&line| {
            if !fenced_line(line, &mut fence)
                && crate::markup::collect_reference(line, &mut references)
            {
                ""
            } else {
                line
            }
        })
        .collect();
    (references, body)
}

fn page_break(line: &str) -> bool {
    line.len() >= 3 && line.bytes().all(|byte| byte == b'=')
}

fn alignment(line: &str) -> Option<(TitleAlignment, &str)> {
    if let Some(text) = line
        .strip_prefix('>')
        .and_then(|text| text.strip_suffix('<'))
        && !scrupulous_studio_doc::markup::escaped(line, line.len() - 1)
    {
        return Some((TitleAlignment::Center, text.trim()));
    }
    if let Some(text) = line.strip_suffix('>')
        && !text.trim().is_empty()
        && !scrupulous_studio_doc::markup::escaped(line, text.len())
    {
        return Some((TitleAlignment::Right, text.trim_end()));
    }
    None
}

fn parse_blocks(lines: &[&str]) -> Vec<Block> {
    let mut blocks = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim();
        if line.is_empty() {
            i += 1;
            continue;
        }
        if let Some((level, text)) = heading(line) {
            blocks.push(Block::Heading(level, text.to_owned()));
            i += 1;
            continue;
        }
        if let Some((fence, fence_len)) = code_fence(line) {
            i += 1;
            let mut contents = Vec::new();
            while i < lines.len()
                && !code_fence(lines[i].trim_start())
                    .is_some_and(|(close, size)| close == fence && size >= fence_len)
            {
                contents.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            blocks.push(Block::Code(contents.join("\n")));
            continue;
        }
        if let Some((end, rows)) = parse_table(lines, i) {
            blocks.push(Block::Table(rows));
            i = end;
            continue;
        }
        if let Some(open) = line.find("/*")
            && !scrupulous_studio_doc::markup::escaped(line, open)
            && !line[open + 2..].contains("*/")
            && let Some(end) = lines[i + 1..].iter().position(|line| line.contains("*/"))
        {
            let end = i + 1 + end;
            blocks.push(Block::Paragraph(lines[i..=end].join("\n")));
            i = end + 1;
            continue;
        }
        if crate::markup::print_directive(line) {
            blocks.push(Block::Directive(line.to_owned()));
            i += 1;
            continue;
        }
        if let Some((alignment, text)) = alignment(line) {
            blocks.push(Block::Aligned(alignment, text.to_owned()));
            i += 1;
            continue;
        }
        if is_rule(line) || page_break(line) {
            blocks.push(Block::Rule);
            i += 1;
            continue;
        }
        if line.starts_with('>') {
            let mut quote = Vec::new();
            while i < lines.len()
                && lines[i].trim_start().starts_with('>')
                && alignment(lines[i].trim()).is_none()
            {
                quote.push(
                    lines[i]
                        .trim_start()
                        .strip_prefix('>')
                        .unwrap_or_default()
                        .trim_start(),
                );
                i += 1;
            }
            blocks.push(Block::Quote(quote.join("\n")));
            continue;
        }
        if list_item(line).is_some() {
            let mut items = Vec::new();
            while i < lines.len() {
                let current = lines[i].trim();
                if list_item(current).is_some() {
                    items.push(current.to_owned());
                    i += 1;
                } else if current.is_empty() {
                    let next_is_item = lines
                        .get(i + 1)
                        .is_some_and(|next| list_item(next.trim()).is_some());
                    if next_is_item {
                        i += 1;
                    } else {
                        break;
                    }
                } else {
                    break;
                }
            }
            blocks.push(Block::List(items));
            continue;
        }

        if line.contains(" :: ") || line.starts_with(['=', '~']) && !line.starts_with("~~") {
            blocks.push(Block::Paragraph(line.to_owned()));
            i += 1;
            continue;
        }
        let mut paragraph = vec![line.to_owned()];
        i += 1;
        while i < lines.len() {
            let next = lines[i].trim();
            if next == "---" {
                blocks.push(Block::Heading(2, paragraph.join(" ")));
                paragraph.clear();
                i += 1;
                break;
            }
            if next.is_empty()
                || heading(next).is_some()
                || code_fence(next).is_some()
                || is_rule(next)
                || page_break(next)
                || crate::markup::print_directive(next)
                || alignment(next).is_some()
                || next.contains(" :: ")
                || next.starts_with(['=', '~', '>', '@', '!'])
                || is_scene_heading(next)
                || list_item(next).is_some()
                || table_row(next).is_some()
            {
                break;
            }
            paragraph.push(next.to_owned());
            i += 1;
        }
        if !paragraph.is_empty() {
            blocks.push(Block::Paragraph(paragraph.join("\n")));
        }
    }
    blocks
}

fn heading(line: &str) -> Option<(usize, &str)> {
    scrupulous_studio_doc::markup::heading(line).map(|(level, text)| (usize::from(level), text))
}

fn code_fence(line: &str) -> Option<(char, usize)> {
    let trimmed = line.trim_start();
    let mark = trimmed.chars().next()?;
    if !matches!(mark, '`' | '~') {
        return None;
    }
    let size = trimmed.chars().take_while(|c| *c == mark).count();
    (size >= 3).then_some((mark, size))
}

fn is_rule(line: &str) -> bool {
    let compact: String = line.chars().filter(|c| !c.is_whitespace()).collect();
    compact.len() >= 3
        && compact.chars().next().is_some_and(|mark| {
            matches!(mark, '-' | '*' | '_') && compact.chars().all(|c| c == mark)
        })
}

fn table_row(line: &str) -> Option<Vec<String>> {
    if !line.contains('|') {
        return None;
    }
    let mut cells = Vec::new();
    let mut cell = String::new();
    let mut escaped = false;
    for character in line.trim().chars() {
        if escaped {
            if character != '|' {
                cell.push('\\');
            }
            cell.push(character);
            escaped = false;
        } else if character == '\\' {
            escaped = true;
        } else if character == '|' {
            cells.push(cell.trim().to_owned());
            cell.clear();
        } else {
            cell.push(character);
        }
    }
    if escaped {
        cell.push('\\');
    }
    cells.push(cell.trim().to_owned());
    if line.trim_start().starts_with('|') {
        cells.remove(0);
    }
    if line.trim_end().ends_with('|') && !cells.is_empty() {
        cells.pop();
    }
    Some(cells)
}

pub(crate) fn parse_table(lines: &[&str], start: usize) -> Option<(usize, Vec<String>)> {
    let header = table_row(lines.get(start)?.trim())?;
    if !table_separator(lines.get(start + 1)?.trim()) {
        return None;
    }
    let mut rows = vec![header];
    let mut index = start + 2;
    while let Some(row) = lines.get(index).and_then(|line| table_row(line.trim())) {
        rows.push(row);
        index += 1;
    }
    Some((index, format_table(rows)))
}

fn format_table(rows: Vec<Vec<String>>) -> Vec<String> {
    use unicode_width::UnicodeWidthStr;
    let columns = rows.iter().map(Vec::len).max().unwrap_or_default();
    let mut widths = vec![3; columns];
    for row in &rows {
        for (column, cell) in row.iter().enumerate() {
            widths[column] = widths[column].max(inline_plain(cell).width());
        }
    }
    // Keep uneven source rows aligned without expanding a sparse table to an
    // unbounded rectangular allocation.
    let align =
        widths.iter().sum::<usize>() <= 200 && rows.len().saturating_mul(columns) <= 100_000;
    let mut output = Vec::new();
    for (index, row) in rows.into_iter().enumerate() {
        let mut line = String::from("|");
        let count = if align { columns } else { row.len() };
        for column in 0..count {
            let cell = row.get(column).map_or("", String::as_str);
            line.push(' ');
            line.push_str(&cell.replace('|', "\\|"));
            if align {
                line.extend(std::iter::repeat_n(
                    ' ',
                    widths[column].saturating_sub(inline_plain(cell).width()),
                ));
            }
            line.push_str(" |");
        }
        output.push(line);
        if index == 0 {
            output.push(format!(
                "| {} |",
                widths
                    .iter()
                    .map(|&width| "-".repeat(if align { width } else { 3 }))
                    .collect::<Vec<_>>()
                    .join(" | ")
            ));
        }
    }
    output
}

fn table_separator(line: &str) -> bool {
    table_row(line).is_some_and(|cells| {
        !cells.is_empty()
            && cells.iter().all(|cell| {
                let trimmed = cell.trim().trim_matches(':');
                trimmed.len() >= 3 && trimmed.chars().all(|character| character == '-')
            })
    })
}

fn task_item(item: &str) -> (&str, Option<bool>) {
    if item == "[ ]" {
        ("", Some(false))
    } else if item == "[x]" || item == "[X]" {
        ("", Some(true))
    } else if let Some(rest) = item.strip_prefix("[ ] ") {
        (rest, Some(false))
    } else if let Some(rest) = item
        .strip_prefix("[x] ")
        .or_else(|| item.strip_prefix("[X] "))
    {
        (rest, Some(true))
    } else {
        (item, None)
    }
}

pub(crate) fn list_item(line: &str) -> Option<&str> {
    let trimmed = line.trim_start();
    if let Some(rest) = ["- ", "+ ", "* ", "• ", "◦ ", "▪ "]
        .iter()
        .find_map(|marker| trimmed.strip_prefix(marker))
    {
        return Some(rest);
    }
    let digits = trimmed.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 {
        let rest = trimmed.get(digits..)?;
        let after_marker = [". ", ") "]
            .iter()
            .find_map(|marker| rest.strip_prefix(marker))?;
        return Some(after_marker);
    }
    None
}

fn title_metadata(text: &str) -> Option<(&'static str, &str)> {
    for (label, field) in [
        ("Credit", "credit"),
        ("Author", "author"),
        ("Source", "source"),
        ("Draft date", "draft_date"),
        ("Contact", "contact"),
    ] {
        let prefix = format!("**{label}:** ");
        if let Some(value) = text.strip_prefix(&prefix) {
            return Some((field, value));
        }
    }
    None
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

fn add(doc: &mut Document, kind: Element, text: String, style: TextStyle) -> Result<u64> {
    if doc.paragraphs.len() >= scrupulous_studio_doc::MAX_PARAGRAPHS {
        return Err(Error::Invalid(
            "Markdown contains more than 50,000 paragraphs".into(),
        ));
    }
    let id = doc.allocate_id()?;
    let mut paragraph = Paragraph::new(id, kind, text);
    if doc.kind.is_long_form() && kind == Element::Action {
        paragraph.definition = Some("Body Text".into());
    }
    paragraph.style = style;
    paragraph.style_override = style != TextStyle::default();
    doc.paragraphs.push(paragraph);
    Ok(id)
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

fn add_note(doc: &mut Document, paragraph: u64, text: String, resolved: bool) -> Result<()> {
    if doc.notes.len() >= scrupulous_studio_doc::MAX_PARAGRAPHS {
        return Err(Error::Invalid(
            "Markdown contains more than 50,000 notes".into(),
        ));
    }
    let id = doc.allocate_id()?;
    doc.notes.push(Note {
        id,
        paragraph,
        text,
        resolved,
    });
    Ok(())
}

fn attach_footnotes(
    doc: &mut Document,
    paragraph: u64,
    references: &[String],
    definitions: &HashMap<String, String>,
) -> Result<()> {
    // The model attaches a note to a paragraph ID. Repeated references to the same label
    // in one paragraph become one note, and the original inline positions are lost.
    let mut attached: Vec<String> = Vec::new();
    for label in references {
        if attached.contains(label) {
            continue;
        }
        attached.push(label.clone());
        if let Some(text) = definitions.get(label)
            && !text.trim().is_empty()
        {
            add_note(doc, paragraph, inline_plain(text), false)?;
        }
    }
    Ok(())
}

fn strip_footnote_references(
    text: &str,
    definitions: &HashMap<String, String>,
) -> (String, Vec<String>) {
    let mut out = String::with_capacity(text.len());
    let mut references = Vec::new();
    let mut cursor = 0;
    while let Some(relative_start) = text[cursor..].find("[^") {
        let start = cursor + relative_start;
        let marker_end = start + 2;
        let Some(relative_close) = text[marker_end..].find(']') else {
            break;
        };
        let close = marker_end + relative_close;
        let label = text[marker_end..close].trim();
        let escaped = text[..start]
            .chars()
            .rev()
            .take_while(|ch| *ch == '\\')
            .count()
            % 2
            == 1;
        let in_code = text[..start].matches('`').count() % 2 == 1;
        if !escaped && !in_code && definitions.contains_key(label) {
            out.push_str(&text[cursor..start]);
            if !references.iter().any(|reference| reference == label) {
                references.push(label.to_owned());
            }
            cursor = close + 1;
        } else {
            out.push_str(&text[cursor..marker_end]);
            cursor = marker_end;
        }
    }
    out.push_str(&text[cursor..]);
    (out, references)
}

fn is_task_note(note: &Note) -> bool {
    note.text.starts_with(MARKDOWN_TASK_NOTE_PREFIX)
}

fn task_list_prefix(doc: &Document, paragraph: &Paragraph) -> String {
    let checked = doc
        .notes
        .iter()
        .find(|note| note.paragraph == paragraph.id && is_task_note(note))
        .is_some_and(|note| note.resolved);
    if doc
        .notes
        .iter()
        .any(|note| note.paragraph == paragraph.id && is_task_note(note))
    {
        format!("- [{}] ", if checked { "x" } else { " " })
    } else {
        "- ".into()
    }
}

fn append_notes(doc: &Document, paragraph: &Paragraph, out: &mut String) {
    for note in doc
        .notes
        .iter()
        .filter(|note| note.paragraph == paragraph.id && !is_task_note(note))
    {
        crate::fountain::write_note(out, note);
        out.push('\n');
    }
}

fn write_boneyards(doc: &Document, after: Option<u64>, out: &mut String) {
    for comment in doc
        .fountain
        .boneyard
        .iter()
        .filter(|comment| comment.after == after)
    {
        crate::fountain::write_comment(out, comment);
        out.push('\n');
    }
}

fn write_markup_block(doc: &Document, paragraph: &Paragraph, out: &mut String) -> bool {
    if paragraph.has_markup_directive() {
        out.push_str(&paragraph.text);
    } else if let Some(level) = paragraph.markup_heading_level {
        let text = scrupulous_studio_doc::markup::heading(&paragraph.text)
            .map_or(paragraph.text.as_str(), |(_, title)| title);
        out.extend(std::iter::repeat_n('#', usize::from(level)));
        out.push(' ');
        out.push_str(text);
    } else if paragraph.markup_quote {
        for (index, line) in paragraph.text.lines().enumerate() {
            if index != 0 {
                out.push('\n');
            }
            out.push_str("> ");
            out.push_str(line);
        }
    } else if let Some(alignment) = paragraph
        .format_override
        .as_ref()
        .and_then(|format| format.alignment)
        .or((paragraph.kind == Element::Centered).then_some(TitleAlignment::Center))
    {
        match alignment {
            TitleAlignment::Center => {
                out.push_str("> ");
                out.push_str(&paragraph.text);
                out.push_str(" <");
            }
            TitleAlignment::Right => {
                out.push_str(&paragraph.text);
                out.push_str(" >");
            }
            _ => return false,
        }
    } else if paragraph.kind == Element::Synopsis {
        out.push_str("= ");
        out.push_str(&paragraph.text);
    } else if paragraph.text.starts_with('|') && paragraph.text.ends_with('|') {
        out.push_str(&paragraph.text);
        out.push('\n');
        return true;
    } else if paragraph.text.contains(" :: ") {
        out.push_str(&paragraph.text);
    } else if let Some(text) = list_item(&paragraph.text) {
        if paragraph.text.starts_with("- ") {
            out.push_str(&task_list_prefix(doc, paragraph));
        } else {
            out.push_str(&paragraph.text[..paragraph.text.len() - text.len()]);
        }
        out.push_str(text);
    } else {
        return false;
    }
    out.push_str("\n\n");
    true
}

fn is_scene_heading(text: &str) -> bool {
    let text = text.trim().to_ascii_uppercase();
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
    .any(|prefix| text.starts_with(prefix))
}

fn is_uppercase_cue(text: &str) -> bool {
    text.chars().any(char::is_alphabetic)
        && text
            .chars()
            .all(|c| !c.is_alphabetic() || !c.is_lowercase())
}

fn is_transition(text: &str) -> bool {
    let upper = text.trim().to_ascii_uppercase();
    upper.ends_with(" TO:")
        || matches!(
            upper.as_str(),
            "INTO:" | "FADE IN:" | "FADE OUT." | "FADE TO BLACK."
        )
}

fn markdown_dialogue_follows(blocks: &[Block], index: usize) -> bool {
    matches!(blocks.get(index), Some(Block::Quote(_)))
        || matches!(
            (blocks.get(index), blocks.get(index + 1)),
            (Some(Block::Paragraph(parenthetical)), Some(Block::Quote(_)))
                if is_markdown_parenthetical(parenthetical)
        )
}

fn is_markdown_parenthetical(text: &str) -> bool {
    let (text, style) = inline_styled(text);
    style.italic && inline_plain(&text).trim().starts_with('(')
}

fn inline_styled(text: &str) -> (String, TextStyle) {
    // Whole-block wrappers also inform screenplay element classification.
    let mut body = text.trim();
    let mut style = TextStyle::default();
    loop {
        let html = [("<u>", "</u>"), ("<s>", "</s>"), ("<del>", "</del>")]
            .into_iter()
            .find(|(open, close)| {
                body.starts_with(open)
                    && body.ends_with(close)
                    && body.find(close) == Some(body.len() - close.len())
            });
        if let Some((open, close)) = html {
            style.underline |= open == "<u>";
            style.strikethrough |= open != "<u>";
            body = &body[open.len()..body.len() - close.len()];
            continue;
        }
        let Some(pair) = scrupulous_studio_doc::emphasis::pairs(body)
            .into_iter()
            .find(|pair| pair.open.start == 0 && pair.close.end == body.len())
        else {
            break;
        };
        match &body[pair.open.clone()] {
            "**" | "__" => style.bold = true,
            "*" => style.italic = true,
            "_" => style.underline = true,
            "~~" => style.strikethrough = true,
            "+" => style.highlight = true,
            _ => break,
        }
        body = &body[pair.open.end..pair.close.start];
    }
    (inline_content(body, true), style)
}

fn inline_plain(text: &str) -> String {
    inline_content(text, false)
}

fn inline_content(text: &str, keep_emphasis: bool) -> String {
    let linked = if keep_emphasis {
        text.to_owned()
    } else {
        strip_links(text)
    };
    let mut protected = String::new();
    let mut code_spans = Vec::new();
    let mut i = 0;
    while i < linked.len() {
        if linked.as_bytes()[i] == b'`' {
            let ticks = linked[i..].bytes().take_while(|b| *b == b'`').count();
            let close_marker = "`".repeat(ticks);
            let start = i + ticks;
            if let Some(end_rel) = linked[start..].find(&close_marker) {
                let end = start + end_rel;
                let code = linked[start..end].trim().to_owned();
                let index = code_spans.len();
                code_spans.push(code);
                protected.push_str(&format!("\u{e000}{index}\u{e001}"));
                i = end + ticks;
                continue;
            }
        }
        let c = linked[i..].chars().next().unwrap_or_default();
        protected.push(c);
        i += c.len_utf8();
    }
    let mut out = if keep_emphasis {
        let mut bold_markers: Vec<_> = scrupulous_studio_doc::emphasis::pairs(&protected)
            .into_iter()
            .filter(|pair| &protected[pair.open.clone()] == "__")
            .flat_map(|pair| [pair.open, pair.close])
            .collect();
        bold_markers.sort_unstable_by_key(|range| range.start);
        for range in bold_markers.into_iter().rev() {
            protected.replace_range(range, "**");
        }
        let marked = protected
            .replace("<u>", "_")
            .replace("</u>", "_")
            .replace("<s>", "~~")
            .replace("</s>", "~~")
            .replace("<del>", "~~")
            .replace("</del>", "~~");
        unescape_punctuation(&marked, true)
    } else {
        unescape_punctuation(&crate::fountain::plain_text(&protected), false)
    };
    for (index, code) in code_spans.iter().enumerate() {
        let code = if keep_emphasis {
            crate::clipboard::literal_text(code)
        } else {
            code.clone()
        };
        out = out.replace(&format!("\u{e000}{index}\u{e001}"), &code);
    }
    decode_entities(&out)
}

fn unescape_punctuation(text: &str, keep_emphasis: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\'
            && chars.peek().is_some_and(|next| {
                next.is_ascii_punctuation()
                    && !(keep_emphasis && matches!(next, '*' | '_' | '~' | '+' | '|' | '\\'))
            })
        {
            if let Some(escaped) = chars.next() {
                out.push(escaped);
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn strip_links(text: &str) -> String {
    let mut output = String::new();
    let mut copied = 0;
    for link in scrupulous_studio_doc::markup::links(text) {
        let start = link.label.start - 1;
        let start = if start > copied && text.as_bytes()[start - 1] == b'!' {
            start - 1
        } else {
            start
        };
        output.push_str(&text[copied..start]);
        output.push_str(&text[link.label]);
        copied = link.destination.end + 1;
    }
    output.push_str(&text[copied..]);
    output
}

fn decode_entities(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find(';').filter(|end| *end <= 12) else {
            out.push('&');
            rest = after;
            continue;
        };
        let entity = &after[..end];
        let decoded = match entity {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            value if value.starts_with("#x") || value.starts_with("#X") => {
                u32::from_str_radix(&value[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            value if value.starts_with('#') => value[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        if let Some(c) = decoded {
            out.push(c);
            rest = &after[end + 1..];
        } else {
            out.push('&');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

fn styled_paragraph(
    doc: &Document,
    paragraph: &Paragraph,
    base: TextStyle,
    bold: bool,
    italic: bool,
    list_item: bool,
) -> String {
    if !scrupulous_studio_doc::markup::links(&paragraph.text).is_empty() {
        return paragraph.text.clone();
    }
    let mut skip = if list_item { 2 } else { 0 };
    let uppercase = doc.kind.is_novel() && doc.element_format_ref(paragraph).uppercase;
    let mut output = String::new();
    for (text, style) in crate::export_style_runs(doc, paragraph, base) {
        let end = skip.min(text.len());
        skip -= end;
        let text = &text[end..];
        let style = emphasized(style, bold, italic);
        for (index, line) in text.split('\n').enumerate() {
            if index > 0 {
                output.push('\n');
            }
            if uppercase {
                output.push_str(&styled_inline(&line.to_uppercase(), style));
            } else {
                output.push_str(&styled_inline(line, style));
            }
        }
    }
    output
}

fn styled_inline(text: &str, style: TextStyle) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return escape_inline(text);
    }
    let start = text.len() - text.trim_start().len();
    let end = start + trimmed.len();
    let mut body = escape_inline(trimmed);
    if style.bold && style.italic {
        body = format!("***{body}***");
    } else if style.bold {
        body = format!("**{body}**");
    } else if style.italic {
        body = format!("*{body}*");
    }
    if style.strikethrough {
        body = format!("~~{body}~~");
    }
    if style.underline {
        body = format!("_{body}_");
    }
    if style.highlight {
        body = format!("+{body}+");
    }
    format!(
        "{}{body}{}",
        escape_inline(&text[..start]),
        escape_inline(&text[end..])
    )
}

fn emphasized(style: TextStyle, bold: bool, italic: bool) -> TextStyle {
    TextStyle {
        bold: bold || style.bold,
        italic: italic || style.italic,
        underline: style.underline,
        strikethrough: style.strikethrough,
        highlight: style.highlight,
    }
}

fn escape_inline(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(
            c,
            '\\' | '`'
                | '*'
                | '_'
                | '{'
                | '}'
                | '['
                | ']'
                | '<'
                | '>'
                | '('
                | ')'
                | '#'
                | '+'
                | '~'
                | '-'
                | '.'
                | '!'
                | '|'
        ) {
            out.push('\\');
        }
        if c == '\n' {
            out.push_str("  \n");
        } else {
            out.push(c);
        }
    }
    out
}
