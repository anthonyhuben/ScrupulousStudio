//! Plain and formatted screenplay and novel text adapters.
use crate::Result;
use scrupulous_studio_doc::{Document, Element, Id, Paragraph};
use scrupulous_studio_layout::{paginate, wrap};
use std::collections::BTreeSet;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Standard screenplay formatting indents in monospace columns (from left margin).
pub const COL_SCENE_HEADING: usize = 0;
pub const COL_ACTION: usize = 0;
pub const COL_CHARACTER: usize = 22;
pub const COL_PARENTHETICAL: usize = 16;
pub const COL_DIALOGUE: usize = 10;
pub const COL_TRANSITION: usize = 45;

const MAX_ACTION_WIDTH: usize = 60;
const MAX_DIALOGUE_WIDTH: usize = 35;
const MAX_PARENTHETICAL_WIDTH: usize = 25;

pub fn write_formatted(doc: &Document) -> String {
    let projected = crate::project_export_emphasis(doc);
    let doc = projected.as_ref();
    if doc.kind.is_academic_writing() {
        return write_academic_formatted(doc);
    }
    if doc.kind.is_novel() {
        return write_novel_formatted(doc);
    }
    let mut out = String::new();

    if doc.include_title_page && !doc.title_page.title.trim().is_empty() {
        write_screenplay_title_page(doc, &mut out);
    }

    let scene_numbers = doc.scene_numbers();
    let mut wrote_paragraph = false;
    for p in &doc.paragraphs {
        if !p.kind.is_printed() {
            continue;
        }
        if wrote_paragraph && !out.ends_with("\n\n") {
            out.push('\n');
        }

        match p.kind {
            Element::SceneHeading => {
                let mut text = p.text.to_uppercase();
                if doc.show_scene_numbers
                    && let Some(number) =
                        scene_numbers.get(&p.id).filter(|number| !number.is_empty())
                {
                    let width = UnicodeWidthStr::width(text.as_str());
                    let number_width = UnicodeWidthStr::width(number.as_str());
                    if width + number_width < 60 {
                        text.push_str(&" ".repeat(60 - width - number_width));
                    } else {
                        text.push(' ');
                    }
                    text.push_str(number);
                }
                out.push_str(&indent(&text, COL_SCENE_HEADING));
                out.push('\n');
            }
            Element::Action | Element::General => {
                let wrapped = wrap_text(&p.text, MAX_ACTION_WIDTH);
                out.push_str(&indent(&wrapped, COL_ACTION));
                out.push('\n');
            }
            Element::Character => {
                let name = p.text.to_uppercase();
                out.push_str(&indent(&name, COL_CHARACTER));
                out.push('\n');
            }
            Element::Parenthetical => {
                let raw = p.text.trim();
                let text = if raw.starts_with('(') && raw.ends_with(')') {
                    raw.to_string()
                } else {
                    format!("({raw})")
                };
                let wrapped = wrap_text(&text, MAX_PARENTHETICAL_WIDTH);
                out.push_str(&indent(&wrapped, COL_PARENTHETICAL));
                out.push('\n');
            }
            Element::Dialogue => {
                let wrapped = wrap_text(&p.text, MAX_DIALOGUE_WIDTH);
                out.push_str(&indent(&wrapped, COL_DIALOGUE));
                out.push('\n');
            }
            Element::Transition => {
                let text = p.text.to_uppercase();
                out.push_str(&indent(&text, COL_TRANSITION));
                out.push('\n');
            }
            Element::Shot => {
                let text = p.text.to_uppercase();
                out.push_str(&indent(&text, COL_SCENE_HEADING));
                out.push('\n');
            }
            Element::Centered => {
                out.push_str(&center(&p.text, MAX_ACTION_WIDTH));
                out.push('\n');
            }
            Element::Lyrics => {
                let wrapped = wrap_text(&format!("~ {}", p.text), MAX_DIALOGUE_WIDTH);
                out.push_str(&indent(&wrapped, COL_DIALOGUE));
                out.push('\n');
            }
            Element::Section | Element::Synopsis => {
                let wrapped = wrap_text(&p.text, MAX_ACTION_WIDTH);
                out.push_str(&indent(&wrapped, COL_ACTION));
                out.push('\n');
            }
            Element::PageBreak => {
                out.push_str("\n================ PAGE BREAK ================\n\n");
            }
        }
        wrote_paragraph = true;
    }

    out
}

/// Exports the screenplay as text positioned on the same page grid used by print layout.
/// Pages are separated by form feeds so plain-text viewers can preserve page boundaries.
pub fn write_page_layout(doc: &Document) -> String {
    if doc.kind.is_academic_writing() {
        return write_academic_formatted(doc);
    }
    if doc.kind.is_novel() {
        return write_novel_formatted(doc);
    }

    let mut out = String::new();
    let has_title = doc.include_title_page && !doc.title_page.title.trim().is_empty();
    if has_title {
        write_screenplay_title_page(doc, &mut out);
    }

    let layout = paginate(doc);
    // The paginator reports positions in points. Text export turns those into a grid using
    // the first printed glyph as column zero, preserving relative screenplay indents.
    let first_x = layout
        .pages
        .iter()
        .flat_map(|page| &page.lines)
        .filter(|line| !line.text.trim().is_empty())
        .map(|line| line.x)
        .fold(f32::INFINITY, f32::min);
    for (page_index, page) in layout.pages.iter().enumerate() {
        if page_index > 0 || has_title {
            out.push('\u{000c}');
            out.push('\n');
        }
        let mut rows: Vec<Vec<String>> = Vec::new();
        for line in &page.lines {
            if line.text.trim().is_empty() || !line.y.is_finite() || !line.x.is_finite() {
                continue;
            }
            let row_index = ((line.y - 72.0) / 12.0).round().max(0.0) as usize;
            let column = ((line.x - first_x).max(0.0) / 7.2).round() as usize;
            if row_index > 500 || column > 500 {
                continue;
            }
            if rows.len() <= row_index {
                rows.resize_with(row_index + 1, Vec::new);
            }
            let row = &mut rows[row_index];
            let mut at = column;
            for grapheme in line.text.graphemes(true) {
                let width = UnicodeWidthStr::width(grapheme).max(1);
                if row.len() < at + width {
                    row.resize(at + width, String::new());
                }
                row[at] = grapheme.to_owned();
                for cell in row.iter_mut().take(at + width).skip(at + 1) {
                    cell.clear();
                }
                at += width;
            }
        }
        let first_row = rows
            .iter()
            .position(|row| row.iter().any(|cell| !cell.is_empty()))
            .unwrap_or(rows.len());
        for row in rows.iter().skip(first_row) {
            for cell in row {
                out.push_str(cell);
            }
            out.push('\n');
        }
    }
    out
}

fn write_screenplay_title_page(doc: &Document, out: &mut String) {
    out.push_str(&center(&doc.title_page.title.to_uppercase(), 60));
    out.push('\n');
    let credit = doc.title_page.credit.trim();
    let author = doc.title_page.author.trim();
    let show_credit =
        !credit.is_empty() && (!author.is_empty() || !credit.eq_ignore_ascii_case("written by"));
    for value in [
        show_credit.then_some(credit),
        (!author.is_empty()).then_some(author),
    ]
    .into_iter()
    .flatten()
    {
        if !value.is_empty() {
            out.push_str(&center(value, 60));
            out.push('\n');
        }
    }
    for value in [
        doc.title_page.source.trim(),
        doc.title_page.draft_date.trim(),
    ] {
        if !value.is_empty() {
            out.push_str(&center(value, 60));
            out.push('\n');
        }
    }
    if !doc.title_page.contact.trim().is_empty() {
        out.push_str(&doc.title_page.contact);
        out.push('\n');
    }
    out.push_str("\n\n\n\n");
}

