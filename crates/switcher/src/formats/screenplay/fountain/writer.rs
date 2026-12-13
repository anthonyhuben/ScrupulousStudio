//! Serialize screenplay elements with Fountain delimiters and line spacing.
use super::{
    MAPPED_TITLE_PAGE_KEYS, emphasis, escape_body, explicit, is_image_reference, plain_text, read,
    scene_suffix, source, styled_runs, title_field, valid_scene_number,
};
use scrupulous_studio_doc::{
    Document, Element, FountainBoneyard, Note, Paragraph, TextStyle, TitleField,
};
use std::collections::HashMap;

/// Fountain text and the known semantic losses in its export.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FountainExportReport {
    pub text: String,
    pub losses: Vec<String>,
}

pub fn write(d: &Document) -> String {
    write_with_emphasis(d, true)
}

/// Writes simplified Fountain without leading markers on scenes, character cues, or dialogue.
pub fn write_simplified(d: &Document) -> String {
    write_with_markers(d, true, false)
}

pub(crate) fn write_with_emphasis(d: &Document, preserve_emphasis: bool) -> String {
    write_with_markers(d, preserve_emphasis, true)
}

pub(crate) fn write_simplified_with_emphasis(d: &Document, preserve_emphasis: bool) -> String {
    write_with_markers(d, preserve_emphasis, false)
}

fn write_with_markers(
    d: &Document,
    preserve_emphasis: bool,
    write_leading_format_markers: bool,
) -> String {
    write_screenplay(
        d,
        false,
        "",
        preserve_emphasis,
        write_leading_format_markers,
        write_leading_format_markers,
    )
}

pub(crate) fn write_highland(
    d: &Document,
    extra_title_fields: &str,
    preserve_emphasis: bool,
) -> String {
    write_screenplay(d, true, extra_title_fields, preserve_emphasis, true, false)
}

fn write_screenplay(
    d: &Document,
    highland: bool,
    extra_title_fields: &str,
    preserve_emphasis: bool,
    write_leading_format_markers: bool,
    trailing_transitions: bool,
) -> String {
    let mut out = String::new();
    if d.include_title_page {
        for (key, field) in [
            ("Title", TitleField::Title),
            ("Credit", TitleField::Credit),
            ("Author", TitleField::Author),
            ("Source", TitleField::Source),
            ("Draft date", TitleField::DraftDate),
            ("Contact", TitleField::Contact),
        ] {
            let value = d.title_page.text(field);
            if value.is_empty() {
                continue;
            }
            let format = d.title_page.format(field);
            let value = if !preserve_emphasis {
                let text = plain_text(value);
                if highland {
                    text
                } else {
                    literal_emphasis(&text)
                }
            } else {
                let text = if format.uppercase {
                    value.to_uppercase()
                } else {
                    value.to_owned()
                };
                let style = TextStyle {
                    strikethrough: format.strikethrough || format.style.strikethrough,
                    ..format.style
                };
                style_lines(&text, Element::General, style)
            };
            write_title_field(&mut out, key, &value);
        }
        if out.is_empty() && !highland {
            // A recognizable key keeps an otherwise custom-only title page distinct from prose.
            out.push_str("Title:\n");
        }
        for (key, value) in &d.fountain.extra_title_fields {
            if title_field(&format!("{key}:")).is_some_and(|(parsed_key, _)| parsed_key == key)
                && !MAPPED_TITLE_PAGE_KEYS.contains(&key.to_lowercase().as_str())
            {
                write_title_field(&mut out, key, value);
            }
        }
        out.push_str(extra_title_fields);
        if !out.is_empty() {
            out.push('\n');
        }
    }
    if highland || write_leading_format_markers {
        crate::highland::write_directives(d, &mut out);
    }
    let mut notes = HashMap::<_, Vec<_>>::new();
    for note in &d.notes {
        notes.entry(note.paragraph).or_default().push(note);
    }
    let mut comments = HashMap::<_, Vec<_>>::new();
    for comment in &d.fountain.boneyard {
        comments.entry(comment.after).or_default().push(comment);
    }
    write_comments(&mut out, comments.remove(&None));
    let mut speech = false;
    let mut wrote_paragraph = false;
    let mut empty_actions = 0;
    let mut previous_table_row = false;
    for p in &d.paragraphs {
        if p.has_markup_directive() && (highland || write_leading_format_markers) {
            if !out.is_empty() && !out.ends_with("\n\n") {
                out.push('\n');
            }
            out.push_str(&p.text);
            out.push_str("\n\n");
            speech = false;
            previous_table_row = false;
            continue;
        }
        if !highland
            && p.kind == Element::Action
            && p.text.is_empty()
            && !notes.contains_key(&p.id)
            && !comments.contains_key(&Some(p.id))
        {
            empty_actions += 1;
            speech = false;
            previous_table_row = false;
            continue;
        }
        let table_row = !highland
            && write_leading_format_markers
            && p.kind == Element::Action
            && p.text.starts_with('|')
            && p.text.ends_with('|');
        let continues_speech = matches!(p.kind, Element::Dialogue | Element::Parenthetical)
            || speech && p.kind == Element::Lyrics;
        if wrote_paragraph
            && !(previous_table_row && table_row)
            && (!continues_speech || empty_actions > 0)
            && !out.ends_with("\n\n")
        {
            out.push('\n');
        }
        out.extend(std::iter::repeat_n(
            '\n',
            std::mem::take(&mut empty_actions),
        ));
        let text = if table_row && preserve_emphasis {
            p.text.clone()
        } else {
            paragraph_content(d, p, highland, preserve_emphasis)
        };
        write_paragraph(
            &mut out,
            p,
            &text,
            highland,
            write_leading_format_markers,
            trailing_transitions,
        );
        for n in notes.get(&p.id).into_iter().flatten() {
            write_note(&mut out, n);
        }
        if p.kind == Element::SceneHeading && !p.synopsis.trim().is_empty() {
            for line in p.synopsis.split('\n') {
                out.push_str("= ");
                out.push_str(&escape_body(line));
                out.push('\n');
            }
        }
        write_comments(&mut out, comments.remove(&Some(p.id)));
        speech = p.kind == Element::Character || speech && continues_speech;
        wrote_paragraph = true;
        previous_table_row = table_row;
    }
    if empty_actions > 0 {
        if wrote_paragraph && !out.ends_with("\n\n") {
            out.push('\n');
        }
        out.extend(std::iter::repeat_n('\n', empty_actions));
    }
    // Editing or export options can remove a paragraph that anchored a boneyard.
    // Keep the surviving comments in their original order.
    for comment in &d.fountain.boneyard {
        if comments.contains_key(&comment.after) {
            write_comment(&mut out, comment);
        }
    }
    out
}

