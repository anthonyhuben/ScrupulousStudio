#![allow(clippy::unwrap_used)]

use super::*;
use scrupulous_studio_doc::{LockedPage, Paper, Paragraph};

fn fixture() -> Document {
    let mut doc = Document {
        paragraphs: vec![
            Paragraph::new(1, Element::SceneHeading, "INT. STRAßE - DAY"),
            Paragraph::new(
                2,
                Element::Action,
                "A short sentence. A longer sentence fills the room. ".repeat(45),
            ),
            Paragraph::new(3, Element::Character, "MIRA"),
            Paragraph::new(4, Element::Parenthetical, "(quietly)"),
            Paragraph::new(
                5,
                Element::Dialogue,
                "First. This speech needs several lines to finish. ".repeat(30),
            ),
            Paragraph::new(6, Element::Character, "LEE"),
            Paragraph::new(
                7,
                Element::Dialogue,
                "漢字 👩🏽‍🚀 e\u{301}. Another sentence. ".repeat(20),
            ),
            Paragraph::new(8, Element::SceneHeading, "EXT. STATION - NIGHT"),
            Paragraph::new(9, Element::Action, "The train arrives.\n\nShe waits."),
        ],
        next_id: 20,
        ..Default::default()
    };
    doc.paragraphs[5].dual = true;
    doc
}

fn assert_fresh(doc: &Document, cache: &mut PaginationCache) {
    assert_eq!(cache.paginate(doc), paginate(doc));
}

#[test]
fn unchanged_paragraphs_reuse_analysis_and_removed_entries_are_released() {
    let mut doc = fixture();
    let mut cache = PaginationCache::default();
    assert_fresh(&doc, &mut cache);
    let action = Arc::clone(&cache.paragraphs[&2].prepared);
    let speech = Arc::clone(&cache.paragraphs[&5].prepared);
    assert_fresh(&doc, &mut cache);
    assert!(Arc::ptr_eq(&action, &cache.paragraphs[&2].prepared));
    assert!(Arc::ptr_eq(&speech, &cache.paragraphs[&5].prepared));

    doc.paragraphs[4].text.push_str(" A different ending.");
    assert_fresh(&doc, &mut cache);
    assert!(Arc::ptr_eq(&action, &cache.paragraphs[&2].prepared));
    assert!(!Arc::ptr_eq(&speech, &cache.paragraphs[&5].prepared));

    doc.paragraphs.retain(|p| p.id != 5);
    assert_fresh(&doc, &mut cache);
    assert!(!cache.paragraphs.contains_key(&5));
    doc.paragraphs[0].omitted = true;
    assert_fresh(&doc, &mut cache);
    assert!(!cache.paragraphs.contains_key(&7));

    // A new document may reuse identifiers, with entirely different contents.
    assert_fresh(&Document::new_novel(), &mut cache);
    assert!(cache.paragraphs.len() < doc.paragraphs.len());
}

#[test]
fn cached_layout_tracks_formatting_page_geometry_locks_and_revisions() {
    let mut doc = fixture();
    let mut cache = PaginationCache::default();
    assert_fresh(&doc, &mut cache);
    doc.paper = Paper::A4;
    assert_fresh(&doc, &mut cache);
    doc.show_scene_numbers = true;
    doc.scene_number_settings.right = 5.0;
    assert_fresh(&doc, &mut cache);
    doc.writer_preferences.scene_heading_spacing = 1;
    doc.writer_preferences.underline_scene_headings = true;
    assert_fresh(&doc, &mut cache);

    let dialogue = doc
        .element_definitions
        .iter_mut()
        .find(|d| d.name == "Dialogue")
        .unwrap();
    dialogue.uppercase = true;
    dialogue.right = 5.0;
    dialogue.font_size = 14.0;
    dialogue.first_line_indent = 0.4;
    assert_fresh(&doc, &mut cache);
    doc.locked_pages.push(LockedPage {
        paragraph: 5,
        offset: 13,
        label: "2".into(),
        level: 0,
    });
    assert_fresh(&doc, &mut cache);
    doc.locked_pages[0].offset = 37;
    doc.locked_pages[0].label = "2A".into();
    assert_fresh(&doc, &mut cache);
    doc.locked_pages.clear();
    assert_fresh(&doc, &mut cache);

    doc.standard_revision_sets().unwrap();
    doc.revision_settings.enabled = true;
    doc.edit_text(5, "A newly revised speech. ".repeat(80))
        .unwrap();
    assert_fresh(&doc, &mut cache);
    doc.revision_settings.display = scrupulous_studio_doc::RevisionDisplay::All;
    assert_fresh(&doc, &mut cache);
}

