#![allow(clippy::unwrap_used)]
use crate::*;
use scrupulous_studio_doc::{
    DeletionMark, Paragraph, RevisionDisplay, RevisionRange, TitleAlignment,
};

fn fixture() -> Document {
    let mut doc = Document {
        paragraphs: vec![
            Paragraph::new(1, Element::SceneHeading, "INT. STRAßE 漢字 - DAY"),
            Paragraph::new(
                2,
                Element::Action,
                "Café 👩🏽‍🚀 Straße e\u{301}. A repeated word word. ".repeat(35),
            ),
            Paragraph::new(3, Element::Character, "MIRA"),
            Paragraph::new(4, Element::Parenthetical, "(quietly)"),
            Paragraph::new(
                5,
                Element::Dialogue,
                "Straße. 漢字. We have time to finish this sentence. ".repeat(30),
            ),
            Paragraph::new(6, Element::Character, "LEE"),
            Paragraph::new(7, Element::Dialogue, "Another sentence. ".repeat(20)),
            Paragraph::new(8, Element::PageBreak, ""),
            Paragraph::new(9, Element::SceneHeading, "EXT. STRAßE - NIGHT"),
        ],
        next_id: 100,
        show_scene_numbers: true,
        ..Default::default()
    };
    doc.standard_revision_sets().unwrap();
    doc.revisions[0].full_draft = true;
    doc.revisions[2].full_draft = true;
    doc.active_revision = Some(doc.revisions[3].id);
    let ids: Vec<_> = doc.revisions.iter().map(|r| r.id).collect();
    for p in &mut doc.paragraphs {
        let len = p.text.chars().count();
        p.revision = Some(ids[3]);
        p.revision_ranges = (0..len)
            .step_by(5)
            .enumerate()
            .map(|(i, start)| RevisionRange {
                start,
                end: (start + 3).min(len),
                revision: ids[i % 3],
            })
            .collect();
        p.deletion_marks = vec![DeletionMark {
            offset: len,
            revision: ids[4],
        }];
    }
    doc
}

/// Independent glyph-by-glyph reference for the run builder replaced by this optimization.
fn assert_reference(doc: &Document) {
    let layout = paginate(doc);
    for page in &layout.pages {
        for line in &page.lines {
            let expected = if line.generated {
                vec![LineRun {
                    style: None,
                    text: line.text.clone(),
                    revision: None,
                }]
            } else {
                let p = doc.paragraph(line.paragraph).unwrap();
                let dm = display_map(doc, p);
                let chars: Vec<_> = dm.text.chars().collect();
                let map = dm
                    .map
                    .unwrap_or_else(|| (0..p.text.chars().count()).collect());
                let from = map.partition_point(|source| *source < line.source_start);
                let needle: Vec<_> = line.text.chars().collect();
                let start = chars[from..]
                    .windows(needle.len().max(1))
                    .position(|text| text == needle)
                    .map_or(from, |offset| from + offset);
                let mut expected: Vec<LineRun> = Vec::new();
                for (index, c) in line.text.chars().enumerate() {
                    let source = map.get(start + index).copied().unwrap_or(line.source_start);
                    let revision = p
                        .revision_for_offset(source)
                        .filter(|id| doc.visible_revision(*id, page.revision));
                    if let Some(run) = expected.last_mut().filter(|run| run.revision == revision) {
                        run.text.push(c);
                    } else {
                        expected.push(LineRun {
                            style: None,
                            text: c.to_string(),
                            revision,
                        });
                    }
                }
                let mut ids: Vec<_> = p
                    .revision_ranges
                    .iter()
                    .filter(|range| range.start < line.source_end && range.end > line.source_start)
                    .map(|range| range.revision)
                    .collect();
                let len = p.text.chars().count();
                ids.extend(
                    p.deletion_marks
                        .iter()
                        .filter(|mark| {
                            mark.offset >= line.source_start
                                && (mark.offset < line.source_end
                                    || line.source_end == len && mark.offset == line.source_end)
                        })
                        .map(|mark| mark.revision),
                );
                ids.extend(p.revision);
                ids.sort_unstable();
                ids.dedup();
                ids.retain(|id| doc.visible_revision(*id, page.revision));
                assert_eq!(line.revisions, ids);
                expected
            };
            assert_eq!(
                line.runs, expected,
                "paragraph {}: {:?}",
                line.paragraph, line.text
            );
        }
    }
}

#[test]
fn revision_runs_preserve_unicode_expansions_justification_and_dual_dialogue() {
    let mut doc = fixture();
    doc.element_definitions
        .iter_mut()
        .find(|d| d.name == "Action")
        .unwrap()
        .alignment = TitleAlignment::Justify;
    doc.revision_settings.display = RevisionDisplay::All;
    assert_reference(&doc);
    doc.paragraphs[5].dual = true;
    assert_reference(&doc);
}

#[test]
fn revision_runs_preserve_all_visibility_modes_and_full_draft_boundaries() {
    let mut doc = fixture();
    for active in [None, Some(doc.revisions[0].id), Some(doc.revisions[4].id)] {
        doc.active_revision = active;
        for display in [
            RevisionDisplay::None,
            RevisionDisplay::Active,
            RevisionDisplay::All,
            RevisionDisplay::Collated,
            RevisionDisplay::SinceFullDraft,
        ] {
            doc.revision_settings.display = display;
            assert_reference(&doc);
        }
    }
}

#[test]
fn revision_runs_preserve_locked_splits_omissions_and_empty_lines() {
    let mut doc = fixture();
    doc.revision_settings.display = RevisionDisplay::All;
    doc.locked_pages.push(scrupulous_studio_doc::LockedPage {
        paragraph: 5,
        offset: 17,
        label: "2".into(),
        level: 0,
    });
    doc.paragraphs[8].omitted = true;
    doc.paragraphs[1].text.push_str("\n\n");
    assert_reference(&doc);
    for p in &mut doc.paragraphs {
        p.revision_ranges.clear();
    }
    assert_reference(&doc);
}