pub fn write_unformatted(doc: &Document) -> String {
    let projected = crate::project_export_emphasis(doc);
    let doc = projected.as_ref();
    if doc.kind.is_long_form() {
        return write_novel_unformatted(doc);
    }
    let mut out = String::new();
    if doc.include_title_page && !doc.title_page.title.trim().is_empty() {
        write_unformatted_title_page(doc, &mut out);
        out.push_str("\n\n");
    }
    let scene_numbers = doc.scene_numbers();
    for (i, p) in doc.paragraphs.iter().enumerate() {
        if !p.kind.is_printed() {
            continue;
        }
        if i > 0 {
            out.push('\n');
            out.push('\n');
        }
        match p.kind {
            Element::SceneHeading | Element::Transition | Element::Shot => {
                if p.kind == Element::SceneHeading
                    && doc.show_scene_numbers
                    && let Some(number) =
                        scene_numbers.get(&p.id).filter(|number| !number.is_empty())
                {
                    out.push_str(number);
                    out.push_str(". ");
                }
                out.push_str(&p.text.to_uppercase());
            }
            Element::Character => {
                out.push_str(&p.text.to_uppercase());
            }
            Element::Parenthetical => {
                let raw = p.text.trim();
                if raw.starts_with('(') && raw.ends_with(')') {
                    out.push_str(raw);
                } else {
                    out.push('(');
                    out.push_str(raw);
                    out.push(')');
                }
            }
            Element::PageBreak => {
                out.push_str("=== PAGE BREAK ===");
            }
            _ => {
                out.push_str(&p.text);
            }
        }
    }
    out
}

fn write_novel_formatted(doc: &Document) -> String {
    const WIDTH: usize = 60;
    let mut out = String::new();
    if doc.include_title_page && !doc.title_page.title.trim().is_empty() {
        out.push_str(&center(&doc.title_page.title, WIDTH));
        out.push_str("\n\n");
        for value in [
            doc.title_page.credit.as_str(),
            doc.title_page.author.as_str(),
            doc.title_page.source.as_str(),
            doc.title_page.draft_date.as_str(),
        ] {
            if !value.trim().is_empty() {
                out.push_str(&center(value, WIDTH));
                out.push_str("\n\n");
            }
        }
        if !doc.title_page.contact.trim().is_empty() {
            out.push_str(&doc.title_page.contact);
            out.push_str("\n");
        }
        out.push_str("\n\n\n\n");
    }

    for (index, paragraph) in doc.paragraphs.iter().enumerate() {
        if paragraph.kind == Element::PageBreak {
            out.push_str("\n================ PAGE BREAK ================\n\n");
            continue;
        }
        if !paragraph.kind.is_printed() {
            continue;
        }
        if index > 0 && !out.ends_with("\n\n") {
            out.push('\n');
        }
        let name = doc.element_name(paragraph);
        let text = doc.paragraph_text(paragraph);
        let wrapped = match name {
            "Chapter Title" | "Part Heading" | "Chapter Subtitle" | "Scene Break" => {
                center(&text, WIDTH)
            }
            "Poetry / Verse" => text
                .lines()
                .map(|line| indent(line, 8))
                .collect::<Vec<_>>()
                .join("\n"),
            "Block Quote" => indent(&wrap_text(&text, WIDTH - 10), 5),
            "Body Text" => indent_first_line(&wrap_text(&text, WIDTH - 5), 5),
            _ => wrap_text(&text, WIDTH),
        };
        out.push_str(&wrapped);
        out.push_str("\n\n");
    }
    out
}

fn write_novel_unformatted(doc: &Document) -> String {
    let mut out = String::new();
    let mut wrote_block = false;
    if doc.include_title_page && !doc.title_page.title.trim().is_empty() {
        write_unformatted_title_page(doc, &mut out);
        wrote_block = true;
    }
    for paragraph in &doc.paragraphs {
        if paragraph.kind == Element::PageBreak {
            if wrote_block {
                out.push_str("\n\n");
            }
            out.push_str("=== PAGE BREAK ===");
            wrote_block = true;
        } else if !paragraph.kind.is_printed() {
            continue;
        } else {
            if wrote_block {
                out.push_str("\n\n");
            }
            out.push_str(&doc.paragraph_text(paragraph));
            wrote_block = true;
        }
    }
    out
}

fn write_academic_formatted(doc: &Document) -> String {
    const WIDTH: usize = 60;
    let mut out = String::new();
    let mut wrote_paragraph = false;
    for paragraph in &doc.paragraphs {
        if paragraph.kind == Element::PageBreak {
            out.push_str("\n================ PAGE BREAK ================\n\n");
            wrote_paragraph = false;
            continue;
        }
        if !paragraph.kind.is_printed() {
            continue;
        }
        if wrote_paragraph && !out.ends_with("\n\n") {
            out.push('\n');
        }
        let name = doc.element_name(paragraph);
        let text = doc.paragraph_text(paragraph);
        let formatted = match name {
            "Paper Title" | "Works Cited Heading" | "Notes Heading" => center(&text, WIDTH),
            "First Paragraph" | "Body Text" | "Notes Entry" => {
                indent_first_line(&wrap_text(&text, WIDTH - 5), 5)
            }
            "Block Quote" => indent(&wrap_text(&text, WIDTH - 10), 10),
            "Works Cited Entry" => {
                let wrapped = wrap_text(&text, WIDTH - 5);
                let mut lines = wrapped.lines().map(str::to_owned);
                let first = lines.next().unwrap_or_default();
                std::iter::once(first)
                    .chain(lines.map(|line| format!("     {line}")))
                    .collect::<Vec<_>>()
                    .join("\n")
            }
            _ => wrap_text(&text, WIDTH),
        };
        out.push_str(&formatted);
        out.push_str("\n\n");
        wrote_paragraph = true;
    }
    out
}

fn write_unformatted_title_page(doc: &Document, out: &mut String) {
    out.push_str(doc.title_page.title.trim());
    let credit = doc.title_page.credit.trim();
    let author = doc.title_page.author.trim();
    let show_credit =
        !credit.is_empty() && (!author.is_empty() || !credit.eq_ignore_ascii_case("written by"));
    for value in [
        show_credit.then_some(credit),
        (!author.is_empty()).then_some(author),
        Some(doc.title_page.source.trim()),
        Some(doc.title_page.draft_date.trim()),
        Some(doc.title_page.contact.trim()),
    ] {
        let Some(value) = value else {
            continue;
        };
        if !value.is_empty() {
            out.push('\n');
            out.push_str(value);
        }
    }
}

fn indent_first_line(text: &str, columns: usize) -> String {
    let mut lines = text.lines();
    let Some(first) = lines.next() else {
        return String::new();
    };
    let mut out = " ".repeat(columns);
    out.push_str(first);
    for line in lines {
        out.push('\n');
        out.push_str(line);
    }
    out
}