#[test]
fn sentence_reflow_is_recomputed_for_page_placement_and_speaker_changes() {
    let mut doc = fixture();
    doc.paragraphs[5].dual = false;
    let mut cache = PaginationCache::default();
    assert_fresh(&doc, &mut cache);
    // Move the unchanged speech through every possible row at a page boundary.
    for lines in 1..60 {
        doc.paragraphs[1].text = vec!["FILL"; lines].join("\n");
        assert_fresh(&doc, &mut cache);
    }
    doc.more_continues.dialogue_more = false;
    assert_fresh(&doc, &mut cache);
    doc.paragraphs[2].kind = Element::Action;
    assert_fresh(&doc, &mut cache);
    doc.paragraphs[2].kind = Element::Character;
    doc.paragraphs[5].dual = true;
    assert_fresh(&doc, &mut cache);
}

#[test]
fn novel_indent_and_custom_pagination_rules_invalidate_wrapping() {
    let mut doc = Document::new_novel();
    doc.paragraphs = vec![Paragraph::new(
        1,
        Element::Action,
        "“Quoted words.” Another sentence. ".repeat(60),
    )];
    doc.paragraphs[0].definition = Some("First Paragraph".into());
    let mut cache = PaginationCache::default();
    assert_fresh(&doc, &mut cache);
    doc.element_definitions
        .iter_mut()
        .find(|d| d.name == "Body Text")
        .unwrap()
        .first_line_indent = 1.0;
    assert_fresh(&doc, &mut cache);
    doc.paragraphs[0].text = "Unquoted words. Another sentence. ".repeat(60);
    assert_fresh(&doc, &mut cache);
    doc.element_definitions
        .iter_mut()
        .find(|d| d.name == "First Paragraph")
        .unwrap()
        .paginate_as = Element::Dialogue;
    assert_fresh(&doc, &mut cache);
}

fn reference_sentence_groups(rows: &[SourceRow], cuts: &[usize]) -> Vec<Range<usize>> {
    if rows.is_empty() {
        return Vec::new();
    }
    let mut groups = Vec::new();
    let mut start = 0;
    for &cut in cuts {
        // If a wrapped display line already contains text from the next
        // sentence, keep that sentence attached to the line instead of
        // creating a page-break boundary inside it.
        if rows
            .iter()
            .any(|row| row.1 < cut && row.1 + row.0.chars().count() > cut)
        {
            continue;
        }
        let end = rows
            .iter()
            .enumerate()
            .skip(start)
            .find(|(_, row)| row.1 < cut && row.2 >= cut)
            .map_or(rows.len(), |(row, _)| row + 1);
        if end > start {
            groups.push(start..end);
            start = end;
        }
    }
    if start < rows.len() {
        groups.push(start..rows.len());
    }
    groups
}

#[test]
fn indexed_sentence_boundaries_match_the_original_row_scan() {
    for text in [
        "",
        "First. Second! Last?",
        "Dr. Lee waits. Then leaves.",
        "Straße. ßtraße! ſhe waits.",
        "漢字。 👩🏽‍🚀! e\u{301}. Another sentence.",
        "First.\n\nSecond. Final sentence without punctuation",
    ] {
        for uppercase in [false, true] {
            let mut doc = Document::default();
            doc.paragraphs[0] = Paragraph::new(1, Element::Action, text.repeat(6));
            doc.element_definitions
                .iter_mut()
                .find(|f| f.name == "Action")
                .unwrap()
                .uppercase = uppercase;
            let p = &doc.paragraphs[0];
            let cuts = sentence_cut_positions(&p.text);
            for columns in 1..80 {
                let rows = source_rows_with_locks(&doc, p, columns, columns, &[]);
                assert_eq!(
                    sentence_groups_for_cuts(&rows, &cuts),
                    reference_sentence_groups(&rows, &cuts),
                    "text={text:?}, uppercase={uppercase}, columns={columns}"
                );
            }
        }
    }
}
