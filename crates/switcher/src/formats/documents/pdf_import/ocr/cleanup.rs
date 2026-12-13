//! Repairs OCR-specific layout and recurring cue identities, without spell-checking prose.
use crate::pdf_import::model::LineFragment;
use crate::pdf_import::screenplay::{
    is_centered_or_act_break, is_character_cue_line, is_scene_heading, is_scene_number_token,
    is_transition, split_character_extension,
};
use std::collections::{BTreeMap, BTreeSet};
mod page_matter;

pub(super) fn clean_layout(lines: &mut Vec<LineFragment>, page_height: f32) {
    let mut keep = vec![true; lines.len()];
    for (index, line) in lines.iter().enumerate() {
        let letters = line.text.chars().filter(|c| c.is_alphanumeric()).count();
        let previous = index.checked_sub(1).and_then(|i| lines.get(i));
        let next = lines.get(index + 1);
        let near_text = previous.is_some_and(|p| line.y - p.y <= 36.0)
            || next.is_some_and(|p| p.y - line.y <= 36.0);
        let structural = is_centered_or_act_break(&line.text, line.min_x)
            || is_scene_heading(&line.text)
            || is_transition(&line.text, line.min_x);
        let orphan_character_mark = letters == 1
            && (236.0..=365.0).contains(&line.min_x)
            && line
                .text
                .trim()
                .chars()
                .all(|character| character.is_ascii_uppercase())
            && previous.zip(next).is_some_and(|(before, after)| {
                (0.0..=12.0).contains(&(line.y - before.y))
                    && (0.0..=28.0).contains(&(after.y - line.y))
                    && (141.0..=225.0).contains(&before.min_x)
                    && after.min_x < 145.0
            });
        let outside = (line.min_x < 48.0 && letters <= 4 && !structural)
            || (line.min_x >= 480.0 && line.y < 66.0 && letters <= 3 && !structural)
            || (line.y > page_height - 40.0 && line.text.len() <= 32 && !structural)
            // Punctuation-only recognition in the page header is scan debris, even
            // when a real title line below it makes the fragment look attached.
            || (line.y < 120.0 && letters == 0 && !structural)
            || orphan_character_mark
            || (letters <= 1 && !near_text);
        // Detached dots/ascenders can become a tiny "I" or "2 R" just above a
        // parenthetical. They share its indentation and sit closer than a printed row.
        let detached = letters <= 3
            && line.text.chars().all(|c| !c.is_ascii_lowercase())
            && next.is_some_and(|p| {
                p.y > line.y
                    && p.y - line.y < 9.0
                    && (p.min_x - line.min_x).abs() < 16.0
                    && p.text.starts_with(['(', '[', '{'])
            });
        let between_speech_rows = letters == 1
            && previous.zip(next).is_some_and(|(before, after)| {
                line.y > before.y
                    && line.y - before.y < 8.0
                    && (12.0..=30.0).contains(&(after.y - before.y))
                    && (before.min_x - after.min_x).abs() <= 18.0
                    && line.min_x > before.min_x + 48.0
            });
        let detached_header_mark = letters <= 1
            && previous.is_some_and(|before| {
                (0.0..9.0).contains(&(line.y - before.y))
                    && (line.min_x - before.min_x).abs() <= 12.0
                    && (before.text.ends_with(':')
                        || is_centered_or_act_break(&before.text, before.min_x))
            });
        keep[index] = !outside && !detached && !between_speech_rows && !detached_header_mark;
    }
    let mut index = 0;
    lines.retain(|_| {
        let retain = keep[index];
        index += 1;
        retain
    });
    lines.retain_mut(normalize_annotation);
    let mut direction_depth = 0_usize;
    let mut previous_geometry: Option<(f32, f32)> = None;
    for index in 0..lines.len() {
        let follows_cue = index
            .checked_sub(1)
            .and_then(|i| lines.get(i))
            .is_some_and(|p| {
                (236.0..=365.0).contains(&p.min_x)
                    && is_character_cue_line(&p.text)
                    && lines[index].y - p.y <= 20.0
            });
        // Directions can interrupt dialogue. A damaged opener is still identifiable
        // when its closing parenthesis wraps onto a nearby, equally indented row.
        let wrapped_direction = lines[index].text.starts_with(['[', '{'])
            && (230.0..=330.0).contains(&lines[index].min_x)
            && index.checked_sub(1).is_some_and(|i| {
                (180.0..=235.0).contains(&lines[i].min_x)
                    && (0.0..=20.0).contains(&(lines[index].y - lines[i].y))
            })
            && lines[index + 1..]
                .iter()
                .take(3)
                .take_while(|next| {
                    (next.min_x - lines[index].min_x).abs() < 20.0
                        && next.y - lines[index].y <= 40.0
                })
                .any(|next| next.text.ends_with(')'));
        let line = &mut lines[index];
        if !previous_geometry.is_some_and(|(x, y)| {
            (line.min_x - x).abs() < 20.0 && (0.0..=18.5).contains(&(line.y - y))
        }) {
            direction_depth = 0;
        }
        if (follows_cue || wrapped_direction)
            && (180.0..=330.0).contains(&line.min_x)
            && line.text.starts_with(['[', '{'])
        {
            let text = &line.text[1..];
            line.replace_text(if let Some(text) = text.strip_suffix([']', '}']) {
                format!("({text})")
            } else {
                format!("({text}")
            });
        }
        if (180.0..=330.0).contains(&line.min_x)
            && (line.text.starts_with('(') || direction_depth > 0)
        {
            if line.style_ranges.is_empty() {
                clean_parenthetical_ending(&mut line.text);
            } else {
                let mut text = line.text.clone();
                clean_parenthetical_ending(&mut text);
                line.replace_text(text);
            }
            for character in line.text.chars() {
                if character == '(' {
                    direction_depth += 1;
                }
                if character == ')' {
                    direction_depth = direction_depth.saturating_sub(1);
                }
            }
        } else {
            direction_depth = 0;
        }
        previous_geometry = Some((line.min_x, line.y));
    }
}