fn write_title_field(out: &mut String, key: &str, value: &str) {
    out.push_str(key);
    out.push(':');
    if value.contains('\n') {
        for line in value.split('\n') {
            out.push_str("\n    ");
            out.push_str(&escape_body(line));
        }
    } else if !value.is_empty() {
        out.push(' ');
        out.push_str(&escape_body(value));
    }
    out.push('\n');
}

fn literal_emphasis(text: &str) -> String {
    let mut output = String::new();
    for ch in text.chars() {
        if matches!(ch, '*' | '_' | '~' | '+' | '\\') {
            output.push('\\');
        }
        output.push(ch);
    }
    output
}

fn paragraph_content(
    d: &Document,
    p: &Paragraph,
    highland: bool,
    preserve_emphasis: bool,
) -> String {
    if highland && is_image_reference(p.text.trim()) {
        return p.text.clone();
    }
    if !preserve_emphasis {
        // The normal format exporter already projected styled paragraphs to literal text.
        return if highland {
            plain_text(&p.text)
        } else {
            literal_emphasis(&p.text)
        };
    }
    let mut style = d.paragraph_style(p);
    if !p.style_override && matches!(p.kind, Element::SceneHeading | Element::Shot) {
        style.bold = false;
    }
    if p.style_ranges.is_empty() {
        return if highland
            && matches!(
                p.kind,
                Element::SceneHeading | Element::Character | Element::Section | Element::Synopsis
            ) {
            p.text.clone()
        } else {
            style_lines(&p.text, p.kind, style)
        };
    }
    scrupulous_studio_doc::emphasis::paragraph_markup(p, style)
}

