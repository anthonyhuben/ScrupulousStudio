use super::super::line_layout::is_front_matter_page;
use super::super::model::LineFragment;
use super::super::screenplay::{
    is_centered_or_act_break, is_character_cue_line, is_scene_heading, is_shot, is_transition,
};
use super::super::title_page::{
    extract_title_page, find_date_in_str, has_readable_title_text, has_title_page_credit,
};
use scrupulous_studio_doc::Document;
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn find_body_start(page_lines: &[Vec<LineFragment>], doc: &mut Document) -> usize {
    let mut start_page_idx = 0;
    let mut has_extracted_title = false;
    let mut fallback_body_idx = None;
    let mut found_script_start = false;

    for (idx, lines) in page_lines.iter().enumerate() {
        if is_front_matter_page(lines) {
            start_page_idx = idx + 1;
            continue;
        }
        let has_scene_heading = lines.iter().any(|line| is_scene_heading(&line.text));
        let has_shot_or_transition = lines
            .iter()
            .any(|line| is_shot(&line.text) || is_transition(&line.text, line.min_x));
        let title_page_credit = idx == 0 && has_title_page_credit(lines);
        let has_script_start = has_scene_heading
            || (!title_page_credit && (has_shot_or_transition || has_dialogue_opening(lines)));
        if has_script_start {
            start_page_idx = idx;
            found_script_start = true;
            break;
        }
        if idx == 0 && is_company_masthead_cover(lines) {
            // Production logos are often emitted as a dozen disconnected text fragments.
            // They are a cover sheet, not the screenplay title; let the next front-matter
            // page provide the title and writer instead.
            start_page_idx = 1;
            continue;
        }
        // A title-only cover can precede a production note or the first script page.
        // Keep the existing single-page fallback when there is no later content.
        let title_only_cover = idx == 0
            && matches!(lines.as_slice(), [line] if is_isolated_cover_title(line))
            && page_lines[1..].iter().any(|page| !page.is_empty());
        if !has_extracted_title && (lines.len() >= 2 || title_only_cover) {
            if !has_meaningful_title(&doc.title_page.title) {
                clear_unreadable_title_fields(doc);
            }
            extract_title_page(lines, doc);
            has_extracted_title = has_meaningful_title(&doc.title_page.title);
            start_page_idx = idx + 1;
        } else if has_extracted_title {
            // Keep a fallback body page in case this PDF has no recognizable scene headings.
            fallback_body_idx.get_or_insert(idx);
        } else if idx > 0 {
            fallback_body_idx.get_or_insert(idx);
        }
    }
    if !found_script_start && let Some(fallback_idx) = fallback_body_idx {
        start_page_idx = fallback_idx;
    }
    refine_title_from_running_headers(page_lines, start_page_idx, doc);
    start_page_idx
}

fn is_isolated_cover_title(line: &LineFragment) -> bool {
    (165.0..=385.0).contains(&line.min_x)
        && (160.0..=560.0).contains(&line.y)
        && line.text.chars().count() <= 80
        && line
            .text
            .chars()
            .filter(|c| c.is_alphabetic())
            .take(4)
            .count()
            == 4
        && !line.text.trim_end().ends_with(['.', '!', '?', ':'])
        && has_readable_title_text(&line.text)
}

/// Some scripts open on dialogue or an unnumbered visual before the first slugline.
/// Require repeated cue/speech geometry so a centered cover credit cannot start the body.
pub(super) fn has_dialogue_opening(lines: &[LineFragment]) -> bool {
    let pairs = lines
        .windows(2)
        .filter(|pair| {
            let (cue, speech) = (&pair[0], &pair[1]);
            (180.0..=400.0).contains(&cue.min_x)
                && is_character_cue_line(&cue.text)
                && (120.0..=270.0).contains(&speech.min_x)
                && (35.0..=130.0).contains(&(cue.min_x - speech.min_x))
                && (0.0..=30.0).contains(&(speech.y - cue.y))
                && speech.y > cue.y
                && speech.text.chars().filter(|c| c.is_lowercase()).count() >= 3
        })
        .count();
    pairs >= 2
}

