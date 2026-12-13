//! Reject detached scan marks using their actual ink, rather than their OCR labels.
use super::Word;
use crate::pdf_import::line_layout::normalize_import_text;
use crate::pdf_import::screenplay::is_scene_heading;
use image::GrayImage;

#[derive(Clone, Copy)]
struct Ink {
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
    width: f32,
}

fn ink_bounds(
    image: &GrayImage,
    rect: [f32; 4],
    points: (f32, f32),
    budget: &mut u64,
) -> Option<Ink> {
    if !rect.iter().all(|v| v.is_finite()) {
        return None;
    }
    let sx = image.width() as f32 / points.0;
    let sy = image.height() as f32 / points.1;
    let x0 = (rect[0] * sx).floor().clamp(0.0, image.width() as f32) as u32;
    let y0 = (rect[1] * sy).floor().clamp(0.0, image.height() as f32) as u32;
    let x1 = (rect[2] * sx).ceil().clamp(0.0, image.width() as f32) as u32;
    let y1 = (rect[3] * sy).ceil().clamp(0.0, image.height() as f32) as u32;
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    *budget = budget.checked_sub(u64::from(x1 - x0) * u64::from(y1 - y0))?;
    let (mut left, mut top, mut right, mut bottom) = (x1, y1, x0, y0);
    for y in y0..y1 {
        for x in x0..x1 {
            if image.get_pixel(x, y)[0] < 160 {
                left = left.min(x);
                top = top.min(y);
                right = right.max(x + 1);
                bottom = bottom.max(y + 1);
            }
        }
    }
    (right > left && bottom > top).then_some(Ink {
        left: left as f32 / sx,
        right: right as f32 / sx,
        top: top as f32 / sy,
        bottom: bottom as f32 / sy,
        width: right.saturating_sub(left) as f32 / sx,
    })
}

fn median(values: &mut [f32]) -> Option<f32> {
    values.sort_by(f32::total_cmp);
    values.get(values.len() / 2).copied()
}

/// Stop at the first blank column, so ink from the real first letter cannot make
/// a short fragment from the preceding printed row look like a full-height symbol.
fn leading_mark_ink(
    image: &GrayImage,
    rect: [f32; 4],
    points: (f32, f32),
    budget: &mut u64,
) -> Option<Ink> {
    if !rect.iter().all(|v| v.is_finite()) {
        return None;
    }
    let sx = image.width() as f32 / points.0;
    let sy = image.height() as f32 / points.1;
    let x0 = (rect[0] * sx).floor().clamp(0.0, image.width() as f32) as u32;
    let x1 = (rect[2] * sx).ceil().clamp(0.0, image.width() as f32) as u32;
    let y0 = (rect[1] * sy).floor().clamp(0.0, image.height() as f32) as u32;
    let y1 = (rect[3] * sy).ceil().clamp(0.0, image.height() as f32) as u32;
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    *budget = budget.checked_sub(u64::from(x1 - x0) * u64::from(y1 - y0))?;
    let (mut left, mut right, mut top, mut bottom) = (x1, x0, y1, y0);
    for x in x0..x1 {
        let mut occupied = false;
        for y in y0..y1 {
            if image.get_pixel(x, y)[0] < 160 {
                occupied = true;
                left = left.min(x);
                right = x + 1;
                top = top.min(y);
                bottom = bottom.max(y + 1);
            }
        }
        if !occupied && right > left {
            break;
        }
    }
    (right > left && bottom > top).then_some(Ink {
        left: left as f32 / sx,
        right: right as f32 / sx,
        top: top as f32 / sy,
        bottom: bottom as f32 / sy,
        width: right.saturating_sub(left) as f32 / sx,
    })
}