pub fn read_formatted(text: &str) -> Result<Document> {
    let mut doc = Document::default();
    doc.paragraphs.clear();

    let mut current_kind = Element::Action;
    let mut current_lines: Vec<String> = Vec::new();

    let flush = |doc: &mut Document, kind: Element, lines: &mut Vec<String>| -> Result<()> {
        if lines.is_empty() {
            return Ok(());
        }
        let text = lines.join(match kind {
            Element::Action | Element::Dialogue => " ",
            _ => "\n",
        });
        lines.clear();
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return Ok(());
        }
        let mut p = Paragraph::new(doc.allocate_id()?, kind, trimmed);
        if kind == Element::SceneHeading {
            p.style.bold = true;
        }
        doc.paragraphs.push(p);
        Ok(())
    };

    let text = extract_screenplay_front_matter(&mut doc, normalize_plain_text(text));
    let text = join_split_scene_heading_lines(&text);
    let indentation_offset = infer_formatted_indentation_offset(&text);
    let text = text.replace('\u{000c}', "\n=== PAGE BREAK ===\n");
    for raw_line in text.lines() {
        if is_page_break_marker(raw_line.trim()) {
            flush(&mut doc, current_kind, &mut current_lines)?;
            current_kind = Element::Action;
            let id = doc.allocate_id()?;
            doc.paragraphs
                .push(Paragraph::new(id, Element::PageBreak, ""));
            continue;
        }
        let trimmed = raw_line.trim_end();
        if trimmed.is_empty() {
            flush(&mut doc, current_kind, &mut current_lines)?;
            current_kind = Element::Action;
            continue;
        }

        // Count leading spaces
        let leading_spaces = visual_indentation(raw_line).saturating_sub(indentation_offset);
        let content = raw_line.trim();

        // Classify kind by indentation column
        // Indentation is the primary signal in formatted text; phrase patterns break ties
        // for unindented scene headings and transitions copied from nonstandard templates.
        let line_kind = if leading_spaces <= 2 && is_scene_heading(content) {
            Element::SceneHeading
        } else if is_screenplay_section_heading(content) {
            Element::Centered
        } else if leading_spaces >= 35 || is_transition(content) {
            Element::Transition
        } else if leading_spaces >= 13 && content.starts_with('(') {
            Element::Parenthetical
        } else if leading_spaces >= 18 {
            Element::Character
        } else if leading_spaces >= 7 {
            Element::Dialogue
        } else if is_scene_heading(content) {
            Element::SceneHeading
        } else {
            Element::Action
        };

        if line_kind == current_kind
            && !current_lines.is_empty()
            && line_kind != Element::SceneHeading
        {
            current_lines.push(content.to_string());
        } else {
            flush(&mut doc, current_kind, &mut current_lines)?;
            current_kind = line_kind;
            current_lines.push(content.to_string());
        }
    }

    flush(&mut doc, current_kind, &mut current_lines)?;

    if doc.paragraphs.is_empty() {
        let id = doc.allocate_id()?;
        doc.paragraphs.push(Paragraph::new(id, Element::Action, ""));
    }

    classify_imported_screenplay(&mut doc);
    Ok(doc)
}

pub fn read_unformatted(text: &str) -> Result<Document> {
    let mut doc = Document::default();
    doc.paragraphs.clear();

    let mut prev_was_character = false;
    let mut prev_was_parenthetical = false;

    fn push_p(doc: &mut Document, kind: Element, text: impl Into<String>) -> Result<()> {
        let id = doc.allocate_id()?;
        let mut p = Paragraph::new(id, kind, text);
        if kind == Element::SceneHeading {
            p.style.bold = true;
        }
        doc.paragraphs.push(p);
        Ok(())
    }

    let text = extract_screenplay_front_matter(&mut doc, normalize_plain_text(text));
    let text = text.replace('\u{000c}', "\n\n=== PAGE BREAK ===\n\n");
    if looks_like_unformatted_screenplay(&text) {
        let mut screenplay = read_unformatted_screenplay_lines(&text)?;
        screenplay.title_page = doc.title_page;
        screenplay.include_title_page = doc.include_title_page;
        return Ok(screenplay);
    }
    for block in text.split("\n\n") {
        let trimmed = block.trim();
        if trimmed.is_empty() {
            continue;
        }

        if is_page_break_marker(trimmed) {
            push_p(&mut doc, Element::PageBreak, "")?;
            prev_was_character = false;
            prev_was_parenthetical = false;
            continue;
        }

        let lines: Vec<&str> = trimmed
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if lines.is_empty() {
            continue;
        }

        let first = lines[0];
        // Without columns, paragraph order is the main clue: a normal-case block after a cue
        // or parenthetical is dialogue. A capitalization-only line stays Action until the
        // document-level pass finds a plausible speech turn after it.
        if is_scene_heading(first) {
            push_p(&mut doc, Element::SceneHeading, first.to_uppercase())?;
            prev_was_character = false;
            prev_was_parenthetical = false;
            // Any remaining lines in block become action
            if lines.len() > 1 {
                let action_text = lines[1..].join(" ");
                push_p(&mut doc, Element::Action, action_text)?;
            }
        } else if (prev_was_character || prev_was_parenthetical)
            && !is_all_caps(first)
            && !is_explicit_character_cue(first)
        {
            // Dialogue following character or parenthetical
            let diag = lines.join(" ");
            push_p(&mut doc, Element::Dialogue, diag)?;
            prev_was_character = false;
            prev_was_parenthetical = false;
        } else if (is_explicit_character_cue(first)
            || (is_character_cue_candidate(first)
                && (lines.get(1).is_some_and(|line| is_plausible_dialogue(line))
                    || lines.get(1).is_some_and(|line| {
                        is_standalone_parenthetical(line)
                            && lines
                                .get(2)
                                .is_some_and(|speech| is_plausible_dialogue(speech))
                    }))))
            && first.chars().count() < 40
            && !first.ends_with('.')
            && (!first.ends_with(':') || is_explicit_character_cue(first))
        {
            // Likely character cue
            push_p(&mut doc, Element::Character, first.to_uppercase())?;
            prev_was_character = true;
            prev_was_parenthetical = false;
            if lines.len() > 1 {
                let next = lines[1];
                if next.starts_with('(') && next.ends_with(')') {
                    push_p(&mut doc, Element::Parenthetical, next)?;
                    if lines.len() > 2 {
                        let diag = lines[2..].join(" ");
                        push_p(&mut doc, Element::Dialogue, diag)?;
                    }
                } else {
                    let diag = lines[1..].join(" ");
                    push_p(&mut doc, Element::Dialogue, diag)?;
                }
                prev_was_character = false;
            }
        } else if first.starts_with('(') && first.ends_with(')') && prev_was_character {
            push_p(&mut doc, Element::Parenthetical, first)?;
            prev_was_character = false;
            prev_was_parenthetical = true;
            if lines.len() > 1 {
                let diag = lines[1..].join(" ");
                push_p(&mut doc, Element::Dialogue, diag)?;
                prev_was_parenthetical = false;
            }
        } else if is_transition(first) {
            push_p(&mut doc, Element::Transition, first.to_uppercase())?;
            prev_was_character = false;
            prev_was_parenthetical = false;
        } else {
            // Action
            let action = lines.join(" ");
            push_p(&mut doc, Element::Action, action)?;
            prev_was_character = false;
            prev_was_parenthetical = false;
        }
    }

    if doc.paragraphs.is_empty() {
        push_p(&mut doc, Element::Action, "")?;
    }

    classify_imported_screenplay(&mut doc);
    Ok(doc)
}

pub(crate) fn looks_like_unformatted_screenplay(text: &str) -> bool {
    let lines = text.lines().map(str::trim).collect::<Vec<_>>();
    if lines.iter().any(|line| is_screenplay_scene_heading(line)) {
        return true;
    }
    lines.iter().enumerate().any(|(index, line)| {
        (is_character_cue_candidate(line) || is_explicit_character_cue(line))
            && following_speech_line(&lines, index)
    })
}

fn following_speech_line(lines: &[&str], cue_index: usize) -> bool {
    let mut index = cue_index + 1;
    while index < lines.len() && lines[index].is_empty() {
        index += 1;
    }
    if index < lines.len() && is_standalone_parenthetical(lines[index]) {
        index += 1;
        while index < lines.len() && lines[index].is_empty() {
            index += 1;
        }
    }
    lines
        .get(index)
        .is_some_and(|line| is_plausible_dialogue(line))
}

