//! Reconstruct prose treatments and beat outlines using their printed paragraph geometry.
use super::super::front_matter::has_dialogue_opening;
use super::element_writer::write_classified_paragraph;
use crate::Result;
use crate::pdf_import::model::{ClassifiedLine, LineFragment};
use crate::pdf_import::screenplay::{
    classify_screenplay_line, is_centered_or_act_break, is_scene_heading,
    normalized_scene_number_token, parse_scene_heading, split_inline_location,
};
use crate::pdf_import::title_page::{
    extract_title_page, find_date_in_str, has_readable_title_text, is_cover_credit_line,
    is_outline_label,
};
use scrupulous_studio_doc::{Document, Element};

pub(in crate::pdf_import::import) fn opening(
    pages: &[Vec<LineFragment>],
) -> Option<(usize, usize)> {
    let (page_index, page) = pages
        .iter()
        .enumerate()
        .find(|(_, page)| !page.is_empty())?;
    let body_start = page.iter().position(|line| {
        (line.y >= 63.0
            && is_prose(line)
            && !is_outline_label(&line.text)
            && !is_cover_credit_line(&line.text))
            || beat_label(&line.text).is_some()
            || is_act(line)
            || is_scene_heading(&line.text)
    })?;
    let cover = &page[..body_start];
    let has_outline_label = cover.iter().any(|line| is_outline_label(&line.text));
    let has_title_block = cover.iter().any(|line| {
        (170.0..=365.0).contains(&line.min_x)
            && line.text.chars().count() <= 65
            && has_readable_title_text(&line.text)
    });
    let uncredited_prose = body_start == 0
        && pages
            .iter()
            .flatten()
            .all(|line| !is_scene_heading(&line.text));
    (page[body_start].y <= 325.0
        && (has_outline_label || has_title_block || uncredited_prose)
        && page[body_start..]
            .iter()
            .filter(|line| is_prose(line))
            .take(6)
            .count()
            == 6
        && !pages
            .iter()
            .skip(page_index)
            .any(|page| has_dialogue_opening(page)))
    .then_some((page_index, body_start))
}

fn is_prose(line: &LineFragment) -> bool {
    (45.0..=155.0).contains(&line.min_x)
        && line.text.chars().count() >= 32
        && line
            .text
            .chars()
            .filter(|c| c.is_lowercase())
            .take(12)
            .count()
            == 12
}

fn is_act(line: &LineFragment) -> bool {
    let upper = line.text.trim().to_ascii_uppercase();
    is_centered_or_act_break(&upper, line.min_x)
        && !["PART ", "EPISODE ", "CHAPTER "]
            .iter()
            .any(|prefix| upper.starts_with(prefix))
}

fn beat_label(text: &str) -> Option<(&str, &str)> {
    let (marker, rest) = text.split_once(char::is_whitespace)?;
    let number = marker.strip_suffix(['.', ')'])?;
    (number.len() <= 4
        && number.starts_with(|c: char| c.is_ascii_digit())
        && normalized_scene_number_token(number).is_some())
    .then_some((number, rest.trim_start()))
}

pub(in crate::pdf_import::import) fn extract_cover(lines: &[LineFragment], doc: &mut Document) {
    let standalone_name = lines.windows(2).enumerate().find_map(|(i, pair)| {
        let (name, date) = (&pair[0], &pair[1]);
        let cover_byline = name.min_x >= 370.0
            || i.checked_sub(1)
                .is_some_and(|previous| is_outline_label(&lines[previous].text));
        let words = name.text.split_whitespace().collect::<Vec<_>>();
        let plausible_name = (2..=4).contains(&words.len())
            && !is_cover_credit_line(&name.text)
            && words.iter().all(|word| {
                word.starts_with(char::is_uppercase)
                    && word
                        .chars()
                        .all(|c| c.is_alphabetic() || matches!(c, '.' | '-' | '\'' | '’'))
                    && (word.ends_with('.') || word.chars().any(char::is_lowercase))
            });
        (cover_byline
            && plausible_name
            && (0.0..=24.0).contains(&(date.y - name.y))
            && find_date_in_str(&date.text).is_some_and(|date_text| date.text.trim() == date_text))
        .then_some(i)
    });
    if let Some(index) = standalone_name {
        let mut cover = lines.to_vec();
        let author = cover.remove(index).text;
        extract_title_page(&cover, doc);
        if doc.title_page.author.is_empty() {
            doc.title_page.author = author;
        }
    } else {
        extract_title_page(lines, doc);
    }
}

