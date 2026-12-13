//! Typography at text-transfer boundaries, before any file serialization.
use crate::Result;
use crate::fdx::{TextEdit, preserve_text_edits};
use scrupulous_studio_doc::{Document, Element, Paragraph, ScheduleEntry, TitleField, emphasis};
use std::{borrow::Cow, collections::HashMap};

pub fn smart_apostrophes(text: &str, enabled: bool) -> Cow<'_, str> {
    if enabled && text.contains('\'') {
        Cow::Owned(text.replace('\'', "’"))
    } else {
        Cow::Borrowed(text)
    }
}

/// Updates prose while retaining FDX run attributes and Unicode scalar offsets.
/// Call on a candidate document so an error leaves the original untouched.
pub fn normalize_apostrophes(document: &mut Document) -> Result<()> {
    let edits: Vec<_> = document
        .paragraphs
        .iter()
        .flat_map(|paragraph| {
            paragraph
                .text
                .chars()
                .enumerate()
                .filter(|(_, character)| *character == '\'')
                .map(|(start, _)| TextEdit {
                    paragraph: paragraph.id,
                    start,
                    end: start + 1,
                    replacement: "’".into(),
                })
        })
        .collect();
    if !edits.is_empty() {
        preserve_text_edits(document, &edits)?;
    }
    for paragraph in &mut document.paragraphs {
        if paragraph.text.contains('\'') {
            paragraph.text = paragraph.text.replace('\'', "’");
        }
    }
    replace_metadata(document, |s| s.contains('\'').then(|| s.replace('\'', "’")));
    document.rebuild_script_dictionary();
    document.validate()?;
    Ok(())
}

fn replace_metadata(document: &mut Document, replacement: impl Fn(&str) -> Option<String>) {
    let convert = |text: &mut String| {
        if let Some(new) = replacement(text) {
            *text = new;
        }
    };
    for paragraph in &mut document.paragraphs {
        convert(&mut paragraph.synopsis);
        if let Some(number) = &mut paragraph.scene_number {
            convert(number);
        }
    }
    for field in TitleField::ALL {
        convert(document.title_page.text_mut(field));
    }
    for note in &mut document.notes {
        convert(&mut note.text);
    }
    for beat in &mut document.beats {
        convert(&mut beat.title);
        convert(&mut beat.body);
    }
    for mapping in document.scene_mappings.values_mut() {
        convert(&mut mapping.intention);
        convert(&mut mapping.obstacle);
        convert(&mut mapping.reaction);
    }
    for production in document.production.values_mut() {
        for text in [
            &mut production.time_of_day,
            &mut production.story_date,
            &mut production.extras,
            &mut production.notes,
            &mut production.budget,
            &mut production.act,
        ] {
            convert(text);
        }
    }
    for tag in &mut document.tags {
        convert(&mut tag.category);
        convert(&mut tag.item);
    }
    for entry in &mut document.schedule {
        if let ScheduleEntry::Break { label, .. } = entry {
            convert(label);
        }
    }
    for revision in &mut document.revisions {
        convert(&mut revision.name);
        convert(&mut revision.date);
        convert(&mut revision.mark);
    }
    for lock in &mut document.locked_pages {
        convert(&mut lock.label);
    }
    for text in [
        &mut document.header_footer.header,
        &mut document.header_footer.footer,
        &mut document.more_continues.dialogue_more_text,
        &mut document.more_continues.dialogue_continued_text,
        &mut document.more_continues.scene_bottom_text,
        &mut document.more_continues.scene_top_text,
    ] {
        convert(text);
    }
    // Keep character assignments and completion lists connected to the converted cues.
    let names: Vec<_> = document
        .character_genders
        .keys()
        .filter_map(|name| replacement(name).map(|new| (name.clone(), new)))
        .collect();
    for (name, new) in names {
        if let Some(gender) = document.character_genders.remove(&name) {
            document.character_genders.entry(new).or_insert(gender);
        }
    }
    for items in document.smart_types.lists.values_mut() {
        let mut changed = false;
        for item in items.iter_mut() {
            if let Some(new) = replacement(item) {
                *item = new;
                changed = true;
            }
        }
        if !changed {
            continue;
        }
        let mut seen = std::collections::BTreeSet::new();
        items.retain(|item| seen.insert(item.to_uppercase()));
    }
}