fn read_unformatted_screenplay_lines(text: &str) -> Result<Document> {
    let mut doc = Document::default();
    doc.paragraphs.clear();
    let mut current_kind = Element::Action;
    let mut current_lines = Vec::new();
    let mut awaiting_dialogue = false;
    let mut dialogue_run = false;

    fn flush(doc: &mut Document, kind: Element, lines: &mut Vec<String>) -> Result<()> {
        if lines.is_empty() {
            return Ok(());
        }
        let text = lines.join(if matches!(kind, Element::Action | Element::Dialogue) {
            " "
        } else {
            "\n"
        });
        lines.clear();
        let id = doc.allocate_id()?;
        let mut paragraph = Paragraph::new(id, kind, text.trim());
        if kind == Element::SceneHeading {
            paragraph.style.bold = true;
        }
        doc.paragraphs.push(paragraph);
        Ok(())
    }

    fn push(doc: &mut Document, kind: Element, text: &str) -> Result<()> {
        let id = doc.allocate_id()?;
        let mut paragraph = Paragraph::new(id, kind, text.trim());
        if kind == Element::SceneHeading {
            paragraph.style.bold = true;
        }
        doc.paragraphs.push(paragraph);
        Ok(())
    }

    let joined_scene_lines = join_split_scene_heading_lines(text);
    let lines = joined_scene_lines.lines().collect::<Vec<_>>();
    for (index, raw_line) in lines.iter().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() {
            flush(&mut doc, current_kind, &mut current_lines)?;
            dialogue_run = false;
            continue;
        }
        if is_page_break_marker(line) {
            flush(&mut doc, current_kind, &mut current_lines)?;
            push(&mut doc, Element::PageBreak, "")?;
            awaiting_dialogue = false;
            dialogue_run = false;
            continue;
        }
        if is_screenplay_scene_heading(line) {
            flush(&mut doc, current_kind, &mut current_lines)?;
            push(&mut doc, Element::SceneHeading, &line.to_uppercase())?;
            awaiting_dialogue = false;
            dialogue_run = false;
            continue;
        }
        if is_screenplay_transition(line) {
            flush(&mut doc, current_kind, &mut current_lines)?;
            push(&mut doc, Element::Transition, &line.to_uppercase())?;
            awaiting_dialogue = false;
            dialogue_run = false;
            continue;
        }
        if is_screenplay_shot(line) {
            flush(&mut doc, current_kind, &mut current_lines)?;
            push(&mut doc, Element::Shot, line)?;
            awaiting_dialogue = false;
            dialogue_run = false;
            continue;
        }
        if is_screenplay_section_heading(line) {
            flush(&mut doc, current_kind, &mut current_lines)?;
            push(&mut doc, Element::Centered, line)?;
            awaiting_dialogue = false;
            dialogue_run = false;
            continue;
        }
        if (is_character_cue_candidate(line) || is_explicit_character_cue(line))
            && following_speech_line(&lines, index)
        {
            flush(&mut doc, current_kind, &mut current_lines)?;
            push(&mut doc, Element::Character, &line.to_uppercase())?;
            awaiting_dialogue = true;
            dialogue_run = false;
            continue;
        }
        if is_standalone_parenthetical(line) && (awaiting_dialogue || dialogue_run) {
            flush(&mut doc, current_kind, &mut current_lines)?;
            push(&mut doc, Element::Parenthetical, line)?;
            awaiting_dialogue = true;
            dialogue_run = false;
            continue;
        }
        if awaiting_dialogue || dialogue_run {
            if current_kind != Element::Dialogue {
                flush(&mut doc, current_kind, &mut current_lines)?;
                current_kind = Element::Dialogue;
            }
            current_lines.push(line.to_owned());
            awaiting_dialogue = false;
            dialogue_run = true;
        } else {
            if current_kind != Element::Action {
                flush(&mut doc, current_kind, &mut current_lines)?;
                current_kind = Element::Action;
            }
            current_lines.push(line.to_owned());
        }
    }
    flush(&mut doc, current_kind, &mut current_lines)?;
    if doc.paragraphs.is_empty() {
        let id = doc.allocate_id()?;
        doc.paragraphs.push(Paragraph::new(id, Element::Action, ""));
    }
    classify_imported_screenplay(&mut doc);
    Ok(doc)
}

fn join_split_scene_heading_lines(text: &str) -> String {
    let lines = text.lines().collect::<Vec<_>>();
    let mut joined = Vec::with_capacity(lines.len());
    let mut index = 0;
    while index < lines.len() {
        let current = lines[index].trim();
        if is_bare_screenplay_scene_prefix(current)
            && let Some(next) = lines.get(index + 1).map(|line| line.trim())
            && !next.is_empty()
            && is_all_caps(next)
            && !is_screenplay_section_heading(next)
        {
            joined.push(format!("{current} {next}"));
            index += 2;
        } else {
            joined.push(lines[index].to_owned());
            index += 1;
        }
    }
    joined.join("\n")
}

fn is_bare_screenplay_scene_prefix(text: &str) -> bool {
    matches!(
        text.trim().to_uppercase().as_str(),
        "INT." | "EXT." | "EST." | "INT./EXT." | "EXT./INT." | "INT/EXT." | "EXT/INT." | "I/E."
    )
}

/// Reclassifies generic paragraphs when their surrounding structure strongly suggests a
/// screenplay. Existing semantic paragraph types from format styles and explicit markup win.
/// This is shared by text, Markdown, DOCX, ODT, and RTF imports after their native readers run.
pub(crate) fn classify_imported_screenplay(doc: &mut Document) {
    classify_imported_screenplay_preserving(doc, &BTreeSet::new());
}

pub(crate) fn classify_imported_screenplay_preserving(doc: &mut Document, explicit: &BTreeSet<Id>) {
    if doc.kind.is_long_form() || doc.paragraphs.is_empty() {
        return;
    }

    let count = doc.paragraphs.len();
    let mut scenes = vec![false; count];
    let mut transitions = vec![false; count];
    let mut shots = vec![false; count];
    let mut centered = vec![false; count];
    let mut cues = vec![false; count];
    let mut cue_parentheticals = vec![false; count];

    for (index, paragraph) in doc.paragraphs.iter().enumerate() {
        let generic = matches!(paragraph.kind, Element::Action | Element::General)
            && !explicit.contains(&paragraph.id);
        let text = paragraph.text.trim();
        if generic {
            scenes[index] = is_screenplay_scene_heading(text);
            transitions[index] = is_screenplay_transition(text);
            shots[index] = is_screenplay_shot(text);
            centered[index] = is_act_or_end_marker(text);
        }
        if paragraph.kind == Element::Character {
            cues[index] = true;
        } else if (generic || paragraph.kind == Element::Centered)
            && !explicit.contains(&paragraph.id)
            && is_character_cue_candidate(text)
        {
            if let Some((dialogue, parenthetical_index)) = following_dialogue(doc, index)
                && !explicit.contains(&doc.paragraphs[dialogue].id)
            {
                cues[index] = true;
                if let Some(parenthetical_index) = parenthetical_index {
                    cue_parentheticals[parenthetical_index] = true;
                }
            }
        }
    }

    let scene_count = scenes.iter().filter(|candidate| **candidate).count();
    let cue_count = cues.iter().filter(|candidate| **candidate).count();
    let transition_count = transitions.iter().filter(|candidate| **candidate).count();
    let shot_count = shots.iter().filter(|candidate| **candidate).count();
    let has_screenplay_structure =
        scene_count > 0 || cue_count > 0 || transition_count > 0 || shot_count >= 2;
    if !has_screenplay_structure {
        return;
    }

    // A scene slugline, a speaker followed by speech, and known transition / shot syntax are
    // independent evidence. Keep surrounding prose as Action unless it participates in one of
    // those structures.
    for index in 0..count {
        if explicit.contains(&doc.paragraphs[index].id) {
            continue;
        }
        if doc.paragraphs[index].kind == Element::Action
            || doc.paragraphs[index].kind == Element::General
            || (doc.paragraphs[index].kind == Element::Centered
                && (cues[index] || cue_parentheticals[index]))
        {
            let kind = if scenes[index] {
                Some(Element::SceneHeading)
            } else if transitions[index] {
                Some(Element::Transition)
            } else if shots[index] {
                Some(Element::Shot)
            } else if centered[index] {
                Some(Element::Centered)
            } else if cues[index] {
                Some(Element::Character)
            } else if cue_parentheticals[index] {
                Some(Element::Parenthetical)
            } else {
                None
            };
            if let Some(kind) = kind {
                let paragraph = &mut doc.paragraphs[index];
                paragraph.kind = kind;
                if kind == Element::SceneHeading {
                    paragraph.style.bold = true;
                    for range in &mut paragraph.style_ranges {
                        range.style.bold = true;
                    }
                    paragraph.style_override = true;
                }
            }
        }
    }

    // A cue or direction introduces one following speech paragraph. Readers that already
    // preserved Dialogue continue to do so; generic prose after it remains Action.
    for index in 0..count {
        if !cues[index] && doc.paragraphs[index].kind != Element::Character {
            continue;
        }
        let Some((dialogue_index, _)) = following_dialogue(doc, index) else {
            continue;
        };
        if matches!(
            doc.paragraphs[dialogue_index].kind,
            Element::Action | Element::General
        ) && !explicit.contains(&doc.paragraphs[dialogue_index].id)
        {
            doc.paragraphs[dialogue_index].kind = Element::Dialogue;
        }
    }

    // Parentheticals can also be inferred after a typed speaker or within a typed dialogue run.
    for index in 0..count {
        if !matches!(
            doc.paragraphs[index].kind,
            Element::Character | Element::Dialogue | Element::Parenthetical
        ) {
            continue;
        }
        let next = index + 1;
        if next < count
            && !explicit.contains(&doc.paragraphs[next].id)
            && matches!(
                doc.paragraphs[next].kind,
                Element::Action | Element::General
            )
            && is_standalone_parenthetical(doc.paragraphs[next].text.trim())
        {
            doc.paragraphs[next].kind = Element::Parenthetical;
            if next + 1 < count
                && !explicit.contains(&doc.paragraphs[next + 1].id)
                && matches!(
                    doc.paragraphs[next + 1].kind,
                    Element::Action | Element::General
                )
                && is_plausible_dialogue(&doc.paragraphs[next + 1].text)
            {
                doc.paragraphs[next + 1].kind = Element::Dialogue;
            }
        }
    }
}

