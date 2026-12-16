//! Converts screenplay lines into document paragraphs, preserving wraps and continuations.
mod element_writer;
mod layout;
pub(super) mod treatment;

use super::super::line_layout::is_front_matter_page;
use super::super::model::{ClassifiedLine, LineFragment};
use super::super::screenplay::{
    classify_screenplay_line, inline_parenthetical, is_centered_or_act_break,
    is_character_extension_token, is_scene_heading, is_shot, is_standalone_parenthetical,
    is_transition, normalized_scene_number_token,
};
use super::dual_dialogue::try_import_dual_dialogue;
use crate::Result;
use crate::pdf_import::progress::{
    ImportProgress, PdfImportOutputElement, PdfScreenplayPageStatus,
};
use scrupulous_studio_doc::{Document, Element, Paragraph};

#[cfg(test)]
pub(super) fn import_body_pages(
    doc: &mut Document,
    pages_lines: &[Vec<LineFragment>],
    start_page_idx: usize,
) -> Result<()> {
    import_body_pages_with_trace(doc, pages_lines, start_page_idx, false, None)
}

pub(super) fn import_body_pages_with_trace(
    doc: &mut Document,
    pages_lines: &[Vec<LineFragment>],
    start_page_idx: usize,
    treatment: bool,
    mut progress: Option<&mut ImportProgress<'_>>,
) -> Result<()> {
    // Track state across pages for cross-page paragraph continuation.
    let mut last_character_cue: Option<String> = None;
    let mut parenthetical_left: Option<f32> = None;
    let mut previous_dialogue_left: Option<f32> = None;
    let mut previous_prose_line = None;
    let mut previous_screenplay_line = None;
    let speakers = if treatment {
        Default::default()
    } else {
        layout::speaker_names(pages_lines.get(start_page_idx..).unwrap_or(&[]))
    };

    if let Some(progress) = progress.as_deref_mut() {
        for page_index in 0..start_page_idx.min(pages_lines.len()) {
            progress.screenplay_page(page_index, PdfScreenplayPageStatus::BeforeBodyStart, &[])?;
        }
    }
    for (page_index, page_lines) in pages_lines.iter().enumerate().skip(start_page_idx) {
        if !treatment && is_front_matter_page(page_lines) {
            previous_screenplay_line = None;
            if let Some(progress) = progress.as_deref_mut() {
                progress.screenplay_page(page_index, PdfScreenplayPageStatus::FrontMatter, &[])?;
            }
            continue;
        }
        let page_paragraph_start = doc.paragraphs.len();
        let previous_paragraph = doc
            .paragraphs
            .last()
            .map(|paragraph| (paragraph.id, paragraph.text.clone()));
        if treatment {
            treatment::write_page(doc, page_lines, previous_prose_line)?;
            previous_prose_line = page_lines.last();
            trace_body_page(
                doc,
                page_index,
                page_paragraph_start,
                previous_paragraph,
                &mut progress,
            )?;
            continue;
        }
        let layout = layout::PageLayout::infer_with_speakers(page_lines, &speakers);
        let dialogue_left = layout.as_ref().map(layout::PageLayout::dialogue_left);
        let fallback_action_margin = layout
            .is_none()
            .then(|| layout::action_margin_without_speech(page_lines))
            .flatten();
        if let (Some(previous), Some(current), Some(left)) = (
            previous_dialogue_left,
            dialogue_left,
            parenthetical_left.as_mut(),
        ) && doc
            .paragraphs
            .last()
            .is_some_and(|p| p.kind == Element::Parenthetical && !p.text.ends_with(')'))
        {
            // A scan's crop/offset can shift between pages. Keep wrapped directions
            // aligned relative to the speech column rather than the previous page edge.
            *left += current - previous;
        }
        previous_dialogue_left = dialogue_left;
        let prefix = if doc.paragraphs.is_empty() {
            body_masthead_prefix(doc, page_lines)
        } else {
            0
        };
        let mut rows: Vec<Vec<&LineFragment>> = Vec::new();
        for line in page_lines.iter().skip(prefix) {
            if let Some(last_row) = rows.last_mut()
                && let Some(first_in_row) = last_row.first()
                && (first_in_row.y - line.y).abs() <= 2.2
            {
                last_row.push(line);
            } else {
                rows.push(vec![line]);
            }
        }

        let mut row_idx = 0;
        let mut prev_y: Option<f32> = None;
        let mut prev_x: Option<f32> = None;
        let mut last_written_line = None;
        let dialogue_column = dialogue_left.unwrap_or(180.0);
        while row_idx < rows.len() {
            let row = &rows[row_idx];
            if let Some(next_row_idx) = try_import_dual_dialogue(doc, &rows, row_idx)? {
                prev_y = rows[next_row_idx - 1].last().map(|line| line.y);
                prev_x = None;
                last_character_cue = None;
                parenthetical_left = None;
                last_written_line = None;
                row_idx = next_row_idx;
                continue;
            }

            for line in row {
                let dy = prev_y
                    .map(|previous_y| line.y - previous_y)
                    .unwrap_or(999.0);
                let is_single_spaced = dy > 0.0 && dy <= 16.5;
                let in_speech = last_character_cue.is_some()
                    && doc.paragraphs.last().is_some_and(|p| {
                        matches!(
                            p.kind,
                            Element::Character | Element::Dialogue | Element::Parenthetical
                        )
                    });
                let previous_kind = doc.paragraphs.last().map(|p| p.kind);
                let wraps_page = row_idx == 0
                    && prev_y.is_none()
                    && previous_screenplay_line.is_some_and(|last| layout::wraps_page(last, line));
                let speech_spaced = is_single_spaced
                    || wraps_page && previous_kind == Some(Element::Dialogue)
                    || layout
                        .as_ref()
                        .is_some_and(|layout| layout.speech_continuation(line, dy));
                if let Some(last_paragraph) = doc.paragraphs.last_mut()
                    && last_paragraph.kind == Element::SceneHeading
                    && line.min_x >= 420.0
                    && dy.abs() <= 2.2
                    && let Some(number) = normalized_scene_number_token(&line.text)
                {
                    last_paragraph.scene_number.get_or_insert(number);
                    continue;
                }
                // A printed aside can share a row with its speech. Require the
                // direction indent since dialogue can also quote parentheses.
                if in_speech
                    && speech_spaced
                    && (20.0..=75.0).contains(&(line.min_x - dialogue_column))
                    && let Some((direction, spoken)) = inline_parenthetical(&line.text)
                {
                    for (kind, text) in [
                        (Element::Parenthetical, direction),
                        (Element::Dialogue, spoken),
                    ] {
                        let mut paragraph = Paragraph::new(doc.allocate_id()?, kind, text);
                        line.apply_to(&mut paragraph);
                        doc.paragraphs.push(paragraph);
                    }
                    prev_y = Some(line.y);
                    prev_x = Some(line.min_x);
                    last_written_line = Some(*line);
                    continue;
                }

                let section_letter = (!in_speech || !speech_spaced)
                    && line.text.len() == 1
                    && line.text.bytes().all(|c| c.is_ascii_uppercase())
                    && (210.0..=330.0).contains(&line.min_x)
                    && rows.get(row_idx + 1).is_some_and(|row| {
                        row.first().is_some_and(|next| {
                            matches!(
                                classify_screenplay_line(&next.text, next.min_x),
                                ClassifiedLine::SceneHeading { .. } | ClassifiedLine::Transition(_)
                            )
                        })
                    });
                // OCR can omit the period from the final word of an action sentence,
                // turning "staring into space." into a false standalone SPACE slug.
                let space_continuation = line.text.trim().eq_ignore_ascii_case("SPACE")
                    && is_single_spaced
                    && doc.paragraphs.last().is_some_and(|paragraph| {
                        paragraph.kind == Element::Action
                            && paragraph
                                .text
                                .trim_end()
                                .split_whitespace()
                                .last()
                                .is_some_and(|word| {
                                    matches!(
                                        word.trim_matches(
                                            |character: char| !character.is_alphanumeric()
                                        )
                                        .to_ascii_uppercase()
                                        .as_str(),
                                        "INTO" | "IN" | "OUTER" | "FROM" | "OF" | "THROUGH"
                                    )
                                })
                    });
                let classified = if section_letter {
                    ClassifiedLine::Centered(line.text.clone())
                } else if space_continuation {
                    ClassifiedLine::Action(line.text.clone())
                } else if in_speech
                    && line.min_x >= dialogue_column - 25.0
                    && is_standalone_parenthetical(&line.text)
                {
                    ClassifiedLine::Parenthetical(line.text.clone())
                } else {
                    let original = element_writer::classify_numbered_row(line, row);
                    if line.min_x < dialogue_column - 32.0
                        && matches!(original, ClassifiedLine::Parenthetical(_))
                    {
                        ClassifiedLine::Action(line.text.clone())
                    } else if in_speech
                        && speech_spaced
                        && (line.min_x - dialogue_column).abs() <= 13.0
                        && matches!(
                            original,
                            ClassifiedLine::SceneHeading { .. }
                                | ClassifiedLine::Transition(_)
                                | ClassifiedLine::Centered(_)
                        )
                    {
                        // Words such as "THE END" or "CUT TO:" can be spoken.
                        // A close row in the speech column belongs to the cue.
                        ClassifiedLine::Dialogue(line.text.clone())
                    } else if let Some(layout) = &layout {
                        let original = layout.recover_context(
                            line,
                            original,
                            rows.iter().skip(row_idx + 1).take(8).flatten().copied(),
                            &speakers,
                            in_speech,
                            speech_spaced,
                        );
                        layout.classify(line, original, in_speech, speech_spaced)
                    } else {
                        match original {
                            ClassifiedLine::Dialogue(text)
                                if !in_speech
                                    && fallback_action_margin
                                        .is_some_and(|x| (line.min_x - x).abs() <= 12.0) =>
                            {
                                ClassifiedLine::Action(text)
                            }
                            ClassifiedLine::Character { .. }
                                if !in_speech
                                    && fallback_action_margin
                                        .is_some_and(|x| line.min_x - x >= 55.0)
                                    && doc.paragraphs.last().is_some_and(|paragraph| {
                                        paragraph.kind == Element::Action
                                            && paragraph
                                                .text
                                                .to_ascii_lowercase()
                                                .ends_with("title:")
                                    })
                                    && !rows.get(row_idx + 1).is_some_and(|next| {
                                        next.iter().any(|next| next.y - line.y <= 18.0)
                                    }) =>
                            {
                                ClassifiedLine::Centered(line.text.clone())
                            }
                            _ => original,
                        }
                    }
                };
                if let Some(last_paragraph) = doc.paragraphs.last_mut()
                    && last_paragraph.kind == Element::Parenthetical
                    && !last_paragraph.text.ends_with(')')
                {
                    let continuation =
                        (prev_y.is_some_and(|previous_y| {
                            line.y > previous_y && line.y - previous_y <= 18.0
                        }) || (row_idx == 0 && prev_y.is_none() && parenthetical_left.is_some()))
                            && parenthetical_left.map_or(
                                !matches!(&classified, ClassifiedLine::Dialogue(_)),
                                |left| line.min_x >= left - 12.0,
                            )
                            && !matches!(
                                &classified,
                                ClassifiedLine::Character { .. }
                                    | ClassifiedLine::SceneHeading { .. }
                                    | ClassifiedLine::Transition(_)
                                    | ClassifiedLine::Centered(_)
                            );
                    if continuation {
                        line.append_to(last_paragraph, &line.text);
                        prev_y = Some(line.y);
                        prev_x = Some(line.min_x);
                        last_written_line = Some(*line);
                        continue;
                    }
                    // A lost closing parenthesis must not swallow the speaker's next
                    // dialogue block when its indentation returns to the speech margin.
                    last_paragraph.text.push(')');
                    parenthetical_left = None;
                }
                if matches!(&classified, ClassifiedLine::Parenthetical(_)) {
                    parenthetical_left = Some(line.min_x);
                }
                if let Some(last_paragraph) = doc.paragraphs.last_mut()
                    && last_paragraph.kind == Element::Character
                    && let Some(previous_y) = prev_y
                    && (line.y - previous_y) > 0.0
                    && (line.y - previous_y) <= 16.5
                    && prev_x.is_some_and(|x| line.min_x >= x - 12.0)
                    && is_character_extension_token(&line.text)
                {
                    line.append_to(last_paragraph, &line.text);
                    prev_y = Some(line.y);
                    last_written_line = Some(*line);
                    continue;
                }

                let merge_spacing = is_single_spaced
                    || wraps_page
                        && previous_kind == Some(Element::Action)
                        && matches!(&classified, ClassifiedLine::Action(_))
                    || (in_speech
                        && speech_spaced
                        && matches!(&classified, ClassifiedLine::Dialogue(_)));
                element_writer::write_classified_paragraph(
                    doc,
                    line,
                    classified,
                    merge_spacing,
                    prev_x.is_some_and(|x| {
                        (line.min_x - x).abs() <= 16.0 || x < 85.0 && line.min_x <= 125.0
                    }),
                    &mut last_character_cue,
                    row_idx,
                )?;
                prev_y = Some(line.y);
                prev_x = Some(line.min_x);
                last_written_line = Some(*line);
            }
            row_idx += 1;
        }
        previous_screenplay_line = last_written_line;
        trace_body_page(
            doc,
            page_index,
            page_paragraph_start,
            previous_paragraph,
            &mut progress,
        )?;
    }

    Ok(())
}