// Inspect visible letters across emphasis markers, but edit only the original
// punctuation and spaces. Line breaks and tabs carry layout information.
fn ellipsis_edits(text: &str, paragraph: scrupulous_studio_doc::Id) -> Vec<TextEdit> {
    if !text.contains('…') && !text.contains("...") {
        return Vec::new();
    }
    let visible = emphasis::styled_chars(text);
    let mut edits = Vec::new();
    let mut dots = 0;
    for (i, item) in visible.iter().enumerate() {
        match item.character {
            '…' => {
                edits.push(TextEdit {
                    paragraph,
                    start: item.source,
                    end: item.source + 1,
                    replacement: "...".into(),
                });
                dots = 3;
            }
            '.' => dots += 1,
            ' ' | '\u{a0}' if dots >= 3 => {
                let mut end = i + 1;
                while end < visible.len() && matches!(visible[end].character, ' ' | '\u{a0}') {
                    end += 1;
                }
                if visible
                    .get(end)
                    .is_some_and(|next| next.character.is_lowercase())
                {
                    for run in visible[i..end].chunk_by(|a, b| a.source + 1 == b.source) {
                        edits.push(TextEdit {
                            paragraph,
                            start: run[0].source,
                            end: run[run.len() - 1].source + 1,
                            replacement: String::new(),
                        });
                    }
                }
                dots = 0;
            }
            _ => dots = 0,
        }
    }
    edits
}

pub(crate) fn normalize_imported_ellipses(document: &mut Document) -> Result<()> {
    let edits: Vec<_> = document
        .paragraphs
        .iter()
        .flat_map(|p| ellipsis_edits(&p.text, p.id))
        .collect();
    apply_ordered_edits(document, &edits)?;
    replace_metadata(document, |text| {
        let edits = ellipsis_edits(text, 0);
        (!edits.is_empty()).then(|| edited_text(text, &edits).0)
    });
    Ok(())
}

fn sentence_space_edits(paragraph: &Paragraph, spaces: usize) -> Vec<TextEdit> {
    if paragraph.subtitle_timing.is_some()
        || !matches!(
            paragraph.kind,
            Element::Action
                | Element::Dialogue
                | Element::Parenthetical
                | Element::General
                | Element::Centered
        )
    {
        return Vec::new();
    }
    if !paragraph.text.contains(['.', '!', '?']) {
        return Vec::new();
    }
    let visible = emphasis::styled_chars(&paragraph.text);
    let text: String = visible.iter().map(|item| item.character).collect();
    let mut edits = Vec::new();
    for start in scrupulous_studio_layout::sentence_cut_positions(&text) {
        let end = start
            + visible[start..]
                .iter()
                .take_while(|item| item.character == ' ')
                .count();
        let count = end - start;
        if count == 0
            || count == spaces
            || visible
                .get(end)
                .is_none_or(|item| item.character.is_whitespace())
        {
            continue;
        }
        // A pause or a quoted question followed by attribution can be mid-sentence.
        if visible[end].character.is_lowercase()
            && (matches!(
                visible[start - 1].character,
                '\'' | '"' | '’' | '”' | ')' | ']' | '}'
            ) || start >= 3
                && visible[start - 3..start]
                    .iter()
                    .all(|item| item.character == '.'))
        {
            continue;
        }
        // Keep the existing spaces where possible so their run attributes survive.
        let keep = count.min(spaces);
        let offset = visible[start + keep - 1].source + 1;
        edits.push(TextEdit {
            paragraph: paragraph.id,
            start: offset,
            end: visible[end - 1].source + 1,
            replacement: " ".repeat(spaces - keep),
        });
    }
    edits
}