fn clean_parenthetical_ending(text: &mut String) {
    if text.starts_with('(') {
        let mut depth = 0_usize;
        for (index, character) in text.char_indices() {
            if character == '(' {
                depth += 1;
            }
            if character == ')' {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    let end = index + 1;
                    let suffix = &text[end..];
                    if (suffix.chars().any(|c| matches!(c, ')' | '}' | ']'))
                        || matches!(suffix.trim(), "." | "," | ";"))
                        && text[end..].chars().all(|c| {
                            c.is_whitespace() || matches!(c, '.' | ',' | ';' | ')' | '}' | ']')
                        })
                    {
                        text.truncate(end);
                    }
                    break;
                }
            }
        }
    }
    // On a wrapped direction, the only closing delimiter may be read as a brace.
    // Do not touch balanced bracket expressions or any prose after a direction.
    if !text.contains(['{', '[']) && text.ends_with("})") {
        text.truncate(text.len() - 2);
        text.push(')');
    } else if !text.contains(['{', '[']) && text.ends_with('}') {
        text.pop();
        text.push(')');
    }
}

fn normalize_annotation(line: &mut LineFragment) -> bool {
    let clean = line
        .text
        .trim_start_matches(|c: char| {
            c.is_whitespace()
                || matches!(
                    c,
                    '?' | ':' | '.' | '"' | '\'' | '‘' | '’' | '“' | '”' | '|' | '#'
                )
        })
        .trim_end_matches(['.', '"', '“', '”', ' ']);
    // Some shooting scripts print a page label at both margins on the same baseline as
    // the first scene heading. OCR can read a label such as `A1` as `Al`; remove the
    // mirrored label only when the text between the two copies is a complete heading.
    if line.min_x < 90.0
        && let Some(heading) = strip_mirrored_ocr_page_label(clean)
        && is_scene_heading(&heading)
    {
        line.replace_text(heading);
        return true;
    }
    if line.min_x < 90.0
        && let Some((label, heading)) = clean.split_once(char::is_whitespace)
        && (1..=3).contains(&label.len())
        && is_scene_heading(heading)
    {
        let number = label
            .chars()
            .map(|c| match c {
                '0'..='9' => Some(c),
                'i' | 'I' | 'l' | '|' => Some('1'),
                's' | 'S' => Some('5'),
                _ => None,
            })
            .collect::<Option<String>>();
        if let Some(number) = number.filter(|_| label.chars().any(|c| !c.is_ascii_digit())) {
            line.replace_text(format!("{number} {heading}"));
            return true;
        }
    }
    let original = line.text.trim_start();
    if let Some(prefix) = original.chars().next()
        && matches!(prefix, '?' | ':' | ';' | '.' | '|')
        && original[prefix.len_utf8()..]
            .chars()
            .next()
            .is_some_and(char::is_alphabetic)
    {
        // Scans sometimes turn a nearby speck into punctuation attached to the first
        // letter (`?We`); preserve punctuation separated from the word as screenplay text.
        line.replace_text(original[prefix.len_utf8()..].trim_start().to_owned());
        return true;
    }
    if is_centered_or_act_break(clean, line.min_x)
        || is_transition(clean, line.min_x)
        || is_scene_heading(clean)
    {
        line.replace_text(clean.to_owned());
        return true;
    }
    if line.min_x >= 140.0 {
        return true;
    }
    let Some((label, rest)) = clean.split_once(char::is_whitespace) else {
        return true;
    };
    if !is_scene_number_token(label) || !rest.chars().all(|c| !c.is_ascii_lowercase()) {
        return true;
    }
    let marker = rest
        .chars()
        .filter(char::is_ascii_alphabetic)
        .collect::<String>();
    if one_edit(&marker, "CONTINUED") {
        return false;
    }
    if one_edit(&marker, "OMIT") || one_edit(&marker, "OMITTED") {
        line.replace_text(format!("{label} OMITTED"));
    }
    true
}