fn is_company_masthead_cover(lines: &[LineFragment]) -> bool {
    if has_title_page_credit(lines) {
        return false;
    }
    let company_lines = lines
        .iter()
        .filter(|line| {
            let text = line.text.to_ascii_lowercase();
            [
                "entertainment",
                "production",
                "productions",
                "pictures",
                "studios",
                "studio",
                "network",
                "films",
            ]
            .iter()
            .any(|marker| {
                text.split(|ch: char| !ch.is_ascii_alphanumeric())
                    .any(|w| w == *marker)
            })
        })
        .map(|line| line.y)
        .collect::<Vec<_>>();
    if company_lines.is_empty() {
        return false;
    }
    let visible_brand_text = lines
        .iter()
        .filter(|line| {
            line.y <= 580.0
                && line
                    .text
                    .chars()
                    .filter(|character| character.is_alphabetic())
                    .count()
                    >= 4
        })
        .collect::<Vec<_>>();
    !visible_brand_text.is_empty()
        && visible_brand_text.iter().all(|line| {
            let company_label = {
                let text = line.text.to_ascii_lowercase();
                [
                    "entertainment",
                    "production",
                    "productions",
                    "pictures",
                    "studios",
                    "studio",
                    "network",
                    "films",
                ]
                .iter()
                .any(|marker| {
                    text.split(|ch: char| !ch.is_ascii_alphanumeric())
                        .any(|word| word == *marker)
                })
            };
            company_label
                || (line.text.trim().chars().all(|character| {
                    !character.is_lowercase()
                        && (character.is_alphanumeric() || character.is_whitespace())
                }) && company_lines
                    .iter()
                    .any(|company_y| (line.y - company_y).abs() <= 60.0))
        })
}

/// Remove labels that repeat in the running header area across a substantial share of the
/// screenplay pages. Page numbers and draft stamps are filtered earlier; this catches the
/// remaining series and episode labels common in television PDFs.
pub(super) fn remove_repeated_running_headers(
    pages: &mut [Vec<LineFragment>],
    body_start: usize,
    document_title: &str,
) {
    let body_page_count = pages
        .iter()
        .skip(body_start)
        .filter(|page| !page.is_empty() && !is_front_matter_page(page))
        .count();
    let minimum_page_count = match body_page_count {
        0..=1 => return,
        2..=3 => 2,
        4..=6 => 3,
        count => (count * 2).div_ceil(5).max(3),
    };
    let known_title_labels = document_title
        .lines()
        .flat_map(|line| {
            let whole_line = compact_header_text(line);
            let words = line
                .split(|character: char| !character.is_ascii_alphanumeric())
                .map(compact_header_text);
            std::iter::once(whole_line).chain(words)
        })
        .filter(|line| line.len() >= 4)
        .collect::<BTreeSet<_>>();

    let mut observations = BTreeMap::<String, Vec<(f32, f32, bool)>>::new();
    for page in pages.iter().skip(body_start) {
        if page.is_empty() || is_front_matter_page(page) {
            continue;
        }
        let mut seen_on_page = BTreeSet::new();
        for line in page {
            if line.y > 132.0 || is_running_header_content(line) {
                continue;
            }
            let label = header_label(line);
            let (key, production) = running_header_key(line);
            let title_match = known_title_labels.contains(&key);
            let label_words = label.split_whitespace().count();
            let sentence_like = label.trim().ends_with(['.', ',', '?', '!', ';', ':']);
            if !(4..=90).contains(&key.len())
                || (!title_match
                    && !production
                    && (body_page_count == 2 || label_words > 10 || sentence_like))
                || !seen_on_page.insert(key.clone())
            {
                continue;
            }
            observations
                .entry(key)
                .or_default()
                .push((line.min_x, line.y, production));
        }
    }

    let mut repeated = BTreeMap::new();
    for (key, entries) in observations {
        let title_match = known_title_labels.contains(&key);
        let mut clusters = Vec::new();
        for &(anchor_x, anchor_y, production) in &entries {
            let required = if title_match || production {
                2
            } else {
                minimum_page_count
            };
            // Act and revision fields change the length of centered headers.
            let x_tolerance = if production { 108.0 } else { 54.0 };
            let pages_in_cluster = entries
                .iter()
                .filter(|&&(x, y, other)| {
                    production == other
                        && (x - anchor_x).abs() <= x_tolerance
                        && (y - anchor_y).abs() <= 20.0
                })
                .take(required)
                .count();
            if pages_in_cluster >= required {
                clusters.push((anchor_x, anchor_y, production));
            }
        }
        if !clusters.is_empty() {
            repeated.insert(key, clusters);
        }
    }

    if repeated.is_empty() {
        return;
    }
    for page in pages.iter_mut().skip(body_start) {
        if page.is_empty() || is_front_matter_page(page) {
            continue;
        }
        let likely_character_cues = page
            .iter()
            .enumerate()
            .map(|(index, line)| is_likely_character_cue(page, index, line))
            .collect::<Vec<_>>();
        let mut line_index = 0;
        page.retain(|line| {
            let index = line_index;
            line_index += 1;
            if line.y > 132.0 || is_running_header_content(line) {
                return true;
            }
            let (key, production) = running_header_key(line);
            likely_character_cues[index]
                || !repeated.get(&key).is_some_and(|positions| {
                    let x_tolerance = if production { 108.0 } else { 54.0 };
                    positions.iter().any(|(x, y, anchor_is_production)| {
                        production == *anchor_is_production
                            && (line.min_x - x).abs() <= x_tolerance
                            && (line.y - y).abs() <= 20.0
                    })
                })
        });
    }
}