/// Normalizes spaces between sentences in imported screenplay prose.
/// Call on a candidate document so the caller can validate before committing.
pub fn normalize_sentence_spacing(document: &mut Document, spacing: u8) -> Result<()> {
    if !matches!(spacing, 1 | 2) {
        return Err(crate::Error::Invalid(
            "Sentence spacing must be 1 or 2".into(),
        ));
    }
    let edits: Vec<_> = document
        .paragraphs
        .iter()
        .flat_map(|paragraph| sentence_space_edits(paragraph, usize::from(spacing)))
        .collect();
    apply_ordered_edits(document, &edits)
}

fn edited_text(original: &str, edits: &[TextEdit]) -> (String, Vec<isize>) {
    let mut text = String::with_capacity(original.len());
    let mut source = original.chars();
    let mut previous_end = 0;
    let mut shifts = vec![0_isize];
    let mut shift = 0;
    for edit in edits {
        text.extend(source.by_ref().take(edit.start - previous_end));
        text.push_str(&edit.replacement);
        let removed = edit.end - edit.start;
        source.by_ref().take(removed).for_each(drop);
        shift += edit.replacement.chars().count() as isize - removed as isize;
        shifts.push(shift);
        previous_end = edit.end;
    }
    text.extend(source);

    (text, shifts)
}

// Edits are in document order, with scalar offsets relative to the original text.
fn apply_ordered_edits(document: &mut Document, edits: &[TextEdit]) -> Result<()> {
    if edits.is_empty() {
        return Ok(());
    }
    let mut cursor = document.saved_cursor_position;
    preserve_text_edits(document, edits)?;
    let mut locks = HashMap::<_, Vec<_>>::new();
    for lock in &mut document.locked_pages {
        locks.entry(lock.paragraph).or_default().push(lock);
    }
    let mut groups = edits.chunk_by(|a, b| a.paragraph == b.paragraph).peekable();
    for paragraph in &mut document.paragraphs {
        let Some(edits) = groups.next_if(|group| group[0].paragraph == paragraph.id) else {
            continue;
        };
        let (text, shifts) = edited_text(&paragraph.text, edits);
        let offset = |source| {
            let index = edits.partition_point(|edit| edit.end <= source);
            let source = edits
                .get(index)
                .map_or(source, |edit| source.min(edit.start));
            source.saturating_add_signed(shifts[index])
        };
        emphasis::remap_text_offsets(paragraph, offset);
        for lock in locks.remove(&paragraph.id).into_iter().flatten() {
            lock.offset = offset(lock.offset);
        }
        if let Some(cursor) = &mut cursor
            && cursor.paragraph == paragraph.id
        {
            cursor.offset = offset(cursor.offset);
        }
        paragraph.text = text;
        paragraph.sync_alternate_dialogue();
    }
    document.saved_cursor_position = cursor;
    Ok(())
}

