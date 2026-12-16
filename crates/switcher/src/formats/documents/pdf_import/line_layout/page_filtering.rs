use super::super::model::LineFragment;
use super::super::screenplay::{is_scene_heading, is_scene_number_token, is_shot};

pub(in crate::pdf_import) fn is_continuation_marker(text: &str, in_page_margin: bool) -> bool {
    // Production copies repeat alphanumeric scene numbers on both sides of
    // CONTINUED and may include a parenthesized continuation count.
    let mut words = text.split_whitespace().peekable();
    if words.peek().is_some_and(|word| is_scene_number_token(word)) {
        words.next();
    }
    if let Some(label) = words.next()
        && matches!(
            label.to_ascii_uppercase().as_str(),
            "(MORE)" | "(CONTINUED)" | "CONTINUED:" | "(CONT'D)" | "(CONT’D)"
        )
        && (in_page_margin || !text.chars().any(char::is_lowercase))
        && words.all(|word| is_scene_number_token(word) || word.chars().all(|c| c == '*'))
    {
        return true;
    }

    let mut rest = text.to_ascii_uppercase();
    rest.retain(|c| !c.is_whitespace());
    let leading_digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    rest.drain(..leading_digits);
    let mut removed_marker = false;
    for marker in [
        "(MORE)",
        "(CONTINUED)",
        "CONTINUED:",
        "(CONT'D)",
        "(CONT’D)",
    ] {
        while let Some(without_marker) = rest.strip_prefix(marker) {
            rest = without_marker.to_owned();
            removed_marker = true;
        }
    }
    if removed_marker
        && !rest
            .chars()
            .any(|character| character.is_ascii_alphabetic())
    {
        return in_page_margin || !text.chars().any(char::is_lowercase);
    }
    if !in_page_margin {
        return false;
    }

    // Scanned page headers commonly confuse Courier `I` with `L`, and `D` with `0`.
    // Compare only the marker letters so punctuation damage such as `CONTINUE0:` is
    // filtered without broadly discarding ordinary action lines.
    let characters = rest.chars().collect::<Vec<_>>();
    let marker = characters
        .iter()
        .enumerate()
        .filter_map(|(index, character)| {
            if !character.is_ascii_alphanumeric() {
                return None;
            }
            let character = match character.to_ascii_uppercase() {
                'L' | '1' => 'I',
                '0' if !characters[index + 1..]
                    .iter()
                    .any(|character| character.is_ascii_alphabetic()) =>
                {
                    'D'
                }
                character => character,
            };
            Some(character)
        })
        .collect::<String>();
    if matches!(marker.as_str(), "MORE" | "CONTINUED" | "CONTD") {
        return true;
    }

    for expected in ["CONTINUED", "CONTD", "MORE"] {
        let Some(position) = marker.find(expected) else {
            continue;
        };
        let before = &marker[..position];
        let after = &marker[position + expected.len()..];
        let is_page_number_padding = |padding: &str| {
            padding.len() <= 4
                && padding
                    .chars()
                    .all(|character| character.is_ascii_digit() || matches!(character, 'M' | 'I'))
        };
        if is_page_number_padding(before) && is_page_number_padding(after) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::is_continuation_marker;

    #[test]
    fn ambiguous_markers_need_the_page_margin() {
        for text in ["42", "More.", "MORE!", "(more)", "Continued."] {
            assert!(!is_continuation_marker(text, false), "{text}");
        }
        for text in ["(MORE)", "(CONT’D)", "17 CONTINUED:"] {
            assert!(is_continuation_marker(text, false), "{text}");
        }
        for text in ["(More)", "MORE", "21 CONTINUE0:", "CONTINUED 12"] {
            assert!(is_continuation_marker(text, true), "{text}");
        }
    }
}

pub(in crate::pdf_import) fn is_front_matter_page(lines: &[LineFragment]) -> bool {
    if lines.is_empty() {
        return false;
    }
    // A separate continuation of a set list can contain only omitted locations.
    // Numbered "12 OMITTED 12" screenplay scenes do not match this note heading.
    if lines.len() <= 8
        && matches!(
            lines[0].text.trim().to_ascii_uppercase().as_str(),
            "OMITTED:" | "OMMITTED:"
        )
    {
        return true;
    }
    let label = |text: &str| {
        text.trim()
            .trim_end_matches([':', '.', ' '])
            .to_ascii_uppercase()
    };
    let early_labels = lines
        .iter()
        .take(12)
        .map(|line| label(&line.text))
        .collect::<Vec<_>>();
    let has = |name: &str| early_labels.iter().any(|text| text == name);
    // Short list headings need supporting labels: a film titled CAST, or a character
    // saying "Cast", must not be mistaken for a production cast/set-list page.
    if (has("CAST") && has("GUEST CAST"))
        || (lines.iter().any(|line| label(&line.text) == "SETS")
            && lines.iter().any(|line| label(&line.text) == "INTERIORS")
            && lines.iter().any(|line| label(&line.text) == "EXTERIORS"))
    {
        return true;
    }

    // Some older television scripts put the cast list on the same page as two side-by-side
    // location columns, but omit a separate "SETS" heading. Require several lines between
    // CAST and both location labels, and a wide horizontal gap between the labels, so dialogue
    // or action that happens to mention these words does not hide a screenplay page.
    let cast = lines.iter().find(|line| label(&line.text) == "CAST");
    let interiors = lines.iter().find(|line| label(&line.text) == "INTERIORS");
    let exteriors = lines.iter().find(|line| label(&line.text) == "EXTERIORS");
    if let (Some(cast), Some(interiors), Some(exteriors)) = (cast, interiors, exteriors) {
        let location_start = interiors.y.min(exteriors.y);
        let list_entries = lines
            .iter()
            .filter(|line| line.y > cast.y && line.y + 8.0 < location_start)
            .count();
        if location_start > cast.y + 24.0
            && list_entries >= 4
            && (interiors.min_x - exteriors.min_x).abs() >= 120.0
        {
            return true;
        }
    }
    const FRONT_MATTER_KEYWORDS: &[&str] = &[
        "CAST LIST",
        "CAST OF CHARACTERS",
        "CHARACTER LIST",
        "SERIES REGULARS",
        "SET LIST",
        "SETS LIST",
        "LOCATION LIST",
        "DAY/NIGHT BREAKDOWN",
        "DAY / NIGHT BREAKDOWN",
        "SHOOTING SCHEDULE",
        "ONE LINER",
        "EPISODE SUMMARY",
    ];

    for line in lines.iter().take(10) {
        let upper = line.text.trim().to_uppercase();
        let clean = upper.trim_end_matches([':', '.', ' ']);
        for &kw in FRONT_MATTER_KEYWORDS {
            if clean == kw
                || clean.starts_with(&format!("{kw} "))
                || clean.starts_with(&format!("{kw} -"))
                || clean.ends_with(&format!(" {kw}"))
                || clean.ends_with(&format!("- {kw}"))
            {
                return true;
            }
        }
    }
    false
}

pub(in crate::pdf_import) fn is_page_header_or_noise(text: &str, min_x: f32) -> bool {
    let trimmed = text.trim();
    // Don't filter out actual scene headings or shots that appear at the top of a page
    if is_scene_heading(trimmed) || is_shot(trimmed) {
        return false;
    }
    // Sitcom section letters are printed beside the page number in the header.
    // This function is called only inside the header/footer bands.
    if min_x >= 450.0
        && trimmed.len() == 3
        && trimmed.starts_with('(')
        && trimmed.ends_with(')')
        && trimmed.as_bytes()[1].is_ascii_uppercase()
    {
        return true;
    }

    let stripped = trimmed.trim_matches(|c: char| c.is_ascii_digit() || c == '.' || c == ' ');
    if stripped.is_empty() {
        return true;
    }

    // Lone page numbers at the right margin
    if min_x >= 450.0 && stripped.is_empty() {
        return true;
    }

    // Header ending with page number, e.g. "March 9th 2.", "Draft Name 44.", "BUFF REVISED 12."
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    if let [production, page] = tokens.as_slice()
        && production
            .strip_prefix('#')
            .is_some_and(|number| number.len() >= 3 && number.bytes().all(|c| c.is_ascii_digit()))
        && super::super::screenplay::is_scene_number_token(page.trim_end_matches(','))
    {
        return true;
    }
    if let Some(&last) = tokens.last() {
        let clean_last = last.trim_matches('.');
        if clean_last.chars().all(|c| c.is_ascii_digit())
            && !clean_last.is_empty()
            && (tokens.len() == 1
                || tokens.len() <= 5
                    && trimmed
                        .chars()
                        .all(|c| !c.is_alphabetic() || c.is_uppercase())
                    && (tokens.first() == Some(&"PAGE")
                        || trimmed.contains(" - ")
                        || trimmed.contains("REVISED")
                        || trimmed.contains("DRAFT")))
        {
            return true;
        }
    }
    // Also handle when a trailing dot was parsed as a separate token: e.g. "March 9th 2 ."
    if tokens.len() >= 2 && tokens.last() == Some(&".") {
        let second_last = tokens[tokens.len() - 2].trim_matches('.');
        if second_last.chars().all(|c| c.is_ascii_digit()) && !second_last.is_empty() {
            return true;
        }
    }

    let upper = trimmed.to_uppercase();
    const MONTHS: &[&str] = &[
        "JANUARY",
        "FEBRUARY",
        "MARCH",
        "APRIL",
        "MAY",
        "JUNE",
        "JULY",
        "AUGUST",
        "SEPTEMBER",
        "OCTOBER",
        "NOVEMBER",
        "DECEMBER",
        "JAN",
        "FEB",
        "MAR",
        "APR",
        "JUN",
        "JUL",
        "AUG",
        "SEP",
        "SEPT",
        "OCT",
        "NOV",
        "DEC",
    ];
    let contains_month = MONTHS.iter().any(|&m| {
        upper
            .split(|c: char| !c.is_alphabetic())
            .any(|word| word == m)
    });

    const REVISION_WORDS: &[&str] = &[
        "BLUE",
        "PINK",
        "YELLOW",
        "WHITE",
        "GREEN",
        "GOLDENROD",
        "BUFF",
        "SALMON",
        "CHERRY",
        "SECOND",
        "THIRD",
        "FOURTH",
        "FINAL",
        "REVISED",
        "REV.",
        "DRAFT",
    ];
    let contains_rev = upper
        .split_whitespace()
        .any(|word| REVISION_WORDS.contains(&word.trim_matches([':', ',', '(', ')'])));
    let has_date_chars = upper.contains('/') || upper.contains('(') || upper.contains(')');
    let has_digits = upper.chars().any(|c| c.is_ascii_digit());
    let short_label = tokens.len() <= 6
        && !trimmed.ends_with(['!', '?'])
        && trimmed
            .chars()
            .all(|c| !c.is_alphabetic() || c.is_uppercase());
    let metadata_word = |token: &&str| {
        let word = token.trim_matches(|c: char| !c.is_alphanumeric());
        word.is_empty()
            || word
                .chars()
                .all(|c| c.is_ascii_digit() || matches!(c, '/' | '-' | '.'))
            || MONTHS.contains(&word.to_ascii_uppercase().as_str())
            || REVISION_WORDS.contains(&word.to_ascii_uppercase().as_str())
            || matches!(
                word.to_ascii_uppercase().as_str(),
                "SCRIPT" | "PAGES" | "PAGE" | "DATE"
            )
    };
    let date_label = tokens.len() <= 5
        && has_digits
        && (contains_month || has_date_chars)
        && tokens.iter().all(metadata_word);
    if (contains_rev && short_label && tokens.iter().all(metadata_word))
        || date_label
        || (short_label && has_date_chars && (upper.contains("MM/") || upper.contains("YYYY")))
    {
        return true;
    }
    if upper.starts_with("PAGE ") && short_label
        || short_label && (upper.starts_with("REV. ") || upper.starts_with("REVISED "))
    {
        return true;
    }
    false
}