fn trace_body_page(
    doc: &Document,
    page_index: usize,
    paragraph_start: usize,
    previous_paragraph: Option<(u64, String)>,
    progress: &mut Option<&mut ImportProgress<'_>>,
) -> Result<()> {
    if let Some(progress) = progress {
        let mut elements = doc.paragraphs[paragraph_start..]
            .iter()
            .map(|paragraph| output_element(paragraph, false))
            .collect::<Vec<_>>();
        if let Some((previous_id, previous_text)) = previous_paragraph
            && let Some(paragraph) = doc.paragraphs.get(paragraph_start.saturating_sub(1))
            && paragraph.id == previous_id
            && paragraph.text != previous_text
        {
            elements.insert(0, output_element(paragraph, true));
        }
        progress.screenplay_page(page_index, PdfScreenplayPageStatus::Body, &elements)?;
    }
    Ok(())
}

fn output_element(
    paragraph: &scrupulous_studio_doc::Paragraph,
    continued_from_previous_page: bool,
) -> PdfImportOutputElement {
    PdfImportOutputElement {
        id: paragraph.id,
        kind: paragraph.kind.label().to_owned(),
        text: paragraph.text.clone(),
        scene_number: paragraph.scene_number.clone(),
        omitted: paragraph.omitted,
        dual: paragraph.dual,
        continued_from_previous_page,
    }
}