pub(super) fn write_page(
    doc: &mut Document,
    lines: &[LineFragment],
    previous_page_end: Option<&LineFragment>,
) -> Result<()> {
    let prose = lines
        .iter()
        .filter(|line| is_prose(line))
        .collect::<Vec<_>>();
    let mut lengths = prose
        .iter()
        .map(|line| line.text.chars().count())
        .collect::<Vec<_>>();
    lengths.sort_unstable();
    let full_line = lengths.get(lengths.len() * 3 / 4).copied().unwrap_or(60);
    let mut gaps = lines
        .windows(2)
        .filter(|pair| is_prose(&pair[0]) || is_prose(&pair[1]))
        .map(|pair| pair[1].y - pair[0].y)
        .filter(|gap| (7.0..=38.0).contains(gap))
        .collect::<Vec<_>>();
    gaps.sort_by(f32::total_cmp);
    let leading = gaps.get(gaps.len() / 2).copied().unwrap_or(14.0);
    let margin = prose
        .iter()
        .map(|line| line.min_x)
        .reduce(f32::min)
        .unwrap_or(90.0);
    let mut previous = previous_page_end;
    let mut cue = None;
    for (index, line) in lines.iter().enumerate() {
        if let Some((heading, action)) = inline_scene(line) {
            for classified in [heading, ClassifiedLine::Action(action.to_owned())] {
                write_classified_paragraph(doc, line, classified, false, false, &mut cue, index)?;
            }
            previous = Some(line);
            continue;
        }
        let classified = classify(line);
        let continues = matches!(classified, ClassifiedLine::Action(_))
            && beat_label(&line.text).is_none()
            && !is_separator(line)
            && previous.is_some_and(|last| {
                if is_separator(last) {
                    return false;
                }
                let same_column = (line.min_x - last.min_x).abs() <= 8.0;
                let indented_start = line.min_x > last.min_x + 10.0
                    && !beat_label(&last.text).is_some_and(|_| line.min_x - last.min_x <= 48.0);
                let ends_sentence = last
                    .text
                    .trim_end_matches(['"', '”', ')'])
                    .ends_with(['.', '?', '!']);
                if index == 0 {
                    (line.min_x - margin).abs() <= 8.0
                        && (0.0..=132.0).contains(&line.y)
                        && !ends_sentence
                        && last.text.chars().count() >= full_line * 2 / 3
                        && doc
                            .paragraphs
                            .last()
                            .is_some_and(|p| p.kind == Element::Action)
                } else {
                    (2.2..=leading * 1.35).contains(&(line.y - last.y))
                        && !indented_start
                        && !(same_column
                            && ends_sentence
                            && last.text.chars().count() < full_line / 2)
                }
            });
        write_classified_paragraph(doc, line, classified, continues, false, &mut cue, index)?;
        previous = Some(line);
    }
    Ok(())
}

fn inline_scene(line: &LineFragment) -> Option<(ClassifiedLine, &str)> {
    let text = line.text.trim();
    let beat = beat_label(text);
    let (heading, action) = split_inline_location(beat.map_or(text, |(_, text)| text))?;
    let (_, heading, omitted) = parse_scene_heading(heading).or_else(|| {
        // A return to an established location can be written as RESUME INT./EXT.
        let (resume, location) = heading.split_once(' ')?;
        if !resume.eq_ignore_ascii_case("resume") {
            return None;
        }
        let (_, location, omitted) = parse_scene_heading(location)?;
        Some((None, format!("{resume} {location}"), omitted))
    })?;
    let scene_num = beat.and_then(|(number, _)| normalized_scene_number_token(number));
    Some((
        ClassifiedLine::SceneHeading {
            scene_num,
            heading,
            omitted,
        },
        action,
    ))
}

fn is_separator(line: &LineFragment) -> bool {
    line.text
        .trim()
        .chars()
        .all(|c| matches!(c, '-' | '–' | '—' | '*' | ' '))
}

fn classify(line: &LineFragment) -> ClassifiedLine {
    let text = line.text.trim();
    let beat = beat_label(text);
    let heading = beat.map_or(text, |(_, text)| text);
    let numbered_heading;
    let classified = if let Some((number, heading)) = beat
        && !heading.chars().any(char::is_lowercase)
    {
        numbered_heading = format!("{number} {heading}");
        classify_screenplay_line(&numbered_heading, line.min_x)
    } else {
        classify_screenplay_line(heading, line.min_x)
    };
    match classified {
        classified @ (ClassifiedLine::Centered(_) | ClassifiedLine::Transition(_))
            if beat.is_none() =>
        {
            classified
        }
        ClassifiedLine::SceneHeading {
            scene_num,
            heading,
            omitted,
        } if !text.chars().any(char::is_lowercase) => ClassifiedLine::SceneHeading {
            scene_num,
            heading,
            omitted,
        },
        _ => ClassifiedLine::Action(text.to_owned()),
    }
}