fn write_paragraph(
    out: &mut String,
    p: &Paragraph,
    content: &str,
    highland: bool,
    write_leading_format_markers: bool,
    trailing_transitions: bool,
) {
    let content = escape_body(content);
    if write_leading_format_markers && !highland && p.markup_quote {
        for line in content.lines() {
            out.push_str("> ");
            out.push_str(line);
            out.push('\n');
        }
        return;
    }
    match p.kind {
        Element::SceneHeading => {
            if write_leading_format_markers {
                out.push('.');
            }
            if let Some((heading, number)) = scene_suffix(&content) {
                let separator = content[heading.len()..].find('#').unwrap_or_default();
                out.push_str(&content[..heading.len() + separator]);
                out.push_str("\\#");
                out.push_str(number);
                out.push('#');
            } else {
                out.push_str(&content);
            }
            if let Some(number) = p
                .scene_number
                .as_deref()
                .filter(|number| valid_scene_number(number))
            {
                out.push_str(" #");
                out.push_str(number);
                out.push('#');
            }
            out.push('\n');
        }
        Element::Character => {
            if write_leading_format_markers {
                out.push('@');
            }
            if let Some(name) = content.strip_suffix('^') {
                out.push_str(name);
                out.push_str("\\^");
            } else {
                out.push_str(&content);
            }
            if p.dual {
                out.push_str(" ^");
            }
            out.push('\n');
        }
        Element::Transition => {
            for line in content.split('\n') {
                if trailing_transitions {
                    out.push_str(line);
                    out.push_str(" >\n");
                    continue;
                }
                out.push('>');
                if let Some(text) = line.strip_suffix('<') {
                    out.push_str(text);
                    out.push_str("\\<");
                } else {
                    out.push_str(line);
                }
                out.push('\n');
            }
        }
        Element::Centered | Element::Lyrics | Element::Synopsis | Element::Section => {
            for line in content.split('\n') {
                let (prefix, suffix) = match p.kind {
                    Element::Centered => (">", "<"),
                    Element::Lyrics => ("~", ""),
                    Element::Synopsis => ("= ", ""),
                    Element::Section if !line.starts_with('#') => ("# ", ""),
                    _ => ("", ""),
                };
                out.push_str(prefix);
                out.push_str(line);
                out.push_str(suffix);
                out.push('\n');
            }
        }
        Element::PageBreak => out.push_str("===\n"),
        Element::Action if highland && is_image_reference(content.trim()) => {
            out.push_str(&content);
            out.push('\n');
        }
        Element::Shot if highland && crate::text::is_screenplay_shot(&plain_text(&content)) => {
            out.push_str(&content);
            out.push('\n');
        }
        Element::Action | Element::Shot | Element::General => {
            for (index, line) in content.split('\n').enumerate() {
                if write_leading_format_markers
                    && !highland
                    && (crate::markdown::list_item(line).is_some()
                        || line.starts_with('|')
                        || line.contains(" :: "))
                {
                    out.push_str(line);
                    out.push('\n');
                    continue;
                }
                let needs_forced_action_marker = highland
                    || index == 0
                    || line.trim().is_empty()
                    || explicit(line.trim(), false).is_some();
                if needs_forced_action_marker
                    && (write_leading_format_markers
                        || !matches!(p.kind, Element::Action | Element::Shot))
                {
                    out.push('!');
                }
                out.push_str(line);
                out.push('\n');
            }
        }
        Element::Dialogue => {
            for line in content.split('\n') {
                if line.trim().is_empty() {
                    out.push_str("  ");
                } else if write_leading_format_markers && let Some(before) = line.strip_suffix('>')
                {
                    out.push_str(before);
                    out.push_str("\\>");
                } else {
                    if line.trim_start().starts_with('(')
                        || explicit(line.trim(), highland).is_some()
                    {
                        if write_leading_format_markers {
                            out.push('\\');
                            out.push_str(line.trim_start());
                        } else {
                            out.push_str(line);
                        }
                    } else {
                        out.push_str(line);
                    }
                }
                out.push('\n');
            }
        }
        Element::Parenthetical => {
            out.push_str(&content);
            out.push('\n');
        }
    }
}

pub(crate) fn write_note(out: &mut String, note: &Note) {
    out.push_str("[[");
    if note.resolved {
        out.push_str("[Resolved] ");
    }
    for (index, line) in note.text.split('\n').enumerate() {
        if index > 0 {
            out.push('\n');
        }
        if line.trim().is_empty() && index > 0 {
            out.push_str("  ");
        } else {
            for ch in line.chars() {
                if matches!(ch, '\\' | '[' | ']') {
                    out.push('\\');
                }
                out.push(ch);
            }
        }
    }
    out.push_str("]]\n");
}