fn body_masthead_prefix(doc: &Document, lines: &[LineFragment]) -> usize {
    // Some scans put a handwritten title/credit note above ACT ONE on the first
    // screenplay page. If the note occupies only the top margin, keep it out of the
    // screenplay body while retaining the following structural marker.
    let first_marker = lines
        .iter()
        .enumerate()
        .take_while(|(_, line)| line.y <= 100.0)
        .find(|(_, line)| {
            is_centered_or_act_break(&line.text, line.min_x)
                || is_scene_heading(&line.text)
                || is_shot(&line.text)
                || is_transition(&line.text, line.min_x)
        })
        .map(|(index, _)| index);
    if let Some(index) = first_marker
        && index > 0
        && lines[..index].iter().all(|line| line.y <= 50.0)
    {
        return index;
    }

    let clean = |text: &str| {
        text.trim()
            .trim_end_matches('.')
            .trim_matches(['"', '“', '”', '\''])
            .trim()
            .to_ascii_lowercase()
    };
    if !doc.include_title_page {
        return 0;
    }
    // Scanned title echoes can arrive as several nearly overlapping OCR rows, with
    // punctuation debris before the title. Find the cover title anywhere in the first
    // header band, allowing common typewriter-scan confusions, then discard that prefix
    // only when an act/section marker or transition immediately follows it.
    let Some(title_index) = lines
        .iter()
        .enumerate()
        .take_while(|(_, line)| line.y <= 160.0)
        .find(|(_, line)| {
            line.min_x >= 180.0
                && doc.title_page.title.lines().any(|title| {
                    clean(title) == clean(&line.text) || title_echo_matches(title, &line.text)
                })
        })
        .map(|(index, _)| index)
    else {
        return 0;
    };
    lines
        .iter()
        .enumerate()
        .skip(title_index + 1)
        .take(3)
        .find(|(_, line)| {
            is_centered_or_act_break(&line.text, line.min_x)
                || is_transition(&line.text, line.min_x)
        })
        .map(|(index, _)| index)
        .unwrap_or(0)
}