fn running_header_key(line: &LineFragment) -> (String, bool) {
    let label = header_label(line);
    if line.y <= 65.0
        && let Some(title) = production_header_title(label)
    {
        (compact_header_text(title), true)
    } else {
        (compact_header_text(label), false)
    }
}

/// A production header can vary by act, draft date, and revision color on adjacent pages.
/// Use its printed title when the suffix contains corroborating production fields.
fn production_header_title(text: &str) -> Option<&str> {
    text.match_indices(['-', '–', '—'])
        .find_map(|(index, dash)| {
            let (title, suffix) = (&text[..index], &text[index + dash.len()..]);
            if !title.ends_with(char::is_whitespace) || !suffix.starts_with(char::is_whitespace) {
                return None;
            }
            let suffix = suffix.trim();
            let first_field = suffix.split(['–', '—']).next()?.split(" - ").next()?.trim();
            let is_section = is_centered_or_act_break(first_field, 250.0);
            let starts_with_date = find_date_in_str(first_field).is_some();
            let has_revision_color = suffix
                .split(|c: char| !c.is_ascii_alphabetic())
                .any(|word| {
                    matches!(
                        word.to_ascii_uppercase().as_str(),
                        "WHITE"
                            | "BLUE"
                            | "PINK"
                            | "YELLOW"
                            | "GREEN"
                            | "GOLD"
                            | "GOLDENROD"
                            | "BUFF"
                            | "SALMON"
                            | "CHERRY"
                            | "REVISED"
                            | "RESHOOTS"
                            | "DRAFT"
                    )
                });
            (find_date_in_str(suffix).is_some()
                && (is_section || starts_with_date && has_revision_color))
                .then_some(title.trim_end())
        })
}

fn header_label(line: &LineFragment) -> &str {
    if line.y <= 75.0 {
        without_header_page_number(&line.text).unwrap_or(&line.text)
    } else {
        &line.text
    }
}

