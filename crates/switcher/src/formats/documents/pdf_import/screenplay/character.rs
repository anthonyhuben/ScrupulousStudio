use super::line_classification::{
    is_centered_or_act_break, is_quoted_title_card, is_shot, is_transition,
};
use super::scene_heading::{is_scene_heading, is_scene_number_token};
use super::text_utils::is_all_caps;

/// A direction may wrap over multiple printed rows.
pub(in crate::pdf_import) fn is_standalone_parenthetical(text: &str) -> bool {
    text.starts_with('(') && parenthetical_tail(text).is_none_or(|tail| tail.trim().is_empty())
}

pub(in crate::pdf_import) fn inline_parenthetical(text: &str) -> Option<(&str, &str)> {
    let spoken = parenthetical_tail(text)?;
    (spoken.starts_with(char::is_whitespace) && !spoken.trim().is_empty())
        .then(|| (&text[..text.len() - spoken.len()], spoken.trim()))
}

fn parenthetical_tail(text: &str) -> Option<&str> {
    let mut rest = text;
    loop {
        rest = &rest[parenthetical_end(rest)?..];
        if !rest.trim_start().starts_with('(') {
            return Some(rest);
        }
        rest = rest.trim_start();
    }
}

fn parenthetical_end(text: &str) -> Option<usize> {
    if !text.starts_with('(') {
        return None;
    }
    let mut depth = 0_usize;
    for (index, c) in text.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(index + 1);
                }
            }
            _ => {}
        }
    }
    None
}

pub(in crate::pdf_import) fn is_character_cue_line(text: &str) -> bool {
    let trimmed = trim_leading_cue_mark(text)
        .trim()
        .trim_end_matches(['*', ' '])
        .trim();
    if trimmed.is_empty()
        || is_centered_or_act_break(trimmed, 250.0)
        || is_quoted_title_card(trimmed)
    {
        return false;
    }
    let (name, _) = split_character_extension(trimmed);
    let clean_name = name.trim_end_matches(['*', ' ']).trim();
    if clean_name.is_empty() || clean_name.len() > 38 || !is_all_caps(clean_name) {
        return false;
    }
    // Must contain at least one alphabetic character
    if !clean_name.chars().any(|c| c.is_alphabetic()) {
        return false;
    }
    // Must not be a scene number token
    if is_scene_number_token(clean_name) {
        return false;
    }
    // Cannot end with punctuation typical of sentences
    if let Some(c) = clean_name.chars().last() {
        if matches!(c, '!' | '?' | ',' | ':') {
            return false;
        }
        if c == '.' {
            // Allow initials / honorifics like "MR. G." or "J.R."
            let words: Vec<&str> = clean_name.split_whitespace().collect();
            let is_initials = !words.is_empty()
                && words
                    .iter()
                    .all(|w| w.len() <= 4 && (w.ends_with('.') || w.len() <= 2));
            if !is_initials {
                return false;
            }
        }
    }
    !is_scene_heading(trimmed) && !is_shot(trimmed) && !is_transition(trimmed, 0.0)
}

pub(in crate::pdf_import) fn split_character_extension(text: &str) -> (String, Option<String>) {
    let trimmed = trim_leading_cue_mark(text)
        .trim()
        .trim_end_matches(['*', ' '])
        .trim();
    if let Some(open_pos) = trimmed.find('(') {
        let name = trimmed[..open_pos]
            .trim()
            .trim_end_matches(['*', ' '])
            // A scan can add a colon before a valid cue extension, as in
            // `SALLY: (VO)`. Treat it as cue punctuation, not part of the name.
            .trim_end_matches(':')
            .trim()
            .to_string();
        let ext = trimmed[open_pos..]
            .trim()
            .trim_end_matches(['*', ' '])
            .trim()
            .to_string();
        let without_punctuation = ext.trim_end_matches(['.', ',', ':', ';', ' ']);
        let ext = if is_character_extension_token(without_punctuation) {
            without_punctuation.to_owned()
        } else {
            ext
        };
        (name, Some(ext))
    } else {
        let name = trimmed.trim_end_matches(['*', ' ']).trim().to_string();
        (name, None)
    }
}

fn trim_leading_cue_mark(text: &str) -> &str {
    let trimmed = text.trim_start();
    let Some(mark) = trimmed.chars().next() else {
        return trimmed;
    };
    if matches!(mark, '-' | '–' | '—') {
        let rest = &trimmed[mark.len_utf8()..];
        if rest.starts_with(char::is_whitespace) {
            return rest.trim_start();
        }
    }
    trimmed
}

pub(in crate::pdf_import) fn is_character_extension_token(text: &str) -> bool {
    let trimmed = text.trim();
    if !trimmed.starts_with('(') || !trimmed.ends_with(')') {
        return false;
    }
    if trimmed.contains(';') {
        return false;
    }
    let mut depth = 0_usize;
    for character in trimmed.chars() {
        match character {
            '(' => depth = depth.saturating_add(1),
            ')' if depth == 0 => return false,
            ')' => depth -= 1,
            _ if depth == 0 && !character.is_whitespace() => return false,
            _ => {}
        }
    }
    if depth != 0 {
        return false;
    }
    let upper = trimmed.to_uppercase().replace('’', "'");
    let words = upper
        .split(|c: char| c.is_whitespace() || matches!(c, '(' | ')' | ',' | '/' | '–' | '—'))
        .map(|word| word.trim_matches(['.', '-', '*']))
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>();
    words.iter().any(|word| {
        matches!(
            *word,
            "CONT'D"
                | "CONTINUED"
                | "V.O"
                | "O.S"
                | "O.C"
                | "FILTERED"
                | "PRE-LAP"
                | "PRELAP"
                | "SUBTITLE"
                | "SUBTITLES"
                | "SUBTITLED"
                | "OFFSCREEN"
        )
    }) || words.windows(2).any(|pair| {
        matches!(
            pair,
            ["INTO", "PHONE" | "RADIO"] | ["ON", "PHONE" | "TV"] | ["VOICE", "OVER"]
        )
    }) || words
        .windows(3)
        .any(|group| group == ["ON", "THE", "PHONE"])
        || matches!(
            words.as_slice(),
            ["RADIO"] | ["PHONE"] | ["REPLAY"] | ["TRANSLATING"] | ["INTERPRETING"] | ["RUSSIAN"]
        )
}

pub(in crate::pdf_import) fn split_cue_extension_and_parenthetical(
    ext: &str,
) -> (Option<String>, Option<String>) {
    let trimmed = ext.trim();
    if !trimmed.starts_with('(') {
        return (Some(trimmed.to_string()), None);
    }
    let mut extensions = Vec::new();
    let mut parentheticals = Vec::new();
    let mut remaining = trimmed;
    while let Some(end) = parenthetical_end(remaining) {
        let (group, rest) = remaining.split_at(end);
        if is_character_extension_token(group) {
            extensions.push(group);
        } else {
            parentheticals.push(group);
        }
        remaining = rest.trim_start();
    }
    if !remaining.is_empty() {
        parentheticals.push(remaining);
    }
    (
        (!extensions.is_empty()).then(|| extensions.join(" ")),
        (!parentheticals.is_empty()).then(|| parentheticals.join(" ")),
    )
}