fn title_echo_matches(title: &str, line: &str) -> bool {
    fn key(text: &str) -> Vec<char> {
        text.chars()
            .filter(|character| character.is_ascii_alphanumeric())
            .map(|character| match character.to_ascii_uppercase() {
                'I' | 'L' | 'T' | '1' | '|' => 'I',
                'O' | '0' => 'O',
                'S' | '5' => 'S',
                character => character,
            })
            .collect()
    }

    let title = key(title);
    let line = key(line);
    title.len() >= 4
        && title.len() == line.len()
        && title
            .iter()
            .zip(line.iter())
            .filter(|(left, right)| **left != **right)
            .count()
            <= 2
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use scrupulous_studio_doc::TextStyle;

    fn line(y: f32, min_x: f32, text: &str) -> LineFragment {
        LineFragment {
            style_ranges: Vec::new(),
            y,
            min_x,
            text: text.into(),
            style: TextStyle::default(),
        }
    }

    #[test]
    fn wrapped_scene_revision_stays_in_the_heading() {
        let pages = vec![vec![
            line(120.0, 130.0, "INT. STATION - NIGHT (NEW"),
            line(132.0, 130.0, "SHOT)"),
            line(156.0, 130.0, "The lights flicker."),
        ]];
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &pages, 0).unwrap();
        assert_eq!(doc.paragraphs[0].kind, Element::SceneHeading);
        assert_eq!(doc.paragraphs[0].text, "INT. STATION - NIGHT (NEW SHOT)");
        assert_eq!(doc.paragraphs[1].kind, Element::Action);
    }

    #[test]
    fn a_period_after_a_cue_extension_does_not_absorb_dialogue() {
        let pages = vec![vec![
            line(636.9, 296.8, "PATTY (cont'd)."),
            line(647.0, 202.0, "Fine."),
            line(658.8, 241.2, "(she reaches for the"),
            line(669.1, 245.0, "bottle)"),
            line(680.4, 201.3, "Give me that... hooch."),
        ]];
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &pages, 0).unwrap();
        assert_eq!(
            doc.paragraphs.iter().map(|p| p.kind).collect::<Vec<_>>(),
            [
                Element::Character,
                Element::Dialogue,
                Element::Parenthetical,
                Element::Dialogue
            ]
        );
        assert_eq!(doc.paragraphs[0].text, "PATTY (cont'd)");
        assert_eq!(doc.paragraphs[1].text, "Fine.");
        assert_eq!(doc.paragraphs[2].text, "(she reaches for the bottle)");
    }

    #[test]
    fn abbreviated_voice_cues_keep_their_extensions() {
        let pages = vec![vec![
            line(100.0, 252.0, "ANNOUNCER (O.S)"),
            line(112.0, 180.0, "Good morning."),
            line(136.0, 252.0, "ANNOUNCER (V.O) (CONT’D)"),
            line(148.0, 180.0, "A reminder."),
            line(172.0, 252.0, "CALLER (ON THE PHONE)"),
            line(184.0, 208.0, "(quietly)"),
            line(196.0, 180.0, "Is anyone there?"),
        ]];
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &pages, 0).unwrap();
        assert_eq!(
            doc.paragraphs
                .iter()
                .map(|p| (p.kind, p.text.as_str()))
                .collect::<Vec<_>>(),
            [
                (Element::Character, "ANNOUNCER (O.S)"),
                (Element::Dialogue, "Good morning."),
                (Element::Character, "ANNOUNCER (V.O) (CONT’D)"),
                (Element::Dialogue, "A reminder."),
                (Element::Character, "CALLER (ON THE PHONE)"),
                (Element::Parenthetical, "(quietly)"),
                (Element::Dialogue, "Is anyone there?"),
            ]
        );
    }

    #[test]
    fn positioned_rows_distinguish_a_scene_number_from_a_year() {
        use super::super::super::line_layout::group_tokens_into_lines;
        use super::super::super::model::TextToken;

        let tokens = [
            (108.0, 80.0, "EXT. HARBOR - 1984"),
            (521.0, 80.0, "12A"),
            (108.0, 92.0, "CUT TO BLACK."),
            (108.0, 116.0, "INT. GATE B12"),
            (108.0, 140.0, "A ferry pulls up to the dock."),
        ]
        .map(|(x, y, text)| TextToken {
            x,
            y,
            text: text.into(),
            char_width: 7.2,
            style: TextStyle::default(),
            geometry: None,
            underlines: Vec::new(),
        });
        let pages = vec![group_tokens_into_lines(tokens.to_vec(), 792.0)];
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &pages, 0).unwrap();
        assert_eq!(doc.paragraphs[0].text, "EXT. HARBOR - 1984");
        assert_eq!(doc.paragraphs[0].scene_number.as_deref(), Some("12A"));
        assert_eq!(doc.paragraphs[1].kind, Element::Transition);
        assert_eq!(doc.paragraphs[2].text, "INT. GATE B12");
        assert_eq!(doc.paragraphs[2].scene_number, None);
    }

    #[test]
    fn directions_at_their_own_indent_stay_outside_the_cue() {
        let pages = vec![vec![
            line(100.0, 252.0, "CALLER (V.O.)"),
            line(112.0, 216.0, "(into phone)"),
            line(124.0, 180.0, "Hello?"),
            line(136.0, 216.0, "(with a pause (listening)) Can you hear me?"),
            line(148.0, 180.0, "Answer if you can."),
            line(172.0, 108.0, "(She hangs up.)"),
        ]];
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &pages, 0).unwrap();
        assert_eq!(
            doc.paragraphs
                .iter()
                .map(|p| (p.kind, p.text.as_str()))
                .collect::<Vec<_>>(),
            [
                (Element::Character, "CALLER (V.O.)"),
                (Element::Parenthetical, "(into phone)"),
                (Element::Dialogue, "Hello?"),
                (Element::Parenthetical, "(with a pause (listening))"),
                (Element::Dialogue, "Can you hear me? Answer if you can."),
                (Element::Action, "(She hangs up.)"),
            ]
        );
    }

    #[test]
    fn established_cue_with_trailing_period_requires_speech_below_it() {
        let pages = vec![vec![
            line(100.0, 252.0, "SPEAKER"),
            line(112.0, 180.0, "I was here earlier."),
            line(136.0, 252.0, "SPEAKER"),
            line(148.0, 180.0, "I am still here."),
            line(172.0, 108.0, "She puts down her cup."),
            line(196.0, 252.0, "SPEAKER."),
            line(208.0, 208.0, "(quietly)"),
            line(220.0, 180.0, "Can we talk?"),
            line(244.0, 252.0, "SPEAKER."),
            line(268.0, 108.0, "She looks away."),
        ]];
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &pages, 0).unwrap();
        assert_eq!(doc.paragraphs[5].kind, Element::Character);
        assert_eq!(doc.paragraphs[5].text, "SPEAKER.");
        assert_eq!(doc.paragraphs[6].kind, Element::Parenthetical);
        assert_eq!(doc.paragraphs[7].kind, Element::Dialogue);
        assert_eq!(doc.paragraphs[8].kind, Element::Action);
        assert_eq!(doc.paragraphs[8].text, "SPEAKER.");
    }

    #[test]
    fn end_markers_keep_their_printed_alignment() {
        use scrupulous_studio_doc::TitleAlignment;

        let pages = vec![vec![
            line(100.0, 108.0, "INT. RESTAURANT - NIGHT"),
            line(124.0, 108.0, "She closes the door."),
            line(148.0, 265.0, "END OF ACT ONE"),
            line(172.0, 461.4, "THE END"),
        ]];
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &pages, 0).unwrap();
        assert_eq!(doc.paragraphs[2].kind, Element::Centered);
        assert_eq!(doc.paragraphs[3].kind, Element::Centered);
        assert_eq!(
            doc.element_format(&doc.paragraphs[2]).alignment,
            TitleAlignment::Center
        );
        let ending = doc.element_format(&doc.paragraphs[3]);
        assert_eq!(ending.alignment, TitleAlignment::Right);
        assert_eq!(
            ending.right,
            doc.element_definition(Element::Transition.label())
                .unwrap()
                .right
        );
    }

    #[test]
    fn missing_closing_parenthesis_stops_at_the_dialogue_margin() {
        let pages = vec![vec![
            line(100.0, 300.0, "MORGAN"),
            line(112.0, 245.0, "(denial system beginning"),
            line(124.0, 245.0, "to kick in"),
            line(136.0, 205.0, "Those things do not belong to me."),
        ]];
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &pages, 0).unwrap();
        assert_eq!(doc.paragraphs.len(), 3);
        assert_eq!(doc.paragraphs[1].kind, Element::Parenthetical);
        assert_eq!(
            doc.paragraphs[1].text,
            "(denial system beginning to kick in)"
        );
        assert_eq!(doc.paragraphs[2].kind, Element::Dialogue);
    }

    #[test]
    fn unclosed_inline_direction_does_not_swallow_speech() {
        let pages = vec![vec![
            line(100.0, 300.0, "SPEAKER (whispering"),
            line(112.0, 180.0, "Please listen."),
        ]];
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &pages, 0).unwrap();
        assert_eq!(doc.paragraphs.len(), 3);
        assert_eq!(doc.paragraphs[1].kind, Element::Parenthetical);
        assert_eq!(doc.paragraphs[1].text, "(whispering)");
        assert_eq!(doc.paragraphs[2].kind, Element::Dialogue);
        assert!(!is_character_extension_token(
            "(CONT'D). Fine. (she reaches for the bottle)"
        ));
    }

    #[test]
    fn wrapped_parenthetical_after_cue_uses_context_beyond_the_usual_margin() {
        let pages = vec![vec![
            line(100.0, 252.0, "BRIAN"),
            line(112.0, 260.0, "(staring out his"),
            line(124.0, 260.0, "window)"),
            line(136.0, 180.0, "A normal family."),
        ]];
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &pages, 0).unwrap();
        assert_eq!(doc.paragraphs.len(), 3);
        assert_eq!(doc.paragraphs[1].kind, Element::Parenthetical);
        assert_eq!(doc.paragraphs[1].text, "(staring out his window)");
        assert_eq!(doc.paragraphs[2].kind, Element::Dialogue);
    }

    #[test]
    fn initial_series_and_episode_masthead_are_not_speakers_or_action() {
        let mut doc = Document::default();
        doc.paragraphs.clear();
        doc.include_title_page = true;
        doc.title_page.title = "EXAMPLE SERIES\n\"Pilot\"".into();
        let pages = vec![vec![
            line(80.0, 274.0, "EXAMPLE SERIES"),
            line(104.0, 264.0, "“Episode #101”"),
            line(128.0, 280.0, "ACT ONE"),
            line(152.0, 108.0, "FADE IN:"),
            line(176.0, 108.0, "EXT. SCHOOL - DAY"),
        ]];
        import_body_pages(&mut doc, &pages, 0).unwrap();
        assert_eq!(doc.paragraphs.len(), 3);
        assert_eq!(doc.paragraphs[0].kind, Element::Centered);
        assert!(doc.characters().is_empty());
        assert_eq!(
            body_masthead_prefix(
                &doc,
                &[
                    line(80.0, 252.0, "EXAMPLE SERIES"),
                    line(92.0, 180.0, "A real line of dialogue.")
                ]
            ),
            0
        );
        assert_eq!(
            body_masthead_prefix(
                &doc,
                &[line(80.0, 281.0, "“Pilot”"), line(104.0, 280.0, "ACT ONE")]
            ),
            1
        );
    }

    #[test]
    fn continued_cue_keeps_the_first_dialogue_row_on_the_next_page() {
        let pages = vec![
            vec![
                line(680.0, 252.0, "SPEAKER"),
                line(692.0, 180.0, "Before the break."),
            ],
            vec![
                line(80.0, 252.0, "SPEAKER (CONT'D)"),
                line(92.0, 180.0, "First resumed line."),
                line(104.0, 180.0, "Second resumed line."),
            ],
        ];
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &pages, 0).unwrap();
        assert_eq!(doc.paragraphs.len(), 2);
        assert_eq!(doc.paragraphs[0].text, "SPEAKER");
        assert_eq!(
            doc.paragraphs[1].text,
            "Before the break. First resumed line. Second resumed line."
        );
    }

    #[test]
    fn continued_cue_keeps_a_resumed_parenthetical_and_a_different_speaker() {
        let pages = vec![
            vec![
                line(680.0, 252.0, "SPEAKER"),
                line(692.0, 180.0, "Before the break."),
            ],
            vec![
                line(80.0, 252.0, "SPEAKER (CONT'D)"),
                line(92.0, 210.0, "(quietly)"),
                line(104.0, 180.0, "After the break."),
            ],
            vec![
                line(80.0, 252.0, "OTHER (CONT'D)"),
                line(92.0, 180.0, "Another speaker."),
            ],
        ];
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &pages, 0).unwrap();
        assert_eq!(doc.paragraphs[2].kind, Element::Parenthetical);
        assert_eq!(doc.paragraphs[2].text, "(quietly)");
        assert_eq!(doc.paragraphs[3].text, "After the break.");
        assert_eq!(doc.paragraphs[4].kind, Element::Character);
        assert_eq!(doc.paragraphs[4].text, "OTHER (CONT'D)");
        assert_eq!(doc.paragraphs[5].text, "Another speaker.");
    }

    #[test]
    fn continued_cue_preserves_a_changed_voice_or_an_inline_direction() {
        let pages = vec![
            vec![
                line(680.0, 252.0, "SPEAKER (O.S.)"),
                line(692.0, 180.0, "Before the break."),
            ],
            vec![
                line(80.0, 252.0, "SPEAKER (O.S.) (CONT’D)"),
                line(92.0, 180.0, "Same voice."),
            ],
            vec![
                line(80.0, 252.0, "SPEAKER (V.O.) (CONT'D)"),
                line(92.0, 180.0, "Different voice."),
            ],
            vec![
                line(80.0, 252.0, "SPEAKER (CONT'D) (to the room)"),
                line(92.0, 180.0, "New direction."),
            ],
        ];
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &pages, 0).unwrap();
        assert_eq!(
            doc.paragraphs
                .iter()
                .map(|paragraph| (paragraph.kind, paragraph.text.as_str()))
                .collect::<Vec<_>>(),
            [
                (Element::Character, "SPEAKER (O.S.)"),
                (Element::Dialogue, "Before the break. Same voice."),
                (Element::Character, "SPEAKER (V.O.) (CONT'D)"),
                (Element::Dialogue, "Different voice."),
                (Element::Character, "SPEAKER (CONT'D)"),
                (Element::Parenthetical, "(to the room)"),
                (Element::Dialogue, "New direction."),
            ]
        );
    }

    #[test]
    fn long_left_cue_does_not_mix_right_column_speech_into_left_dialogue() {
        use super::super::super::line_layout::group_tokens_into_lines;
        use super::super::super::model::TextToken;
        let tokens = [
            (117.0, 80.0, "CHORUS OF MARCHING CHILDREN"),
            (391.0, 80.0, "SPEAKER (CONT'D)"),
            (108.0, 92.0, "Left speech begins"),
            (333.0, 92.0, "Right speech begins"),
            (108.0, 104.0, "and ends here."),
            (333.0, 104.0, "and continues"),
            (333.0, 116.0, "on its own."),
            (108.0, 140.0, "The next action paragraph."),
        ]
        .into_iter()
        .map(|(x, y, text)| TextToken {
            geometry: None,
            underlines: Vec::new(),
            x,
            y,
            text: text.into(),
            char_width: 7.2,
            style: TextStyle {
                italic: true,
                ..TextStyle::default()
            },
        })
        .collect();
        let pages = vec![group_tokens_into_lines(tokens, 792.0)];
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &pages, 0).unwrap();
        assert_eq!(doc.paragraphs.len(), 5);
        assert_eq!(doc.paragraphs[0].kind, Element::Character);
        assert_eq!(doc.paragraphs[1].text, "Left speech begins and ends here.");
        assert_eq!(doc.paragraphs[2].kind, Element::Character);
        assert!(doc.paragraphs[2].dual);
        assert_eq!(
            doc.paragraphs[3].text,
            "Right speech begins and continues on its own."
        );
        assert!(doc.paragraphs[3].style.italic);
        assert_eq!(doc.paragraphs[4].kind, Element::Action);
    }
    fn shifted_page() -> Vec<LineFragment> {
        vec![
            line(80.0, 143.0, "A man waits outside."),
            line(92.0, 143.0, "The rain hits the pavement."),
            line(104.0, 143.0, "A light flickers above him."),
            line(128.0, 328.0, "SPEAKER"),
            line(140.0, 243.0, "Listen."),
            line(152.0, 243.0, "THIS IS NOT OVER"),
            line(164.0, 286.0, "(quietly)"),
            line(176.0, 243.0, "Until you answer."),
            line(200.0, 143.0, "He closes the window."),
            line(224.0, 328.0, "OTHER"),
            line(236.0, 243.0, "Then wait."),
        ]
    }

    fn sitcom_page() -> Vec<LineFragment> {
        vec![
            line(80.0, 82.0, "THE GUEST ENTERS THE KITCHEN."),
            line(92.0, 82.0, "SHE OPENS THE REFRIGERATOR."),
            line(116.0, 226.0, "HOST"),
            line(140.0, 140.0, "You have come to the right place."),
            line(164.0, 140.0, "(LAUGHS) We have everything."),
            line(188.0, 226.0, "GUEST (O.S.)"),
            line(212.0, 140.0, "THAT IS WHAT I HEARD"),
            line(236.0, 140.0, "before I saw the kitchen."),
            line(260.0, 82.0, "THE HOST CLOSES THE DOOR."),
            line(284.0, 82.0, "THE GUEST WAITS."),
            line(308.0, 226.0, "HOST"),
            line(332.0, 140.0, "I can explain."),
        ]
    }

    #[test]
    fn sitcom_cues_and_double_spaced_speech_use_their_own_columns() {
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &[sitcom_page()], 0).unwrap();
        assert_eq!(
            doc.paragraphs.iter().map(|p| p.kind).collect::<Vec<_>>(),
            [
                Element::Action,
                Element::Character,
                Element::Dialogue,
                Element::Character,
                Element::Dialogue,
                Element::Action,
                Element::Action,
                Element::Character,
                Element::Dialogue,
            ]
        );
        assert_eq!(doc.paragraphs[1].text, "HOST");
        assert_eq!(
            doc.paragraphs[2].text,
            "You have come to the right place. (LAUGHS) We have everything."
        );
        assert_eq!(
            doc.paragraphs[4].text,
            "THAT IS WHAT I HEARD before I saw the kitchen."
        );
        assert_eq!(doc.paragraphs[5].text, "THE HOST CLOSES THE DOOR.");
        assert_eq!(doc.paragraphs[6].text, "THE GUEST WAITS.");
    }

    #[test]
    fn sparse_sitcom_pages_use_known_speakers_and_their_own_page_offsets() {
        let first = vec![
            line(80.0, 231.0, "HOST (V.O.)"),
            line(104.0, 145.0, "The story begins here."),
            line(128.0, 145.0, "It is quite a story."),
            line(152.0, 87.0, "THE DOOR OPENS."),
        ];
        let last = vec![
            line(80.0, 219.0, "HOST"),
            line(104.0, 133.0, "This is how it ends."),
            line(128.0, 133.0, "(BEAT) Or so I thought."),
            line(152.0, 77.0, "THE DOOR CLOSES."),
        ];
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &[first, sitcom_page(), last], 0).unwrap();
        assert_eq!(doc.paragraphs[0].kind, Element::Character);
        assert_eq!(doc.paragraphs[0].text, "HOST (V.O.)");
        assert_eq!(
            doc.paragraphs[1].text,
            "The story begins here. It is quite a story."
        );
        assert_eq!(
            doc.paragraphs[doc.paragraphs.len() - 3].kind,
            Element::Character
        );
        assert_eq!(
            doc.paragraphs[doc.paragraphs.len() - 2].kind,
            Element::Dialogue
        );
        assert_eq!(doc.paragraphs.last().unwrap().kind, Element::Action);
    }

    #[test]
    fn uppercase_action_and_ambiguous_columns_do_not_establish_speakers() {
        let page = vec![
            line(80.0, 82.0, "A GUEST ENTERS"),
            line(104.0, 82.0, "THE HOST WAITS"),
            line(128.0, 226.0, "KITCHEN"),
            line(152.0, 140.0, "The refrigerator stands open."),
            line(176.0, 330.0, "BEDROOM"),
            line(200.0, 245.0, "The light is on."),
        ];
        assert!(layout::PageLayout::infer(&page).is_none());
        assert!(layout::speaker_names(&[page]).is_empty());
    }

    #[test]
    fn learned_columns_keep_wide_speech_and_shifted_left_action_separate() {
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &[shifted_page()], 0).unwrap();
        assert_eq!(
            doc.paragraphs.iter().map(|p| p.kind).collect::<Vec<_>>(),
            [
                Element::Action,
                Element::Character,
                Element::Dialogue,
                Element::Parenthetical,
                Element::Dialogue,
                Element::Action,
                Element::Character,
                Element::Dialogue,
            ]
        );
        assert_eq!(doc.paragraphs[2].text, "Listen. THIS IS NOT OVER");
        assert_eq!(doc.paragraphs[5].text, "He closes the window.");
    }

    #[test]
    fn indented_stage_direction_without_a_speaker_stays_action() {
        let mut page = shifted_page();
        page.insert(3, line(116.0, 243.0, "A taped notice covers the glass."));
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &[page], 0).unwrap();
        assert!(
            doc.paragraphs
                .iter()
                .any(|p| p.kind == Element::Action && p.text.contains("A taped notice"))
        );
        assert!(
            doc.paragraphs
                .iter()
                .all(|p| p.kind != Element::Dialogue || !p.text.contains("A taped notice"))
        );
    }

    #[test]
    fn learned_columns_preserve_structural_blocks_and_ordinary_native_margins() {
        let mut page = shifted_page();
        page.insert(8, line(188.0, 243.0, "ANGLE ON THE DOOR"));
        page.insert(9, line(194.0, 243.0, "A shadow appears in the glass."));
        let mut native = shifted_page();
        for line in &mut native {
            line.min_x -= 63.0;
        }
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &[page, native], 0).unwrap();
        assert!(
            doc.paragraphs
                .iter()
                .any(|p| p.kind == Element::Shot && p.text.contains("ANGLE ON THE DOOR"))
        );
        assert!(
            doc.paragraphs
                .iter()
                .any(|p| p.kind == Element::Action && p.text.contains("A shadow appears"))
        );
        assert_eq!(
            doc.paragraphs
                .iter()
                .filter(|p| p.kind == Element::Dialogue && p.text == "Listen. THIS IS NOT OVER")
                .count(),
            2
        );
    }

    #[test]
    fn known_mixed_case_and_damaged_cues_keep_the_following_speech() {
        let mut first = shifted_page();
        first.extend([
            line(260.0, 328.0, "GUY 1"),
            line(272.0, 243.0, "Wait here."),
            line(296.0, 328.0, "GUY 1"),
            line(308.0, 243.0, "I will return."),
        ]);
        let mut second = shifted_page();
        second.extend([
            line(260.0, 328.0, "Guy 1"),
            line(272.0, 243.0, "A third line."),
            line(296.0, 280.0, "i SPEAKER"),
            line(308.0, 243.0, "Still speaking."),
            line(332.0, 328.0, "SPEAKER an"),
            line(344.0, 286.0, "(to the other man)"),
            line(356.0, 243.0, "A final line."),
        ]);
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &[first, second], 0).unwrap();
        for text in ["A third line.", "Still speaking.", "A final line."] {
            assert!(
                doc.paragraphs
                    .iter()
                    .any(|p| p.kind == Element::Dialogue && p.text == text),
                "{text}"
            );
        }
        assert!(
            doc.paragraphs
                .iter()
                .any(|p| p.kind == Element::Character && p.text == "i SPEAKER")
        );
    }

    #[test]
    fn damaged_and_page_wrapped_directions_do_not_end_a_speech() {
        let mut first = shifted_page();
        first.extend([
            line(260.0, 328.0, "SPEAKER"),
            line(272.0, 286.0, "oblivious)"),
            line(284.0, 243.0, "Before the break."),
            line(296.0, 286.0, "(starts to speak,"),
        ]);
        let mut second = shifted_page();
        second.insert(0, line(56.0, 286.0, "then...)"));
        second.insert(1, line(68.0, 243.0, "After the break."));
        for line in &mut second {
            line.min_x -= 14.0;
        }
        let mut doc = Document::default();
        doc.paragraphs.clear();
        import_body_pages(&mut doc, &[first, second], 0).unwrap();
        assert!(
            doc.paragraphs
                .iter()
                .any(|p| p.kind == Element::Parenthetical && p.text == "(oblivious)")
        );
        assert!(doc.paragraphs.iter().any(
            |p| p.kind == Element::Parenthetical && p.text == "(starts to speak, then...)"
        ));
        assert!(
            doc.paragraphs
                .iter()
                .any(|p| p.kind == Element::Dialogue && p.text == "After the break.")
        );
    }
}