fn without_header_page_number(text: &str) -> Option<&str> {
    let (label, number) = text.trim().rsplit_once(char::is_whitespace)?;
    let number = number.trim_end_matches('.');
    let digits = number.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let label = label.trim_end();
    (!label.ends_with(['.', ','])
        && (1..=4).contains(&digits.len())
        && number.len() - digits.len() <= 1
        && digits.bytes().all(|c| c.is_ascii_digit()))
    .then_some(label.strip_suffix(" Page").unwrap_or(label))
}

/// A running header can be printed above the same page's treatment title block.
pub(super) fn treatment_cover_lines(
    cover: &[LineFragment],
    later: &[Vec<LineFragment>],
) -> Vec<LineFragment> {
    cover
        .iter()
        .cloned()
        .filter_map(|mut line| {
            if line.y <= 75.0
                && let Some(label) = without_header_page_number(&line.text)
            {
                let key = compact_header_text(label);
                let repeats = later
                    .iter()
                    .filter(|page| {
                        page.iter().take_while(|next| next.y <= 75.0).any(|next| {
                            without_header_page_number(&next.text).is_some()
                                && running_header_key(next).0 == key
                        })
                    })
                    .take(2)
                    .count();
                if repeats >= 2 {
                    if line.min_x < 150.0 && cover.iter().any(|other| other.min_x >= 170.0) {
                        return None;
                    }
                    line.replace_text(label.to_owned());
                }
            }
            Some(line)
        })
        .collect()
}

fn is_likely_character_cue(page: &[LineFragment], index: usize, line: &LineFragment) -> bool {
    if !(180.0..=400.0).contains(&line.min_x) || !is_character_cue_line(&line.text) {
        return false;
    }
    page.iter().skip(index + 1).take(3).any(|next| {
        (0.0..=38.0).contains(&(next.y - line.y))
            && (135.0..=240.0).contains(&next.min_x)
            && !is_running_header_content(next)
            && !is_character_cue_line(&next.text)
    })
}

fn is_running_header_content(line: &LineFragment) -> bool {
    is_scene_heading(&line.text)
        || is_shot(&line.text)
        || is_transition(&line.text, line.min_x)
        || is_centered_or_act_break(&line.text, line.min_x)
}

fn compact_header_text(text: &str) -> String {
    text.chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .map(|character| character.to_ascii_uppercase())
        .collect()
}

/// Use repeated page headers to recover a title containing unreadable cover fragments.
/// A readable multiline cover remains authoritative even if headers use only its subtitle.
fn refine_title_from_running_headers(
    page_lines: &[Vec<LineFragment>],
    body_start: usize,
    doc: &mut Document,
) {
    let Some(cover) = page_lines.first() else {
        return;
    };
    if !has_title_page_credit(cover)
        || doc.title_page.title.is_empty()
        || doc.title_page.title.lines().all(has_readable_title_text)
    {
        return;
    }

    let repeated_title_lines = doc
        .title_page
        .title
        .lines()
        .map(str::trim)
        .filter(|line| compact_title(line).chars().count() >= 8)
        .filter(|title_line| {
            let key = compact_title(title_line);
            page_lines
                .iter()
                .skip(body_start)
                .filter(|page| {
                    page.iter().any(|line| {
                        line.y < 140.0 && compact_title(&line.text).contains(key.as_str())
                    })
                })
                .take(2)
                .count()
                >= 2
        })
        .collect::<Vec<_>>();

    if !repeated_title_lines.is_empty() {
        doc.title_page.title = repeated_title_lines.join("\n");
    }
}

fn compact_title(text: &str) -> String {
    text.chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .map(|character| character.to_ascii_uppercase())
        .collect()
}

fn has_meaningful_title(title: &str) -> bool {
    title != "Untitled Screenplay" && has_readable_title_text(title)
}