/// Prepares an export without editing the working document or its undo history.
pub fn export_document(document: &Document) -> Result<Cow<'_, Document>> {
    if !document.writer_preferences.smart_quotes {
        return Ok(Cow::Borrowed(document));
    }
    let mut converted = document.clone();
    normalize_apostrophes(&mut converted)?;
    Ok(Cow::Owned(converted))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::{ExportFormat, ImportFormat};

    #[test]
    fn ellipsis_spacing_depends_on_the_next_visible_letter() {
        let input = "... is not true. Well, I’m pretty sure it isn’t! ... This stays. …  déjà... Éva... 42... \"yes\"... *still*...\nnext";
        let mut doc = Document::default();
        doc.paragraphs[0].text = input.into();
        doc.title_page.title = "Wait… for... Me".into();
        normalize_imported_ellipses(&mut doc).unwrap();
        assert_eq!(
            doc.paragraphs[0].text,
            "...is not true. Well, I’m pretty sure it isn’t! ... This stays. ...déjà... Éva... 42... \"yes\"...*still*...\nnext"
        );
        assert_eq!(doc.title_page.title, "Wait...for... Me");
    }

    #[test]
    fn ellipses_expand_across_import_routes_and_preserve_fdx_emphasis() {
        let xml = r#"<FinalDraft DocumentType="Script"><Content><Paragraph Type="Action"><Text>É… </Text><Text Style="Italic">wait…</Text><Text> now...</Text></Paragraph></Content></FinalDraft>"#;
        let doc = crate::decode_format(ImportFormat::FinalDraft, xml.as_bytes()).unwrap();
        assert_eq!(doc.paragraphs[0].text, "É...*wait...*now...");
        let saved = crate::encode_format(ExportFormat::FinalDraft, &doc).unwrap();
        let saved = std::str::from_utf8(&saved).unwrap();
        assert!(!saved.contains('…'));
        assert!(saved.contains("Style=\"Italic\">wait...</Text>"), "{saved}");

        let scruple = r#"{"format":"Scruple","version":1,"title_page":{"title":"Wait…"}}
{"kind":"Action","text":"É… wait… now...","synopsis":"Then…"}"#;
        let doc = crate::decode(std::path::Path::new("test.scrupule"), scruple.as_bytes()).unwrap();
        assert_eq!(doc.title_page.title, "Wait...");
        assert_eq!(doc.paragraphs[0].synopsis, "Then...");
        assert_eq!(doc.paragraphs[0].text, "É...wait...now...");
        for format in [
            ImportFormat::Fountain,
            ImportFormat::UnformattedText,
            ImportFormat::Markdown,
        ] {
            let doc = crate::decode_format(format, "É… wait… now...".as_bytes()).unwrap();
            assert_eq!(doc.paragraphs[0].text, "É...wait...now...", "{format:?}");
        }
    }

    #[test]
    fn smart_apostrophes_export_text_and_binary_formats_without_editing_the_document() {
        let xml = r#"<FinalDraft DocumentType="Script"><Content><Paragraph Type="Action"><Text>Élise's </Text><Text Style="Italic">quiet entrance</Text><Text> doesn't go unnoticed.</Text></Paragraph></Content></FinalDraft>"#;
        for enabled in [false, true] {
            let mut document = crate::fdx::read(xml).unwrap();
            document.writer_preferences.smart_quotes = enabled;
            document.title_page.title = "Élise's Story".into();
            document.header_footer.header = "Writer's copy".into();
            let id = document.allocate_id().unwrap();
            document.notes.push(scrupulous_studio_doc::Note {
                id,
                paragraph: document.paragraphs[0].id,
                text: "Don't change the style.".into(),
                resolved: false,
            });
            let original = document.clone();
            let expected = if enabled { "Élise’s" } else { "Élise's" };
            for (export, import) in [
                (ExportFormat::FinalDraft, ImportFormat::FinalDraft),
                (ExportFormat::Fountain, ImportFormat::Fountain),
                (ExportFormat::SimplifiedFountain, ImportFormat::Fountain),
                (ExportFormat::Docx, ImportFormat::Docx),
                (
                    ExportFormat::OpenDocumentText,
                    ImportFormat::OpenDocumentText,
                ),
                (ExportFormat::RichText, ImportFormat::RichText),
                (ExportFormat::Html, ImportFormat::Html),
                (ExportFormat::Pdf, ImportFormat::Pdf),
                (ExportFormat::ScrupulousStudio, ImportFormat::AnySupported),
            ] {
                let bytes = crate::encode_format(export, &document).unwrap();
                let decoded = crate::decode_format(import, &bytes).unwrap();
                assert!(
                    decoded.paragraphs.iter().any(|p| p.text.contains(expected)),
                    "{} did not preserve the expected apostrophe: {:?}",
                    export.label(),
                    decoded.paragraphs
                );
                assert_eq!(document, original);
            }
            let exported = export_document(&document).unwrap();
            assert_eq!(
                exported.notes[0].text,
                if enabled {
                    "Don’t change the style."
                } else {
                    "Don't change the style."
                }
            );
            assert_eq!(
                exported.header_footer.header,
                if enabled {
                    "Writer’s copy"
                } else {
                    "Writer's copy"
                }
            );
            let bytes = crate::encode_export(std::path::Path::new("copy.fdx"), &document).unwrap();
            let out = String::from_utf8(bytes).unwrap();
            let middle = out.find(">quiet entrance</Text>").unwrap();
            let start = out[..middle].rfind("<Text ").unwrap();
            assert!(out[start..middle].contains("Style=\"Italic\""));
            assert_eq!(document, original);
        }
    }
}