fn following_dialogue(doc: &Document, cue_index: usize) -> Option<(usize, Option<usize>)> {
    let mut index = cue_index + 1;
    while index < doc.paragraphs.len() && doc.paragraphs[index].text.trim().is_empty() {
        if doc.paragraphs[index].kind == Element::PageBreak {
            return None;
        }
        index += 1;
    }
    let mut parenthetical = None;
    if index < doc.paragraphs.len()
        && (doc.paragraphs[index].kind == Element::Parenthetical
            || is_standalone_parenthetical(doc.paragraphs[index].text.trim()))
    {
        parenthetical = Some(index);
        index += 1;
    }
    while index < doc.paragraphs.len() && doc.paragraphs[index].text.trim().is_empty() {
        if doc.paragraphs[index].kind == Element::PageBreak {
            return None;
        }
        index += 1;
    }
    let paragraph = doc.paragraphs.get(index)?;
    if paragraph.kind == Element::Dialogue
        || (matches!(paragraph.kind, Element::Action | Element::General)
            && is_plausible_dialogue(&paragraph.text)
            && !is_screenplay_scene_heading(&paragraph.text)
            && !is_screenplay_transition(&paragraph.text))
    {
        Some((index, parenthetical))
    } else {
        None
    }
}

fn is_character_cue_candidate(text: &str) -> bool {
    let text = text.trim().trim_end_matches(['*', ' ']).trim();
    if text.is_empty()
        || text.chars().count() > 42
        || is_screenplay_scene_heading(text)
        || is_screenplay_section_heading(text)
    {
        return false;
    }
    let upper = text.to_uppercase();
    if [
        "THE END",
        "END CREDITS",
        "FADE IN",
        "FADE OUT",
        "MONTAGE",
        "FLASHBACK",
        "CONTINUED",
        "CONT'D",
        "CONT’D",
        "ACT ",
        "CHAPTER ",
        "SCENE ",
        "TITLE ",
    ]
    .iter()
    .any(|prefix| upper.starts_with(prefix))
    {
        return false;
    }
    let name = text.split('(').next().unwrap_or(text).trim();
    if !is_all_caps(name) || name.is_empty() || name.ends_with(['!', '?', ',', ':', ';']) {
        return false;
    }
    if name.contains(['.', ',', '!', '?']) {
        let words = name.split_whitespace().collect::<Vec<_>>();
        if words.is_empty()
            || words
                .iter()
                .any(|word| word.len() > 4 || !(word.ends_with('.') || word.len() <= 2))
        {
            return false;
        }
    }
    if name
        .split_whitespace()
        .next()
        .is_some_and(|first| matches!(first, "THE" | "A" | "AN"))
    {
        return false;
    }
    let words = name.split_whitespace().count();
    (1..=4).contains(&words)
}

fn is_plausible_dialogue(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 700 || is_all_caps(trimmed) {
        return false;
    }
    let lower = trimmed.to_lowercase();
    let starts_as_speech = [
        "i", "we", "you", "yes", "no", "well", "what", "why", "how", "where", "who", "when",
        "please", "don't", "cannot", "can't", "let's", "look", "listen", "hey", "hi", "hello",
    ]
    .iter()
    .any(|word| starts_with_word(&lower, word));
    starts_as_speech || trimmed.contains(['?', '!', '“', '”', '"'])
}

fn starts_with_word(text: &str, word: &str) -> bool {
    text == word
        || text.strip_prefix(word).is_some_and(|remainder| {
            remainder.chars().next().is_some_and(|character| {
                character.is_whitespace() || character.is_ascii_punctuation()
            })
        })
}

fn is_screenplay_scene_heading(text: &str) -> bool {
    let mut text = text.trim().trim_start_matches('!').trim();
    if let Some((number, rest)) = text.split_once(char::is_whitespace) {
        let token = number.trim_matches(['.', '#']);
        if token.chars().any(|ch| ch.is_ascii_digit())
            && token
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
        {
            text = rest.trim();
        }
    }
    let upper = text.to_uppercase();
    if matches!(
        upper.as_str(),
        "INT." | "EXT." | "EST." | "INT./EXT." | "EXT./INT." | "INT/EXT." | "EXT/INT." | "I/E."
    ) {
        return true;
    }
    [
        "INT./EXT.",
        "EXT./INT.",
        "INT/EXT.",
        "EXT/INT.",
        "INT/EXT ",
        "EXT/INT ",
        "I/E.",
        "I/E ",
        "INT.",
        "EXT.",
        "EST.",
        "INT ",
        "EXT ",
        "EST ",
    ]
    .iter()
    .any(|prefix| upper.starts_with(prefix) && upper.len() > prefix.trim().len())
}

fn is_screenplay_transition(text: &str) -> bool {
    let upper = text.trim().trim_end_matches(['*', ' ']).to_uppercase();
    upper.ends_with(" TO:")
        || (upper.len() <= 35
            && is_all_caps(&upper)
            && [
                "CUT ",
                "DISSOLVE ",
                "SMASH CUT ",
                "MATCH CUT ",
                "WIPE ",
                "FADE ",
            ]
            .iter()
            .any(|prefix| upper.starts_with(prefix))
            && upper.ends_with(" TO"))
        || matches!(
            upper.as_str(),
            "FADE IN:"
                | "FADE IN."
                | "FADE OUT:"
                | "FADE OUT."
                | "FADE TO BLACK."
                | "FADE TO TITLE."
                | "CUT TO BLACK."
                | "DISSOLVE TO:"
                | "SMASH CUT TO:"
                | "SMASH CUT TO BLACK."
                | "BLACKOUT."
                | "TITLES UP:"
                | "TITLE UP:"
                | "CREDITS UP:"
                | "FREEZE FRAME."
                | "INTERCUT"
                | "INTERCUT:"
                | "INTERCUT WITH"
                | "INTERCUT WITH:"
        )
        || (upper.len() <= 40
            && is_all_caps(&upper)
            && (upper.ends_with(" WITH:") || upper.starts_with("INTERCUT ")))
}