fn clear_unreadable_title_fields(doc: &mut Document) {
    doc.title_page.title.clear();
    doc.title_page.credit.clear();
    doc.title_page.author.clear();
    doc.title_page.source.clear();
    doc.title_page.draft_date.clear();
    doc.title_page.contact.clear();
    doc.include_title_page = false;
}

#[cfg(test)]
mod tests {
    use super::find_body_start;
    use crate::pdf_import::model::LineFragment;
    use scrupulous_studio_doc::{Document, TextStyle};

    fn line(y: f32, text: &str) -> LineFragment {
        LineFragment {
            style_ranges: Vec::new(),
            y,
            min_x: 180.0,
            style: TextStyle::default(),
            text: text.into(),
        }
    }

    #[test]
    fn keeps_dialogue_before_the_first_conventional_slugline() {
        let placed = |y, x, text: &str| LineFragment {
            min_x: x,
            ..line(y, text)
        };
        let pages = vec![
            vec![
                line(200.0, "SAMPLE SERIES"),
                line(240.0, "Written by"),
                line(260.0, "A Writer"),
            ],
            vec![
                placed(80.0, 90.0, "A phone rings in the dark."),
                placed(104.0, 252.0, "VOICE"),
                placed(116.0, 180.0, "Please leave a message."),
                placed(140.0, 252.0, "CALLER"),
                placed(152.0, 180.0, "Are you there?"),
            ],
            vec![line(100.0, "INT. ROOM - DAY")],
        ];
        let mut doc = Document::default();
        assert_eq!(find_body_start(&pages, &mut doc), 1);
        assert_eq!(doc.title_page.title, "SAMPLE SERIES");
    }

    #[test]
    fn preserves_a_centered_title_only_cover_before_a_production_note() {
        let pages = vec![
            vec![line(390.0, "THE SIGNAL ROOM")],
            vec![line(190.0, "A note on production:")],
            vec![line(90.0, "INT. LAB - NIGHT")],
        ];
        let mut doc = Document::default();
        assert_eq!(find_body_start(&pages, &mut doc), 2);
        assert_eq!(doc.title_page.title, "THE SIGNAL ROOM");
        assert!(doc.include_title_page);
    }

    #[test]
    fn running_headers_do_not_replace_a_readable_multiline_cover_title() {
        let pages = vec![
            vec![
                line(260.0, "EXAMPLE SERIES:"),
                line(284.0, "THE RETURN"),
                line(320.0, "\"Pilot\""),
                line(356.0, "Written by"),
                line(392.0, "A Writer"),
            ],
            vec![line(60.0, "THE RETURN"), line(100.0, "INT. ROOM - DAY")],
            vec![line(60.0, "THE RETURN"), line(100.0, "INT. HALL - DAY")],
        ];
        let mut doc = Document::default();
        assert_eq!(find_body_start(&pages, &mut doc), 1);
        assert_eq!(
            doc.title_page.title,
            "EXAMPLE SERIES:\nTHE RETURN\n\"Pilot\""
        );
    }

    #[test]
    fn skips_set_list_and_omitted_location_note_even_with_scene_heading_prefixes() {
        let pages = vec![
            vec![
                line(100.0, "EXAMPLE SERIES"),
                line(200.0, "Written by"),
                line(220.0, "A Writer"),
            ],
            vec![
                line(100.0, "Set List"),
                line(120.0, "INT. WAREHOUSE"),
                line(140.0, "EXT. WAREHOUSE/LOADING DOCK"),
            ],
            vec![
                line(100.0, "OMITTED:"),
                line(120.0, "INT. OLD SCHOOL"),
                line(140.0, "(CHANGED TO EXT. UNDERPASS)"),
            ],
            vec![line(100.0, "1 EXT. SCHOOL - DAY 1")],
        ];
        let mut doc = Document::default();
        assert_eq!(find_body_start(&pages, &mut doc), 3);
        assert!(!crate::pdf_import::line_layout::is_front_matter_page(&[
            line(100.0, "12 OMITTED 12"),
            line(124.0, "13 EXT. SCHOOL - DAY 13")
        ]));
    }