fn strip_mirrored_ocr_page_label(text: &str) -> Option<String> {
    let mut words = text.split_whitespace();
    let first = words.next()?;
    let last = text.split_whitespace().last()?;
    if first.len() != 2
        || !first.as_bytes()[0].is_ascii_alphabetic()
        || !matches!(first.as_bytes()[1], b'0'..=b'9' | b'I' | b'i' | b'l' | b'|')
        || !first.eq_ignore_ascii_case(last)
    {
        return None;
    }
    let middle = text
        .strip_prefix(first)?
        .trim_start()
        .strip_suffix(last)?
        .trim_end();
    is_scene_heading(middle).then(|| middle.to_owned())
}

fn one_edit(left: &str, right: &str) -> bool {
    let left = left.as_bytes();
    let right = right.as_bytes();
    if left.len().abs_diff(right.len()) > 1 {
        return false;
    }
    let (mut a, mut b, mut edits) = (0, 0, 0);
    while a < left.len() && b < right.len() {
        if left[a] == right[b] {
            a += 1;
            b += 1;
            continue;
        }
        edits += 1;
        if edits > 1 {
            return false;
        }
        if left.len() >= right.len() {
            a += 1;
        }
        if right.len() >= left.len() {
            b += 1;
        }
    }
    edits + (left.len() - a) + (right.len() - b) <= 1
}