pub(crate) fn is_screenplay_shot(text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 80 || !is_all_caps(text) {
        return false;
    }
    let upper = text.to_uppercase();
    [
        "ANGLE ON",
        "ANGLE AT",
        "ANGLE -",
        "ANOTHER ANGLE",
        "CLOSE ON",
        "CLOSE-UP",
        "CLOSE UP",
        "CLOSEUP",
        "EXTREME CLOSE-UP",
        "EXTREME CLOSE UP",
        "ECU",
        "CU ON",
        "WIDE SHOT",
        "POV",
        "P.O.V.",
        "PAN TO",
        "INSERT",
        "BACK TO SCENE",
        "TRACKING SHOT",
        "MOVING SHOT",
        "AERIAL SHOT",
        "TWO SHOT",
        "SUPER:",
        "SUPERIMPOSE:",
        "CHYRON:",
        "TITLE CARD:",
        "TITLE CARD -",
        "OVER BLACK",
        "ON BLACK",
    ]
    .iter()
    .any(|prefix| upper.starts_with(prefix))
        || upper.starts_with("ON ")
}

pub(crate) fn is_act_or_end_marker(text: &str) -> bool {
    let normalized = text
        .trim()
        .to_uppercase()
        .trim_matches(['*', '_', '-', '=', '~', '.', '•'])
        .trim()
        .to_owned();
    matches!(
        normalized.as_str(),
        "ACT ONE"
            | "ACT TWO"
            | "ACT THREE"
            | "ACT FOUR"
            | "ACT FIVE"
            | "ACT I"
            | "ACT II"
            | "ACT III"
            | "ACT IV"
            | "ACT V"
            | "END OF ACT ONE"
            | "END OF ACT TWO"
            | "END OF ACT THREE"
            | "END OF ACT FOUR"
            | "END OF ACT FIVE"
            | "END OF EPISODE"
            | "END OF PILOT"
            | "END OF TEASER"
            | "COLD OPEN"
            | "END COLD OPEN"
            | "PROLOGUE"
            | "EPILOGUE"
            | "THE END"
            | "FIN"
            | "INTERMISSION"
    ) || (normalized.starts_with("ACT ") && normalized.len() <= 20)
}

fn is_screenplay_section_heading(text: &str) -> bool {
    is_act_or_end_marker(text)
        || matches!(
            text.trim()
                .to_uppercase()
                .trim_matches(['*', '_', '-', '=', '~', '.', '•'])
                .trim(),
            "TEASER" | "TAG" | "END TAG" | "END OF TAG"
        )
}

fn is_standalone_parenthetical(text: &str) -> bool {
    if !text.starts_with('(') || text.chars().count() > 160 {
        return false;
    }
    let mut depth = 0usize;
    for (index, character) in text.char_indices() {
        match character {
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return text[index + 1..].trim().is_empty();
                }
            }
            _ => {}
        }
    }
    depth > 0
}

fn is_scene_heading(line: &str) -> bool {
    let s = line.trim();
    let mut clean = s;
    if let Some((first_tok, rest)) = s.split_once(char::is_whitespace) {
        let token = first_tok.trim_end_matches('.');
        if token
            .chars()
            .all(|c| c.is_ascii_digit() || c.is_ascii_alphabetic())
            && token.chars().any(|c| c.is_ascii_digit())
        {
            clean = rest.trim();
        }
    }
    let upper = clean.to_uppercase();
    [
        "INT.",
        "EXT.",
        "INT ",
        "EXT ",
        "INT/EXT",
        "EXT/INT",
        "I/E.",
        "I/E ",
        "EST.",
        "INT./EXT.",
        "EXT./INT.",
    ]
    .iter()
    .any(|prefix| upper.starts_with(prefix))
}

fn is_transition(line: &str) -> bool {
    let upper = line.trim().to_uppercase();
    upper.ends_with("TO:")
        || upper == "FADE IN:"
        || upper == "FADE OUT."
        || upper == "FADE TO BLACK."
        || upper == "FADE TO TITLE."
        || upper == "CUT TO BLACK."
        || upper == "SMASH CUT TO BLACK."
        || upper == "DISSOLVE TO:"
        || upper == "SMASH CUT TO:"
}

fn is_all_caps(line: &str) -> bool {
    let has_letters = line.chars().any(|c| c.is_alphabetic());
    has_letters && line.chars().all(|c| !c.is_alphabetic() || c.is_uppercase())
}

fn is_explicit_character_cue(line: &str) -> bool {
    let name = line.trim().trim_end_matches([':', '：']).trim();
    !name.is_empty()
        && (line.trim_end().ends_with(':') || line.trim_end().ends_with('：'))
        && name.chars().count() <= 40
        && !name.contains(['.', '。', ',', '，', '?', '？', '!', '！', ';', '；'])
}