pub(super) fn clean_scan_marks(words: &mut Vec<Word>, image: &GrayImage, points: (f32, f32)) {
    if image.width() == 0
        || image.height() == 0
        || !points.0.is_finite()
        || !points.1.is_finite()
        || points.0 <= 0.0
        || points.1 <= 0.0
    {
        return;
    }
    words.sort_by(|a, b| {
        a.baseline
            .total_cmp(&b.baseline)
            .then(a.rect[0].total_cmp(&b.rect[0]))
    });
    // At most two page-sized pixel passes, even for pathological recognition boxes.
    let mut budget = 24_000_000_u64;
    let ink = words
        .iter()
        .map(|w| ink_bounds(image, w.rect, points, &mut budget))
        .collect::<Vec<_>>();
    // Screenplay text starts well inside both page edges. Punch-hole rings, revision
    // stars, and scanner dirt can become short OCR words there and then pull a whole
    // dialogue row into the wrong margin. Drop short edge fragments before row grouping.
    let mut keep = words
        .iter()
        .map(|word| {
            let alphanumeric = word
                .text
                .chars()
                .filter(|character| character.is_alphanumeric())
                .count();
            let short_fragment = alphanumeric <= 4 && word.text.chars().count() <= 4;
            let outside_left = word.rect[0] < 48.0;
            let outside_right = word.rect[0] > points.0 - 80.0;
            let outside_body_edge = if outside_right {
                word.baseline > 100.0
            } else {
                word.baseline > 60.0
            };
            !(short_fragment
                && (outside_left || outside_right)
                && outside_body_edge
                && word.baseline < points.1 - 40.0)
        })
        .collect::<Vec<_>>();
    let mut attach = vec![None; words.len()];
    let mut prepend = vec![None; words.len()];
    let mut replacements = vec![None; words.len()];
    let mut left_edges = vec![None; words.len()];
    let mut glyph_heights = words
        .iter()
        .zip(&ink)
        .filter_map(|(word, bounds)| {
            let bounds = bounds.as_ref()?;
            let height = bounds.bottom - bounds.top;
            (word.text.chars().filter(|c| c.is_alphabetic()).count() >= 2 && height >= 4.0)
                .then_some(height)
        })
        .collect::<Vec<_>>();
    if let Some(height) = median(&mut glyph_heights) {
        for (index, word) in words.iter().enumerate() {
            if !keep[index] {
                continue;
            }
            let text = word.text.as_str();
            let fragmented_label = text.chars().count() <= 3
                && text
                    .chars()
                    .filter(|character| character.is_alphanumeric())
                    .count()
                    == 1
                && text
                    .chars()
                    .any(|character| matches!(character, '}' | ']' | '{' | '['));
            let detached_symbol = matches!(text, "+" | "?" | "|" | "©");
            let characters = text.chars().count();
            let short_label = (1..=2).contains(&characters)
                && text
                    .chars()
                    .all(|character| character.is_ascii_alphanumeric());
            let short_fragment = fragmented_label || detached_symbol || short_label;
            let label_width = if short_label { characters as f32 } else { 1.0 };
            if short_fragment
                && (75.0..=points.1 - 50.0).contains(&word.baseline)
                && ink[index].is_some_and(|bounds| {
                    bounds.bottom - bounds.top < height * 0.35
                        && bounds.width < height * label_width
                })
            {
                keep[index] = false;
            }
        }
    }
    let cover_credit = cover_credit_baseline(words);
    let mut start = 0;
    while let Some(first) = words.get(start) {
        let end = start
            + 1
            + words[start + 1..]
                .iter()
                .take_while(|w| (w.baseline - first.baseline).abs() <= 2.8)
                .count();
        let anchors = (start..end)
            .filter(|&i| {
                words[i]
                    .text
                    .chars()
                    .filter(|c| c.is_alphanumeric())
                    .count()
                    >= 2
            })
            .collect::<Vec<_>>();
        if cover_credit.is_some_and(|y| first.baseline > y && first.baseline - y < 120.0)
            && end == start + 1
            && first.text == "4"
            && between_author_names(words, start, end)
        {
            replacements[start] = Some("&".into());
        }
        let mut heights = anchors
            .iter()
            .filter_map(|&i| ink[i].map(|b| b.bottom - b.top))
            .collect::<Vec<_>>();
        let mut tops = anchors
            .iter()
            .filter_map(|&i| ink[i].map(|b| b.top))
            .collect::<Vec<_>>();
        let mut cells = anchors
            .iter()
            .map(|&i| {
                (words[i].rect[2] - words[i].rect[0]) / words[i].text.chars().count().max(1) as f32
            })
            .collect::<Vec<_>>();
        let metrics = median(&mut heights)
            .zip(median(&mut tops))
            .zip(median(&mut cells));
        if let Some(((height, top), cell)) = metrics.filter(|((h, _), c)| *h >= 2.0 && *c > 0.0) {
            let heading = words[start..end]
                .iter()
                .map(|w| w.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let normalized_heading = normalize_import_text(&heading).to_uppercase();
            let heading = is_scene_heading(&normalized_heading)
                || (first.rect[0] < 90.0
                    && normalized_heading
                        .split_once(' ')
                        .is_some_and(|(label, rest)| label.len() <= 3 && is_scene_heading(rest)));
            let quoted_title = cover_credit.is_some_and(|y| first.baseline < y)
                && words[start].text.starts_with('"')
                && words[start..end]
                    .iter()
                    .flat_map(|w| w.text.chars())
                    .filter(|&c| c == '"')
                    .count()
                    == 1;
            for i in start..end {
                let Some(mark) = ink[i] else { continue };
                let text = words[i].text.as_str();
                let previous = (start..i)
                    .rev()
                    .find(|&j| words[j].text.chars().any(char::is_alphanumeric));
                let next = (i + 1..end).find(|&j| words[j].text.chars().any(char::is_alphanumeric));
                let left_gap = previous.map(|j| words[i].rect[0] - words[j].rect[2]);
                let right_gap = next.map(|j| words[j].rect[0] - words[i].rect[2]);
                let mark_height = mark.bottom - mark.top;
                let detached = left_gap.is_none_or(|gap| gap > cell * 2.0)
                    && right_gap.is_none_or(|gap| gap > cell * 2.0);
                if text.starts_with('.')
                    && text[1..].chars().next().is_some_and(char::is_alphabetic)
                    && previous.is_none_or(|j| !words[j].text.ends_with('.'))
                {
                    let mut prefix = words[i].rect;
                    prefix[2] = (prefix[0] + cell).min(prefix[2]);
                    if let Some(b) = leading_mark_ink(image, prefix, points, &mut budget) {
                        let tiny = b.width < cell * 0.2 && b.bottom - b.top < height * 0.2;
                        // A box overlapping the preceding word can acquire a period
                        // label even though its first ink is a full-height letter.
                        let overlaps_letter = left_gap.is_some_and(|gap| gap < cell * 0.5)
                            && b.bottom - b.top >= height * 0.65
                            && b.width >= cell * 0.3
                            && words[i].rect[2] - words[i].rect[0]
                                < cell * (text.chars().count() as f32 - 0.25);
                        if tiny || overlaps_letter {
                            replacements[i] = Some(text[1..].to_owned());
                            if tiny {
                                let mut rest = words[i].rect;
                                rest[0] = b.right + points.0 / image.width() as f32;
                                if let Some(letters) = ink_bounds(image, rest, points, &mut budget)
                                {
                                    left_edges[i] = Some(letters.left);
                                }
                            }
                        }
                    }
                }
                if quoted_title && i + 1 == end && text.ends_with('*') {
                    let mut tail_rect = words[i].rect;
                    tail_rect[0] = (tail_rect[2] - cell).max(tail_rect[0]);
                    if ink_bounds(image, tail_rect, points, &mut budget).is_some_and(|tail| {
                        tail.bottom - tail.top < height * 0.55 && tail.bottom < top + height * 0.65
                    }) {
                        let mut title = text.to_owned();
                        title.pop();
                        title.push('"');
                        replacements[i] = Some(title);
                    }
                }
                if text.starts_with("~-") && text.chars().any(char::is_alphabetic) {
                    let mut prefix_rect = words[i].rect;
                    prefix_rect[2] = (prefix_rect[0] + cell * 2.0).min(prefix_rect[2]);
                    if ink_bounds(image, prefix_rect, points, &mut budget)
                        .is_some_and(|prefix| prefix.bottom - prefix.top < height * 0.3)
                    {
                        replacements[i] = Some(format!("-{}", &text[1..]));
                    }
                }
                if text.starts_with('~')
                    && text[1..].chars().all(char::is_alphabetic)
                    && text.chars().count() > 1
                {
                    let mut prefix = words[i].rect;
                    prefix[2] = (prefix[0] + cell).min(prefix[2]);
                    if leading_mark_ink(image, prefix, points, &mut budget).is_some_and(|b| {
                        b.width < cell * 0.85
                            && b.bottom - b.top < height * 0.35
                            && b.bottom < top + height * 0.35
                    }) {
                        replacements[i] = Some(text[1..].to_owned());
                    }
                }
                if text.ends_with('_')
                    && text[..text.len() - 1].chars().all(char::is_alphabetic)
                    && text.chars().count() > 1
                {
                    let mut suffix = words[i].rect;
                    suffix[0] += cell * (text.chars().count() - 1) as f32;
                    if ink_bounds(image, suffix, points, &mut budget).is_some_and(|b| {
                        b.width < cell * 0.5
                            && b.bottom - b.top < height * 0.4
                            && b.top > top + height * 0.8
                    }) {
                        replacements[i] = Some(text[..text.len() - 1].to_owned());
                    }
                }
                if text.len() == 1
                    && text
                        .chars()
                        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                    && (previous.is_none() || next.is_none())
                    && detached
                    && mark_height < height * 0.4
                    && mark.bottom < top + height * 0.55
                {
                    // A real I/T has a full-height stroke. Scanner debris may be labelled T
                    // in a much taller model box, far beyond a sentence's last word.
                    keep[i] = false;
                    continue;
                }
                if text.chars().any(char::is_alphanumeric) {
                    continue;
                }
                if text.contains('?')
                    && text.contains('.')
                    && text.chars().all(|c| matches!(c, '.' | '?'))
                    && mark_height < height * 0.4
                    && next.is_some_and(|j| {
                        words[j].text.starts_with('.')
                            && words[j].text.chars().any(char::is_alphabetic)
                    })
                    && right_gap.is_some_and(|gap| gap <= cell)
                {
                    if let Some(j) = next {
                        prepend[i] = Some(j);
                    }
                    replacements[i] = Some(text.replace('?', "."));
                    continue;
                }
                if heading && text.contains('~') && text.chars().all(|c| "~-–—".contains(c)) {
                    if text.chars().any(|c| "-–—".contains(c)) {
                        replacements[i] = Some(text.replace('~', ""));
                        continue;
                    } else if mark_height < height * 0.3
                        && mark.width >= mark_height * 2.5
                        && (cell * 0.35..=cell * 1.6).contains(&mark.width)
                    {
                        replacements[i] = Some("-".into());
                        continue;
                    }
                }
                // Short strokes from the preceding row can also be labelled as
                // opening quotes or tildes before a separately indented direction.
                if previous.is_none()
                    && next.is_some_and(|j| {
                        words[j].text.starts_with('(')
                            && (180.0..=330.0).contains(&words[j].rect[0])
                    })
                    && matches!(text, "~" | "“" | "\"" | "”")
                    && mark_height < height * 0.3
                    && mark.bottom < top + height * 0.35
                    && (text == "~" || mark.width > cell * 1.5)
                {
                    keep[i] = false;
                    continue;
                }
                let dots = matches!(text, "." | "," | ":" | ";");
                let neighboring_dot = i.checked_sub(1).filter(|&j| j >= start).is_some_and(|j| {
                    words[j].text == "." && words[i].rect[0] - words[j].rect[2] <= cell * 0.65
                }) || words
                    .get(i + 1)
                    .filter(|_| i + 1 < end)
                    .is_some_and(|w| w.text == "." && w.rect[0] - words[i].rect[2] <= cell * 0.65);
                if dots && !neighboring_dot {
                    let tiny = mark.width < cell * 0.3 && mark_height < height * 0.3;
                    let decimal = text == "."
                        && previous.zip(next).is_some_and(|(a, b)| {
                            words[a]
                                .text
                                .chars()
                                .last()
                                .is_some_and(|c| c.is_ascii_digit())
                                && words[b]
                                    .text
                                    .chars()
                                    .next()
                                    .is_some_and(|c| c.is_ascii_digit())
                        });
                    // Keep printed stops and decimal points. Tiny, detached dots do not
                    // belong to either neighboring word; adjacent dots can be an ellipsis.
                    if tiny
                        && !decimal
                        && (previous.is_none() || left_gap.is_some_and(|gap| gap > cell * 0.65))
                    {
                        keep[i] = false;
                    } else if let Some(j) = previous
                        .filter(|_| decimal || left_gap.is_some_and(|gap| gap <= cell * 0.65))
                    {
                        attach[i] = Some(j);
                    }
                } else if (matches!(text, "?" | "!" | "|" | "©") && mark_height < height * 0.45)
                    || (matches!(text, "_" | "-" | "–" | "—") && mark.width < cell * 0.3)
                    || (text == "_"
                        && detached
                        && mark.width < cell * 0.5
                        && mark_height < height * 0.4)
                    || (matches!(text, "'" | "\"" | "‘" | "’" | "“" | "”")
                        && ((detached && mark.width < cell * 0.25 && mark_height < height * 0.25)
                            || (previous.is_none()
                                && right_gap.is_some_and(|gap| gap > cell * 1.5)
                                && mark.width < cell * 0.15
                                && mark_height < height * 0.4)))
                    || (text.contains('~')
                        && text.chars().all(|c| "~-–—".contains(c))
                        && previous.is_some()
                        && (left_gap.is_some_and(|gap| gap > cell * 2.0)
                            || (next.is_none()
                                && previous
                                    .is_some_and(|j| words[j].text.ends_with(['.', '!', '?']))
                                && left_gap.is_some_and(|gap| gap > cell * 0.5)))
                        && mark.bottom < top + height * 0.5)
                {
                    keep[i] = false;
                }
            }
        }
        start = end;
    }
    for i in 0..words.len() {
        if let Some(text) = replacements[i].take() {
            words[i].text = text;
        }
        if let Some(left) = left_edges[i] {
            words[i].rect[0] = left;
        }
        if let Some(j) = attach[i].filter(|&j| keep[j]) {
            let mark = words[i].text.clone();
            words[j].text.push_str(&mark);
            words[j].rect[2] = words[j].rect[2].max(words[i].rect[2]);
            keep[i] = false;
        }
        if let Some(j) = prepend[i].filter(|&j| keep[j]) {
            words[j].text = format!("{}{}", words[i].text, words[j].text);
            words[j].rect[0] = words[j].rect[0].min(words[i].rect[0]);
            keep[i] = false;
        }
    }
    let mut index = 0;
    words.retain(|_| {
        let retain = keep[index];
        index += 1;
        retain
    });
}

fn cover_credit_baseline(words: &[Word]) -> Option<f32> {
    if words.iter().any(|w| {
        matches!(
            w.text
                .trim_matches(['"', '‘', '’'])
                .to_ascii_uppercase()
                .as_str(),
            "INT." | "EXT." | "INT./EXT."
        )
    }) {
        return None;
    }
    words.windows(2).find_map(|pair| {
        (pair[0].text.eq_ignore_ascii_case("written")
            && pair[1].text.eq_ignore_ascii_case("by")
            && (pair[0].baseline - pair[1].baseline).abs() < 2.8
            && words
                .iter()
                .filter(|w| (w.baseline - pair[0].baseline).abs() < 2.8)
                .count()
                == 2)
            .then_some(pair[0].baseline)
    })
}

fn between_author_names(words: &[Word], start: usize, end: usize) -> bool {
    let Some(before) = start.checked_sub(1).and_then(|i| words.get(i)) else {
        return false;
    };
    let Some(after) = words.get(end) else {
        return false;
    };
    let center = (words[start].rect[0] + words[start].rect[2]) * 0.5;
    let name = |row: Vec<&Word>| {
        (2..=4).contains(&row.len())
            && row.iter().all(|w| {
                w.text.chars().next().is_some_and(char::is_uppercase)
                    && w.text
                        .chars()
                        .all(|c| c.is_alphabetic() || "-'.’".contains(c))
            })
            && row
                .iter()
                .map(|w| w.rect[0])
                .reduce(f32::min)
                .zip(row.iter().map(|w| w.rect[2]).reduce(f32::max))
                .is_some_and(|(l, r)| ((l + r) * 0.5 - center).abs() < 20.0)
    };
    (8.0..=36.0).contains(&(words[start].baseline - before.baseline))
        && (8.0..=36.0).contains(&(after.baseline - words[start].baseline))
        && name(
            words[..start]
                .iter()
                .rev()
                .take_while(|w| (w.baseline - before.baseline).abs() < 2.8)
                .collect(),
        )
        && name(
            words[end..]
                .iter()
                .take_while(|w| (w.baseline - after.baseline).abs() < 2.8)
                .collect(),
        )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "marks/tests.rs"]
mod tests;