fn write_comments(out: &mut String, comments: Option<Vec<&FountainBoneyard>>) {
    for comment in comments.into_iter().flatten() {
        write_comment(out, comment);
    }
}

pub(crate) fn write_comment(out: &mut String, comment: &FountainBoneyard) {
    out.push_str("/*");
    let mut start = 0;
    for (offset, _) in comment.text.match_indices("*/") {
        if !source::escaped(&comment.text, offset) {
            out.push_str(&comment.text[start..offset]);
            out.push('\\');
            start = offset;
        }
    }
    out.push_str(&comment.text[start..]);
    if source::escaped(&comment.text, comment.text.len()) {
        out.push(' ');
    }
    out.push_str("*/\n");
}

fn style_lines(text: &str, kind: Element, style: TextStyle) -> String {
    if style == TextStyle::default() {
        return text.to_owned();
    }
    let styled = |text| emphasis::styled_text(text, style);
    text.split('\n')
        .map(|line| {
            let inner = line.trim();
            if inner.is_empty() {
                return line.to_owned();
            }
            let leading = &line[..line.len() - line.trim_start().len()];
            let trailing = &line[line.trim_end().len()..];
            if kind == Element::Parenthetical
                && let Some(inner) = inner.strip_prefix('(').and_then(|s| s.strip_suffix(')'))
            {
                format!("{leading}({}){trailing}", styled(inner))
            } else {
                format!("{leading}{}{trailing}", styled(inner))
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Writes Fountain and describes document features it cannot preserve.
///
/// The text-only API remains lightweight. Call this when an export flow can
/// show advisory losses to the user.
pub fn write_with_report(d: &Document) -> FountainExportReport {
    let text = write(d);
    let mut losses = Vec::new();

    if d.paragraphs
        .iter()
        .any(|paragraph| matches!(paragraph.kind, Element::Shot | Element::General))
    {
        losses.push(
            "Shot and General paragraphs are exported as Action because Fountain has no matching elements."
                .into(),
        );
    }
    if d.paragraphs.iter().any(|paragraph| paragraph.omitted) {
        losses.push("Omitted paragraphs appear as screenplay text in this Fountain export.".into());
    }
    if d.paragraphs.iter().any(|p| {
        d.paragraph_style(p).strikethrough
            || p.style_ranges.iter().any(|range| range.style.strikethrough)
            || p.text.contains("~~")
                && styled_runs(&p.text, TextStyle::default())
                    .iter()
                    .any(|(_, style)| style.strikethrough)
    }) || d
        .title_page
        .formats
        .values()
        .any(|format| format.strikethrough || format.style.strikethrough)
    {
        losses.push(
            "Strikethrough uses the ~~ extension, which other Fountain readers may display as literal tildes."
                .into(),
        );
    }
    if d.title_page.image.is_some()
        || d.title_page.formats.iter().any(|(field, format)| {
            format.alignment != scrupulous_studio_doc::TitleFormat::for_field(*field).alignment
        })
    {
        losses.push("Custom title-page alignment and images require native storage.".into());
    }
    if d.paragraphs.iter().any(|p| {
        p.scene_number
            .as_deref()
            .is_some_and(|number| !valid_scene_number(number))
    }) {
        losses.push("Scene numbers containing characters other than letters, digits, hyphens, and periods are omitted.".into());
    }
    if d.notes.iter().any(|note| note.resolved) {
        losses.push(
            "Resolved notes carry a text label in Fountain and reimport as unresolved notes."
                .into(),
        );
    }
    match read(&text) {
        Ok(parsed) if write(&parsed) != text => losses.push(
            "Some screenplay elements change when the exported Fountain is reimported. Review ambiguous or unsupported content."
                .into(),
        ),
        Err(error) => losses.push(format!("Scrupulous could not reimport the exported Fountain: {error}")),
        _ => {}
    }

    FountainExportReport { text, losses }
}

/// Screenplay clipboard text, without document metadata or editorial notes.
pub fn write_fragment(d: &Document) -> String {
    let fragment = Document {
        paragraphs: d.paragraphs.clone(),
        element_definitions: d.element_definitions.clone(),
        writer_preferences: d.writer_preferences.clone(),
        include_title_page: false,
        ..Document::default()
    };
    write_screenplay(&fragment, false, "", true, true, false)
}