fn indent(text: &str, spaces: usize) -> String {
    let pad = " ".repeat(spaces);
    text.lines()
        .map(|l| format!("{pad}{l}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn wrap_text(text: &str, max_width: usize) -> String {
    wrap(text, max_width).join("\n")
}

fn center(text: &str, width: usize) -> String {
    text.lines()
        .map(|l| {
            let trimmed = l.trim();
            let text_width = UnicodeWidthStr::width(trimmed);
            if text_width >= width {
                trimmed.to_string()
            } else {
                let pad = (width - text_width) / 2;
                format!("{}{trimmed}", " ".repeat(pad))
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Returns whether the text has enough screenplay-like indentation to prefer the
/// column-aware importer over plain-text classification.
pub fn looks_formatted(text: &str) -> bool {
    let text = normalize_text_lines(text);
    let mut indented = 0;
    let mut cue_column = false;
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let indent = visual_indentation(line);
        if indent >= COL_DIALOGUE {
            indented += 1;
        }
        if indent >= COL_CHARACTER {
            cue_column = true;
        }
    }
    cue_column && indented >= 2
}

/// Some formatted scripts preserve the same screenplay columns after adding a fixed left margin.
/// Infer that margin from centered character cues and the repeated action/dialogue columns.
fn infer_formatted_indentation_offset(text: &str) -> usize {
    let lines = text.lines().collect::<Vec<_>>();
    let trimmed = lines.iter().map(|line| line.trim()).collect::<Vec<_>>();
    let mut offsets = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let indent = visual_indentation(line);
        if indent <= COL_CHARACTER || indent > COL_CHARACTER + 30 {
            continue;
        }
        if !is_character_cue_candidate(trimmed[index]) || !following_prose_line(&trimmed, index) {
            continue;
        }
        offsets.push(indent - COL_CHARACTER);
    }
    if offsets.len() < 5 {
        return 0;
    }

    let mut best_offset = 0;
    let mut best_votes = 0;
    for candidate in &offsets {
        let votes = offsets
            .iter()
            .filter(|offset| offset.abs_diff(*candidate) <= 2)
            .count();
        if votes > best_votes {
            best_offset = *candidate;
            best_votes = votes;
        }
    }
    if best_offset < 4 || best_votes < 5 || best_votes * 2 < offsets.len() {
        return 0;
    }

    let anchor_count = |column: usize| {
        lines
            .iter()
            .filter(|line| {
                !line.trim().is_empty() && visual_indentation(line).abs_diff(column) <= 2
            })
            .count()
    };
    let columns = [
        best_offset + COL_ACTION,
        best_offset + COL_DIALOGUE,
        best_offset + COL_PARENTHETICAL,
        best_offset + COL_CHARACTER,
    ];
    let anchors = columns.map(anchor_count);
    if anchors[0] < 5 || anchors[1] < 5 || anchors[3] < 5 {
        return 0;
    }

    let matched = lines
        .iter()
        .filter(|line| {
            let indent = visual_indentation(line);
            !line.trim().is_empty() && columns.iter().any(|column| indent.abs_diff(*column) <= 2)
        })
        .count();
    let nonempty = lines.iter().filter(|line| !line.trim().is_empty()).count();
    if matched * 2 < nonempty {
        return 0;
    }
    best_offset
}

fn following_prose_line(lines: &[&str], cue_index: usize) -> bool {
    let mut index = cue_index + 1;
    while index < lines.len() && lines[index].is_empty() {
        index += 1;
    }
    if lines
        .get(index)
        .is_some_and(|line| is_standalone_parenthetical(line))
    {
        index += 1;
        while index < lines.len() && lines[index].is_empty() {
            index += 1;
        }
    }
    lines.get(index).is_some_and(|line| {
        !line.is_empty()
            && !is_all_caps(line)
            && !is_screenplay_scene_heading(line)
            && !is_screenplay_section_heading(line)
            && !is_screenplay_transition(line)
    })
}

fn normalize_text_lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Plain-text screenplay exports sometimes carry binary formatting bytes inside otherwise
/// readable text. Drop non-printing controls before paragraph validation and classification.
fn normalize_plain_text(text: &str) -> String {
    let text = text
        .chars()
        .filter(|character| {
            matches!(*character, '\n' | '\r' | '\t' | '\u{000c}') || !character.is_control()
        })
        .collect::<String>();
    normalize_text_lines(&text)
}

/// Extract a conventional screenplay cover page when it is clearly separated from the script.
/// Credits and date lines move into title-page fields; unrecognized lines stay in the body.
fn extract_screenplay_front_matter(doc: &mut Document, text: String) -> String {
    let lines = text.lines().collect::<Vec<_>>();
    let nonempty = lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| (!line.trim().is_empty()).then_some(index))
        .collect::<Vec<_>>();
    let Some(marker_position) = nonempty.iter().position(|index| {
        let line = lines[*index].trim();
        is_screenplay_scene_heading(line) || is_screenplay_section_heading(line)
    }) else {
        return text;
    };
    if marker_position == 0 || marker_position > 24 {
        return text;
    }
    let preamble = &nonempty[..marker_position];
    let episode_position = preamble
        .iter()
        .position(|index| is_front_matter_episode_line(lines[*index]));
    if !preamble
        .iter()
        .any(|index| screenplay_credit(lines[*index]).is_some())
        && episode_position.is_none()
    {
        return text;
    }

    let title_candidates = preamble
        .iter()
        .copied()
        .filter(|index| {
            let line = clean_title_candidate(lines[*index]);
            !line.is_empty()
                && !is_front_matter_date(&line)
                && !is_front_matter_draft_label(&line)
                && !is_front_matter_label(&line)
                && screenplay_credit(&line).is_none()
                && !is_screenplay_scene_heading(&line)
                && !is_screenplay_section_heading(&line)
                && line
                    .chars()
                    .filter(|character| character.is_alphabetic())
                    .count()
                    >= 3
        })
        .collect::<Vec<_>>();
    let quoted_episode_title = episode_position.and_then(|episode| {
        title_candidates
            .iter()
            .copied()
            .filter(|index| *index > preamble[episode] && is_quoted_title(lines[*index]))
            .last()
    });
    let episode_title = episode_position.and_then(|episode| {
        let episode_line = preamble[episode];
        title_candidates
            .iter()
            .copied()
            .find(|index| *index > episode_line && !is_quoted_title(lines[*index]))
    });
    let title_index = quoted_episode_title
        .or(episode_title)
        .or_else(|| {
            title_candidates
                .iter()
                .copied()
                .filter(|index| is_quoted_title(lines[*index]))
                .last()
        })
        .or_else(|| title_candidates.first().copied());
    let Some(title_index) = title_index else {
        return text;
    };

    let mut removed = BTreeSet::new();
    removed.insert(title_index);
    doc.title_page.title = clean_title_candidate(lines[title_index]);
    doc.title_page.credit.clear();
    doc.title_page.author.clear();
    doc.title_page.source.clear();
    doc.title_page.draft_date.clear();
    doc.include_title_page = true;

    for position in 0..preamble.len() {
        let index = preamble[position];
        let line = lines[index].trim();
        if index == title_index {
            continue;
        }
        if episode_position.is_some() && index < title_index && title_candidates.contains(&index) {
            removed.insert(index);
            append_title_page_source(
                &mut doc.title_page.source,
                &format!("Series: {}", clean_title_candidate(line)),
            );
            continue;
        }
        if index < title_index
            && line
                .chars()
                .filter(|character| character.is_alphabetic())
                .count()
                < 3
        {
            removed.insert(index);
            continue;
        }
        if let Some((credit, mut author)) = screenplay_credit(line) {
            removed.insert(index);
            if author.trim().is_empty()
                && let Some(next_index) = preamble.get(position + 1).copied()
                && next_index != title_index
                && !is_front_matter_date(lines[next_index])
                && screenplay_credit(lines[next_index]).is_none()
                && !is_front_matter_label(lines[next_index])
                && !is_screenplay_section_heading(lines[next_index])
            {
                author = lines[next_index].trim().to_owned();
                removed.insert(next_index);
            } else if author.split_whitespace().count() <= 1
                && let Some(next_index) = preamble.get(position + 1).copied()
                && next_index != title_index
                && screenplay_credit(lines[next_index]).is_none()
                && !is_front_matter_date(lines[next_index])
                && !is_front_matter_label(lines[next_index])
                && !is_screenplay_section_heading(lines[next_index])
                && (lines[next_index].contains('&') || lines[next_index].trim().starts_with("and "))
            {
                author.push(' ');
                author.push_str(lines[next_index].trim());
                removed.insert(next_index);
            }
            if doc.title_page.credit.is_empty() {
                doc.title_page.credit = credit;
                doc.title_page.author = author.trim().to_owned();
            } else {
                append_title_page_source(
                    &mut doc.title_page.source,
                    &format!("{}: {}", credit, author.trim()),
                );
            }
        } else if is_front_matter_date(line) {
            removed.insert(index);
            if doc.title_page.draft_date.is_empty() {
                doc.title_page.draft_date = line.trim_matches(['(', ')', ' ']).to_owned();
            } else {
                append_title_page_source(&mut doc.title_page.source, line);
            }
        } else if is_front_matter_draft_label(line) {
            removed.insert(index);
            append_title_page_source(&mut doc.title_page.source, line);
        } else if is_front_matter_label(line) {
            removed.insert(index);
            append_title_page_source(&mut doc.title_page.source, line);
        }
    }

    lines
        .iter()
        .enumerate()
        .map(|(index, line)| if removed.contains(&index) { "" } else { *line })
        .collect::<Vec<_>>()
        .join("\n")
}

fn clean_title_candidate(line: &str) -> String {
    let line = line.trim();
    if line.starts_with('"') && line.ends_with('"') && line.len() >= 2 {
        let inner = &line[1..line.len() - 1];
        // A few legacy title pages put a quoted subtitle inside an opening title quote,
        // then omit the outer closing quote. In that case the final quote closes the
        // subtitle and should stay with it.
        if inner.matches('"').count() % 2 == 1 {
            return format!("{inner}\"");
        }
        return inner.trim().to_owned();
    }
    line.trim_matches(['"', '\'', '“', '”', '‘', '’'])
        .trim()
        .to_owned()
}

fn is_quoted_title(line: &str) -> bool {
    let line = line.trim();
    let Some(first) = line.chars().next() else {
        return false;
    };
    let Some(last) = line.chars().next_back() else {
        return false;
    };
    matches!(
        (first, last),
        ('"', '"') | ('\'', '\'') | ('“', '”') | ('‘', '’')
    )
}

fn screenplay_credit(line: &str) -> Option<(String, String)> {
    let line = line.trim().trim_matches(['"', '\'', '“', '”', '‘', '’']);
    let lower = line.to_ascii_lowercase();
    if lower == "by" {
        return Some(("Written by".to_owned(), String::new()));
    }
    let labels = [
        "written and directed by",
        "written & directed by",
        "written by",
        "story by",
        "teleplay by",
        "directed by",
        "screenplay by",
        "created by",
        "developed by",
        "adapted by",
        "based on",
    ];
    let label = labels.iter().find(|label| lower.starts_with(**label))?;
    let mut author = line[label.len()..].trim();
    author = author.trim_start_matches([':', '-', '—']).trim();
    Some((line[..label.len()].trim().to_owned(), author.to_owned()))
}

fn is_front_matter_date(line: &str) -> bool {
    let line = line.trim();
    let lower = line.to_ascii_lowercase();
    let has_year = line
        .split(|character: char| !character.is_ascii_digit())
        .any(|digits| {
            digits.len() == 4
                && digits
                    .chars()
                    .next()
                    .is_some_and(|ch| ch == '1' || ch == '2')
        });
    let has_month = [
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ]
    .iter()
    .any(|month| lower.contains(month));
    has_year && has_month
}

fn is_front_matter_draft_label(line: &str) -> bool {
    let upper = line.trim().to_ascii_uppercase();
    upper.contains("SHOOTING DRAFT")
        || upper.ends_with("DRAFT")
        || ["WHITE", "BLUE", "PINK", "YELLOW", "GREEN", "BUFF"].contains(&upper.as_str())
}

fn is_front_matter_label(line: &str) -> bool {
    if is_front_matter_episode_line(line) {
        return true;
    }
    let Some((label, value)) = line.split_once(':') else {
        return false;
    };
    !value.trim().is_empty()
        && matches!(
            label.trim().to_ascii_lowercase().as_str(),
            "episode #" | "episode number" | "production code" | "draft" | "revision"
        )
}

fn is_front_matter_episode_line(line: &str) -> bool {
    let lower = line.trim().to_ascii_lowercase();
    let Some(value) = lower.strip_prefix("episode ").map(str::trim) else {
        return false;
    };
    value.chars().any(|character| character.is_ascii_digit())
        && value.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '#' | '-' | '.' | ' ')
        })
}

