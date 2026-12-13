use super::*;
use std::collections::BTreeMap;

pub(super) fn paste(
    d: &mut Document,
    selected: &mut Id,
    id: Id,
    selection: std::ops::Range<usize>,
    replace_all: bool,
    source: &str,
    match_prose: bool,
) -> Result<()> {
    let (start, end) = (selection.start, selection.end);
    let source = scrupulous_switcher::typography::smart_apostrophes(
        source,
        d.writer_preferences.smart_quotes,
    );
    let source = source.as_ref();
    if source.trim().is_empty() {
        return Ok(());
    }
    let fragment = scrupulous_switcher::fountain::read(source)?;
    // A title block or boneyard alone has no screenplay body to insert.
    if fragment
        .paragraphs
        .iter()
        .all(|p| p.text.is_empty() && p.kind != Element::PageBreak)
        && fragment.notes.is_empty()
    {
        return Ok(());
    }
    let id = if replace_all {
        let first = d.paragraphs[0].id;
        let rest: Vec<_> = d.paragraphs.iter().skip(1).map(|p| p.id).collect();
        for id in rest.into_iter().rev() {
            apply(d, selected, Command::Delete { id })?;
        }
        cleanup(d, first, None);
        d.edit_text(first, String::new())?;
        para(d, first)?.omitted = false;
        first
    } else {
        id
    };
    let original = para(d, id)?.clone();
    if original.omitted {
        return Err(Error::Invalid("Cannot paste into an omitted scene".into()));
    }
    let (start, end) = if replace_all { (0, 0) } else { (start, end) };
    if start > end {
        return Err(Error::Invalid("Invalid paste selection".into()));
    }
    let a = byte_offset(&original.text, start)?;
    let b = byte_offset(&original.text, end)?;
    let prefix = &original.text[..a];
    let suffix = &original.text[b..];
    let balanced_prefix = scrupulous_switcher::fountain::selected_text(&original.text, 0, start);
    let balanced_suffix = scrupulous_switcher::clipboard::prepare_suffix(&original.text, end)
        .ok_or_else(|| Error::Invalid("Invalid paste suffix".into()))?;
    let suffix_locks: Vec<_> = d
        .locked_pages
        .iter()
        .enumerate()
        .filter(|(_, lock)| lock.paragraph == id && lock.offset >= end)
        .map(|(i, lock)| (i, lock.offset - end))
        .collect();
    let inline = !replace_all
        && !original.text.is_empty()
        && fragment.paragraphs.len() == 1
        && fragment.paragraphs[0].kind == Element::Action
        && !source.trim_start().starts_with('!');
    let mut bindings = BTreeMap::new();
    let mut after = id;
    let mut reused = false;
    for (i, incoming) in fragment.paragraphs.iter().enumerate() {
        let mut p = incoming.clone();
        p.text = scrupulous_switcher::clipboard::clean_formatted_text(&p.text);
        if inline
            || match_prose
                && p.kind == Element::Action
                && matches!(
                    original.kind,
                    Element::Action | Element::Dialogue | Element::General
                )
        {
            p.kind = original.kind;
        }
        let first = i == 0;
        let last = i + 1 == fragment.paragraphs.len();
        let reuse = first && (prefix.is_empty() || p.kind == original.kind || inline);
        let append_suffix = last && (suffix.is_empty() || p.kind == original.kind || inline);
        let head = if reuse {
            if last { prefix } else { &balanced_prefix }
        } else {
            ""
        };
        let tail = if append_suffix {
            if first { suffix } else { &balanced_suffix.text }
        } else {
            ""
        };
        let surrounding = format!("{head}{tail}");
        let at = head.chars().count();
        let insertion = scrupulous_switcher::clipboard::insert_text(
            &surrounding,
            at,
            at,
            &p.text,
            p.kind != Element::Parenthetical && d.writer_preferences.autocapitalize_first_word,
        )
        .ok_or_else(|| Error::Invalid("Invalid paste insertion point".into()))?;
        let suffix_trimmed = insertion.suffix_trimmed;
        let inserted_end = insertion.cursor;
        let text = insertion.text;
        let new_id = if reuse {
            reused = true;
            // Use the text edit path for revisions and page-lock offsets, while respecting
            // forced Action instead of the automatic scene-heading promotion.
            d.edit_text(id, text)?;
            apply(d, selected, Command::SetKind { id, kind: p.kind })?;
            if prefix.is_empty() && !inline {
                let target = para(d, id)?;
                target.style = p.style;
                target.style_override = p.style_override;
                target.dual = p.dual;
                target.omitted = false;
                if !d.scene_numbers_locked || p.scene_number.is_some() {
                    para(d, id)?.scene_number = p.scene_number.clone();
                }
            }
            id
        } else {
            if first {
                d.edit_text(
                    id,
                    balanced_prefix
                        .trim_end_matches(|ch: char| ch.is_whitespace() && ch != '\n' && ch != '\r')
                        .into(),
                )?;
            }
            p.id = d.allocate_id()?;
            p.text = text;
            if p.kind == Element::SceneHeading && d.scene_numbers_locked && p.scene_number.is_none()
            {
                p.scene_number = Some(inserted_number(d, index(d, after)? + 1));
            }
            if let Some(revision) = d.recording_revision() {
                p.mark_range(0, inserted_end, Some(revision));
            }
            let new_id = p.id;
            let at = index(d, after)? + 1;
            d.paragraphs.insert(at, p);
            new_id
        };
        bindings.insert(incoming.id, new_id);
        after = new_id;
        if last && !suffix.is_empty() {
            let (tail_id, offset, suffix_trimmed) = if append_suffix {
                if first {
                    (new_id, inserted_end, suffix_trimmed)
                } else {
                    (
                        new_id,
                        inserted_end + balanced_suffix.leading_markers,
                        suffix_trimmed + balanced_suffix.removed,
                    )
                }
            } else {
                let mut tail =
                    Paragraph::new(d.allocate_id()?, original.kind, &balanced_suffix.text);
                tail.style = original.style;
                tail.definition = original.definition.clone();
                tail.style_override = original.style_override;
                let tail_id = tail.id;
                let at = index(d, after)? + 1;
                d.paragraphs.insert(at, tail);
                (
                    tail_id,
                    balanced_suffix.leading_markers,
                    balanced_suffix.removed,
                )
            };
            if tail_id != id {
                let source_end = end + suffix_trimmed;
                let target = para(d, tail_id)?;
                let mut old = original.clone();
                old.migrate_revision();
                let copy_len = target.text.chars().count().saturating_sub(offset);
                let styles: Vec<_> = old
                    .style_ranges
                    .iter()
                    .filter_map(|range| range.clipped(source_end..source_end + copy_len, 0))
                    .collect();
                if old.style_override || !styles.is_empty() {
                    target.append_style_ranges(offset, copy_len, old.style, &styles);
                }
                target.revision_ranges.extend(
                    old.revision_ranges
                        .iter()
                        .filter(|range| range.end > source_end)
                        .map(|range| scrupulous_studio_doc::RevisionRange {
                            start: offset + range.start.max(source_end) - source_end,
                            end: offset + range.end - source_end,
                            revision: range.revision,
                        }),
                );
                target.deletion_marks.extend(
                    old.deletion_marks
                        .iter()
                        .filter(|mark| mark.offset >= end)
                        .map(|mark| scrupulous_studio_doc::DeletionMark {
                            offset: offset + mark.offset.saturating_sub(source_end),
                            revision: mark.revision,
                        }),
                );
                for &(i, relative) in &suffix_locks {
                    d.locked_pages[i].paragraph = tail_id;
                    d.locked_pages[i].offset = offset + relative.saturating_sub(suffix_trimmed);
                }
            }
        }
    }
    // A fully replaced element no longer owns comments/tags from its former content.
    if reused && prefix.is_empty() && suffix.is_empty() && !replace_all {
        d.notes.retain(|note| note.paragraph != id);
    }
    for mut note in fragment.notes {
        if let Some(paragraph) = bindings.get(&note.paragraph) {
            note.id = d.allocate_id()?;
            note.paragraph = *paragraph;
            d.notes.push(note);
        }
    }
    *selected = after;
    production_edit::sort_locks(d);
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn smart_formatting_split_keeps_surrounding_styles_revision_ranges_and_locks() {
        let mut document = scrupulous_switcher::fountain::read("!**Before. After.** tail").unwrap();
        document.paragraphs[0].kind = Element::Dialogue;
        let mut session = Session::new(document).unwrap();
        session
            .execute(Command::SetRevisionMode { enabled: true })
            .unwrap();
        let revision = session.document.active_revision.unwrap();
        let start = session.document.paragraphs[0].text.find("After.").unwrap();
        session.document.paragraphs[0].mark_range(start, start + 6, Some(revision));
        session
            .document
            .locked_pages
            .push(scrupulous_studio_doc::LockedPage {
                paragraph: 1,
                offset: start + 2,
                label: "2".into(),
                level: 0,
            });
        let before = session.document.clone();
        session
            .execute(Command::PasteProse {
                id: 1,
                start,
                end: start,
                replace_all: false,
                source: "!*One.*\n\n!*Two.*".into(),
            })
            .unwrap();
        assert_eq!(session.document.paragraphs[0].text, "**Before.** *One.*");
        let tail = &session.document.paragraphs[1];
        assert_eq!(tail.kind, Element::Dialogue);
        assert_eq!(tail.text, "*Two.* **After.** tail");
        let after = tail.text.find("After.").unwrap();
        assert_eq!(tail.revision_for_offset(after), Some(revision));
        assert_eq!(session.document.locked_pages[0].paragraph, tail.id);
        assert_eq!(session.document.locked_pages[0].offset, after + 2);
        assert!(session.undo());
        assert_eq!(session.document, before);
    }

    #[test]
    fn paste_smart_apostrophes_keeps_fountain_styles_notes_and_one_undo_step() {
        for enabled in [false, true] {
            let mut document = scrupulous_switcher::fountain::read("!Before. After.").unwrap();
            document.writer_preferences.smart_quotes = enabled;
            let mut session = Session::new(document).unwrap();
            let original = session.document.clone();
            session
                .execute(Command::PasteFountain {
                    id: session.selected,
                    start: 8,
                    end: 8,
                    replace_all: false,
                    source: "**Élise's coat**\n[[Don't lose this.]]".into(),
                })
                .unwrap();
            assert!(session.document.paragraphs[0].text.contains(if enabled {
                "**Élise’s coat**"
            } else {
                "**Élise's coat**"
            }));
            assert_eq!(
                session.document.notes[0].text,
                if enabled {
                    "Don’t lose this."
                } else {
                    "Don't lose this."
                }
            );
            assert!(session.undo());
            assert_eq!(session.document, original);
            assert!(!session.can_undo());
        }
    }

    #[test]
    fn paste_replaces_unicode_selection_and_is_one_undo_step() {
        let mut session =
            Session::new(scrupulous_switcher::fountain::read("!Café noir.").unwrap()).unwrap();
        let before = session.document.clone();
        let id = session.selected;
        session
            .execute(Command::PasteFountain {
                id,
                start: 5,
                end: 9,
                replace_all: false,
                source: "**crème**".into(),
            })
            .unwrap();
        assert_eq!(session.document.paragraphs[0].text, "Café **crème**.");
        session.undo();
        assert_eq!(session.document, before);
        session.redo();
        assert_eq!(session.document.paragraphs[0].text, "Café **crème**.");
    }

    #[test]
    fn structural_paste_keeps_surrounding_text_and_remaps_metadata() {
        let mut session =
            Session::new(scrupulous_switcher::fountain::read("!Before. After.").unwrap()).unwrap();
        let before = session.document.clone();
        session
            .execute(Command::PasteFountain {
                id: session.selected,
                start: 8,
                end: 8,
                replace_all: false,
                source: ".INT. CAFÉ - DAY #12A#\n\n@MIRA ^\n(softly)\n**Hello.**\n[[Keep this]]"
                    .into(),
            })
            .unwrap();
        let p = &session.document.paragraphs;
        assert_eq!(
            p.iter().map(|p| p.kind).collect::<Vec<_>>(),
            vec![
                Element::Action,
                Element::SceneHeading,
                Element::Character,
                Element::Parenthetical,
                Element::Dialogue,
                Element::Action
            ]
        );
        assert_eq!(p[0].text, "Before.");
        assert_eq!(p[1].scene_number.as_deref(), Some("12A"));
        assert!(p[2].dual);
        assert_eq!(p[4].text, "**Hello.**");
        assert_eq!(p[5].text, "After.");
        assert_eq!(session.document.notes[0].paragraph, p[4].id);
        assert_eq!(session.selected, p[4].id);
        session.undo();
        assert_eq!(session.document, before);
    }

    #[test]
    fn paste_all_retains_title_settings_and_errors_are_atomic() {
        let mut session = Session::new(
            scrupulous_switcher::fountain::read("Title: Original\n\n!Old\n\n!Body").unwrap(),
        )
        .unwrap();
        let before = session.document.clone();
        assert!(
            session
                .execute(Command::PasteFountain {
                    id: session.selected,
                    start: 0,
                    end: 0,
                    replace_all: true,
                    source: format!("Title: {}\n\n!Body", "x".repeat(8193))
                })
                .is_err()
        );
        assert_eq!(session.document, before);
        assert!(!session.can_undo());
        session
            .execute(Command::PasteFountain {
                id: session.selected,
                start: 0,
                end: 0,
                replace_all: true,
                source: "!EXT. THIS STAYS ACTION\n\n@MIRA\nHello.".into(),
            })
            .unwrap();
        assert_eq!(session.document.title_page.title, "Original");
        assert_eq!(session.document.paragraphs.len(), 3);
        assert_eq!(session.document.paragraphs[0].kind, Element::Action);
        session.undo();
        assert_eq!(session.document, before);
    }

    #[test]
    fn structural_paste_preserves_revisions_and_page_locks_on_surrounding_text() {
        for (source, original, insertion, tail_start) in [
            ("@MIRA\nHello.", "!Before. After.", 8, 8),
            ("!First.\n\n!Second.", "!Before. After.", 8, 8),
            ("@MIRA\nHello.", "!Before.   After.", 7, 10),
            ("!First.\n\n!Second.", "!Before.   After.", 7, 10),
        ] {
            let mut session =
                Session::new(scrupulous_switcher::fountain::read(original).unwrap()).unwrap();
            session
                .execute(Command::SetRevisionMode { enabled: true })
                .unwrap();
            let revision = session.document.active_revision.unwrap();
            session.document.paragraphs[0].mark_range(tail_start, tail_start + 6, Some(revision));
            session
                .document
                .locked_pages
                .push(scrupulous_studio_doc::LockedPage {
                    paragraph: 1,
                    offset: tail_start + 2,
                    label: "2".into(),
                    level: 0,
                });
            let before = session.document.clone();
            session
                .execute(Command::PasteFountain {
                    id: 1,
                    start: insertion,
                    end: insertion,
                    replace_all: false,
                    source: source.into(),
                })
                .unwrap();
            let tail = session.document.paragraphs.last().unwrap();
            let start = tail.text.chars().count() - "After.".chars().count();
            assert_eq!(tail.revision_for_offset(start), Some(revision));
            assert_eq!(session.document.locked_pages[0].paragraph, tail.id);
            assert_eq!(session.document.locked_pages[0].offset, start + 2);
            session.undo();
            assert_eq!(session.document, before);
        }
    }
}