/// Correct only rare visual variants of an unambiguous, much more frequent cue. Native
/// text pages and dialogue are never rewritten; similar but distinct names stay separate.
pub(in crate::pdf_import) fn normalize_screenplay_pages(
    pages: &mut [Vec<LineFragment>],
    ocr_pages: &BTreeSet<usize>,
) {
    page_matter::remove_repeated_titles(pages, ocr_pages);
    let mut counts = BTreeMap::<String, usize>::new();
    let mut native_names = BTreeSet::new();
    for (index, page) in pages.iter().enumerate() {
        for line in page {
            if (236.0..=365.0).contains(&line.min_x) && is_character_cue_line(&line.text) {
                let name = split_character_extension(&line.text).0;
                if !ocr_pages.contains(&index) {
                    native_names.insert(name.clone());
                }
                *counts.entry(name).or_default() += 1;
                if counts.len() > 512 {
                    return;
                }
            }
        }
    }
    let mut aliases = BTreeMap::new();
    for (name, &count) in &counts {
        if native_names.contains(name)
            || name
                .split_whitespace()
                .all(|word| scrupulous_suggest::dict::moby_contains(&word.to_ascii_lowercase()))
        {
            continue;
        }
        let candidates = counts
            .iter()
            .filter(|(candidate, votes)| {
                *candidate != name
                    && **votes >= count.saturating_mul(6).max(8)
                    && visual_variant(name, candidate)
            })
            .map(|(candidate, _)| candidate)
            .collect::<Vec<_>>();
        if candidates.len() == 1 {
            aliases.insert(name.clone(), candidates[0].clone());
        }
    }
    for &index in ocr_pages {
        let Some(page) = pages.get_mut(index) else {
            continue;
        };
        for line in page {
            if !(236.0..=365.0).contains(&line.min_x) || !is_character_cue_line(&line.text) {
                continue;
            }
            let (name, extension) = split_character_extension(&line.text);
            let canonical = aliases.get(&name).unwrap_or(&name);
            line.replace_text(if let Some(extension) = extension {
                let extension = extension
                    .replace("cont'dd", "cont'd")
                    .replace("CONT'DD", "CONT'D")
                    .replace("cont’dd", "cont’d")
                    .replace("CONT’DD", "CONT’D");
                format!("{canonical} {extension}")
            } else {
                canonical.to_owned()
            });
        }
    }
}

fn name_chars(name: &str) -> Vec<char> {
    name.chars()
        .filter(|c| !c.is_whitespace() && *c != '.')
        .map(|c| if c == '’' { '\'' } else { c })
        .collect()
}

fn family(character: char) -> char {
    match character {
        'I' | 'L' | 'T' | '1' | '|' => 'I',
        '0' | 'O' => 'O',
        c => c,
    }
}

fn same_shape(left: &[char], right: &[char]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(&a, &b)| a == b || a == '?' || family(a) == family(b))
        && left.iter().zip(right).filter(|(a, b)| a != b).count() <= 2
}

fn visual_variant(variant: &str, canonical: &str) -> bool {
    if !variant.chars().all(|c| c.is_ascii() || c == '’') {
        return false;
    }
    let variant = name_chars(variant);
    let canonical = name_chars(canonical);
    if variant.len() < 4 || canonical.len() < 4 {
        return false;
    }
    if same_shape(&variant, &canonical) {
        return true;
    }
    if variant.len().abs_diff(canonical.len()) != 1 {
        return false;
    }
    // Inserted/missing strokes in a double I/L/T are common; do not collapse a
    // single-letter run (AL / ALI) or arbitrary missing letters (JON / JOHN).
    if !canonical
        .windows(2)
        .any(|p| family(p[0]) == 'I' && family(p[1]) == 'I')
    {
        return false;
    }
    let (long, short) = if variant.len() > canonical.len() {
        (&variant, &canonical)
    } else {
        (&canonical, &variant)
    };
    long.iter().enumerate().any(|(index, &c)| {
        family(c) == 'I'
            && (index
                .checked_sub(1)
                .and_then(|i| long.get(i))
                .is_some_and(|&c| family(c) == 'I')
                || long.get(index + 1).is_some_and(|&c| family(c) == 'I'))
            && same_shape(
                &long
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != index)
                    .map(|(_, c)| *c)
                    .collect::<Vec<_>>(),
                short,
            )
    })
}

#[cfg(test)]
mod tests;