fn append_title_page_source(source: &mut String, value: &str) {
    if !source.is_empty() {
        source.push('\n');
    }
    source.push_str(value.trim());
}

fn visual_indentation(line: &str) -> usize {
    let mut columns = 0;
    for character in line.chars() {
        match character {
            ' ' => columns += 1,
            '\t' => columns += 8 - columns % 8,
            character if character.is_whitespace() => {
                columns += UnicodeWidthChar::width(character).unwrap_or(0);
            }
            _ => break,
        }
    }
    columns
}

fn is_page_break_marker(text: &str) -> bool {
    matches!(
        text,
        "=== PAGE BREAK ===" | "================ PAGE BREAK ================"
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn plain_and_formatted_txt_import_title_page_and_legacy_controls() {
        let source = "\
            \"Night Switch\"\n\
            \n\
            (May 2, 2001)\n\
            \n\
            Written by: Alex Writer\n\
            \n\
            Episode #: 4A01\n\
            \n\
            SHOOTING DRAFT\n\
            \n\
            TEASER\n\
            \n\
            EXT.\n\
            WAREHOUSE - NIGHT\n\
            \n\
            The lights \0\0\x03flicker.\n\
            \n\
            RUTH\0\0\x03\n\
            \n\
            We have to go.\n\
            \n\
            FADE OUT.\n";

        for imported in [
            read_unformatted(source).unwrap(),
            read_formatted(source).unwrap(),
        ] {
            assert!(imported.include_title_page);
            assert_eq!(imported.title_page.title, "Night Switch");
            assert_eq!(imported.title_page.credit, "Written by");
            assert_eq!(imported.title_page.author, "Alex Writer");
            assert_eq!(imported.title_page.draft_date, "May 2, 2001");
            assert!(imported.title_page.source.contains("Episode #: 4A01"));
            assert!(imported.title_page.source.contains("SHOOTING DRAFT"));
            assert!(imported.paragraphs.iter().any(|paragraph| {
                paragraph.kind == Element::SceneHeading
                    && paragraph.text == "EXT. WAREHOUSE - NIGHT"
            }));
            assert!(imported.paragraphs.iter().any(|paragraph| {
                paragraph.kind == Element::Character && paragraph.text == "RUTH"
            }));
            assert!(imported.paragraphs.iter().any(|paragraph| {
                paragraph.kind == Element::Action && paragraph.text == "The lights flicker."
            }));
            assert!(imported.paragraphs.iter().any(|paragraph| {
                paragraph.kind == Element::Dialogue && paragraph.text == "We have to go."
            }));
            assert!(imported.paragraphs.iter().all(|paragraph| {
                paragraph
                    .text
                    .chars()
                    .all(|character| !character.is_control())
            }));
        }
    }

    #[test]
    fn title_page_detection_leaves_regular_prose_alone() {
        let imported = read_unformatted("A Quiet Story\n\nA short paragraph.").unwrap();
        assert!(!imported.include_title_page);
        assert_eq!(imported.title_page.title, "Untitled Screenplay");
        assert!(imported.paragraphs.iter().any(|paragraph| {
            paragraph.kind == Element::Action && paragraph.text == "A short paragraph."
        }));
    }

    #[test]
    fn south_park_style_title_page_and_shifted_columns_import_cleanly() {
        let mut source = String::from(
            "                                       \"SOUTH PARK\"\n\n\
                                                   Episode 201\n\n\
                       \"Terrance & Phillip in \"Not Without My Anus\"\n\n\
                                        Written by\n\n\
                               Trisha Nixon and Trey Parker\n\n\
               INT. COURTHOUSE - DAY\n\n",
        );
        for (name, action, dialogue) in [
            ("NARRATOR", "The room is silent.", "The show begins."),
            ("TERRANCE", "He waves to the crowd.", "Hello, everybody."),
            ("PHILLIP", "He steps forward.", "We're back."),
            ("STAN", "Stan looks around.", "What is happening?"),
            ("KYLE", "Kyle turns to him.", "I have no idea."),
        ] {
            source.push_str(&format!("               {action}\n\n"));
            source.push_str(&format!("                                     {name}\n\n"));
            source.push_str("                              (quietly)\n\n");
            source.push_str(&format!("                         {dialogue}\n\n"));
        }

        let imported = read_formatted(&source).unwrap();
        assert!(imported.include_title_page);
        assert_eq!(
            imported.title_page.title,
            "Terrance & Phillip in \"Not Without My Anus\""
        );
        assert_eq!(imported.title_page.credit, "Written by");
        assert_eq!(imported.title_page.author, "Trisha Nixon and Trey Parker");
        assert!(imported.title_page.source.contains("Series: SOUTH PARK"));
        assert!(imported.title_page.source.contains("Episode 201"));
        assert_eq!(
            imported
                .paragraphs
                .iter()
                .filter(|paragraph| paragraph.kind == Element::SceneHeading)
                .count(),
            1
        );
        assert!(imported.paragraphs.iter().any(|paragraph| {
            paragraph.kind == Element::SceneHeading && paragraph.text == "INT. COURTHOUSE - DAY"
        }));
        for (kind, expected) in [
            (Element::Action, 5),
            (Element::Character, 5),
            (Element::Parenthetical, 5),
            (Element::Dialogue, 5),
        ] {
            assert_eq!(
                imported
                    .paragraphs
                    .iter()
                    .filter(|paragraph| paragraph.kind == kind)
                    .count(),
                expected,
                "unexpected paragraph count for {kind:?}"
            );
        }
    }
}