    #[test]
    fn skips_short_cast_and_set_headers_without_hiding_a_title_named_cast() {
        let pages = vec![
            vec![
                line(200.0, "CAST"),
                line(300.0, "Written by"),
                line(320.0, "A Writer"),
            ],
            vec![
                line(100.0, "CAST"),
                line(120.0, "ALICE"),
                line(140.0, "GUEST CAST"),
                line(160.0, "BOB"),
                line(200.0, "SETS"),
                line(220.0, "INTERIORS"),
                line(240.0, "EXTERIORS"),
            ],
            vec![line(100.0, "ACT ONE"), line(140.0, "INT. ROOM - DAY")],
        ];
        let mut doc = Document::default();
        assert_eq!(find_body_start(&pages, &mut doc), 2);
        assert_eq!(doc.title_page.title, "CAST");
        assert!(!crate::pdf_import::line_layout::is_front_matter_page(
            &pages[0]
        ));
    }

    #[test]
    fn skips_prose_page_and_uses_the_next_title_page() {
        let pages = vec![
            vec![
                line(100.0, "A Short Note"),
                line(
                    120.0,
                    "This letter contains information about the project and its story.",
                ),
                line(
                    140.0,
                    "It is prose that should not be mistaken for screenplay title metadata.",
                ),
                line(
                    160.0,
                    "The following page contains the actual title and writing credit.",
                ),
            ],
            vec![
                line(100.0, "SAMPLE SCREENPLAY"),
                line(200.0, "Written by"),
                line(220.0, "A Writer"),
            ],
            vec![line(100.0, "INT. ROOM - DAY")],
        ];
        let mut document = Document::default();

        let body_start = find_body_start(&pages, &mut document);

        assert_eq!(body_start, 2);
        assert_eq!(document.title_page.title, "SAMPLE SCREENPLAY");
        assert_eq!(document.title_page.author, "A Writer");
    }

    #[test]
    fn all_caps_title_starting_with_on_is_not_a_shot_when_credits_follow() {
        let pages = vec![
            vec![
                line(293.0, "ON BECOMING A GOD"),
                line(318.0, "IN CENTRAL FLORIDA"),
                line(370.0, "Written by"),
                line(406.0, "Robert Funke & Matt Lutsky"),
            ],
            vec![line(80.0, "INT. AAA OFFICES - DAY")],
        ];
        let mut document = Document::default();

        let body_start = find_body_start(&pages, &mut document);

        assert_eq!(body_start, 1);
        assert_eq!(
            document.title_page.title,
            "ON BECOMING A GOD\nIN CENTRAL FLORIDA"
        );
        assert_eq!(document.title_page.credit, "Written by");
        assert_eq!(document.title_page.author, "Robert Funke & Matt Lutsky");
    }

    #[test]
    fn nearby_author_identifies_a_misspelled_cover_credit() {
        let pages = vec![
            vec![
                line(340.0, "ON THE RUN"),
                line(387.0, "WRITEN BY"),
                line(412.0, "A SAMPLE WRITER"),
            ],
            vec![line(81.0, "INT. ROOM - DAY")],
        ];
        let mut document = Document::default();
        assert_eq!(find_body_start(&pages, &mut document), 1);
        assert_eq!(document.title_page.title, "ON THE RUN");
        assert_eq!(document.title_page.credit, "WRITEN BY");
        assert_eq!(document.title_page.author, "A SAMPLE WRITER");

        let mut document = Document::default();
        let pages = vec![
            vec![line(340.0, "WRITEN BY"), line(412.0, "AN UNTOLD STORY")],
            vec![line(81.0, "INT. ROOM - DAY")],
        ];
        assert_eq!(find_body_start(&pages, &mut document), 1);
        assert_eq!(document.title_page.title, "WRITEN BY\nAN UNTOLD STORY");
        assert!(document.title_page.author.is_empty());
    }
}
