use super::text_utils::is_all_caps;

const SCENE_TIMES: &[&str] = &[
    "LATER THAT NIGHT",
    "LATER THAT DAY",
    "THE NEXT MORNING",
    "THE NEXT DAY",
    "MOMENTS LATER",
    "EARLY MORNING",
    "SAME TIME",
    "CONTINUOUS",
    "AFTERNOON",
    "MORNING",
    "EVENING",
    "NIGHT",
    "LATER",
    "DAWN",
    "DUSK",
    "SUNRISE",
    "SUNSET",
    "SAME",
    "DAY",
];

pub(in crate::pdf_import) fn parse_scene_heading(
    text: &str,
) -> Option<(Option<String>, String, bool)> {
    let trimmed = text.trim().trim_end_matches(['*', ' ']).trim();
    if trimmed.is_empty() {
        return None;
    }

    let (cleaned, label_num) = strip_scene_number_labels(trimmed);
    let mut leading_num = None;
    let heading_text = if let Some((first_tok, rest)) = cleaned.split_once(char::is_whitespace)
        && let Some(scene_number) = normalized_scene_number_token(first_tok)
    {
        leading_num = Some(scene_number);
        rest.trim()
    } else {
        cleaned.as_str()
    };

    let (heading_text, trailing_num) = strip_trailing_scene_number(
        heading_text,
        leading_num.as_deref().or(label_num.as_deref()),
    );
    let heading_text = normalize_scene_heading_text(heading_text);
    let heading_upper = heading_text.to_uppercase();
    let numbered = leading_num.is_some() || label_num.is_some() || trailing_num.is_some();
    let mirrored = leading_num.is_some() && leading_num == trailing_num;

    // Check for OMITTED scenes: e.g. "12 OMITTED 12", "OMITTED", "SCENE 12 OMITTED"
    let deletion = heading_upper.trim_end_matches('.');
    if (numbered && matches!(deletion, "SCENE DELETED" | "DELETED SCENE" | "DELETED"))
        || heading_upper == "OMITTED"
        || heading_upper == "SCENE OMITTED"
        || heading_upper.starts_with("OMITTED ")
        || heading_upper.ends_with(" OMITTED")
        || (heading_upper.starts_with("SCENE ") && heading_upper.ends_with(" OMITTED"))
    {
        let num = leading_num.or(label_num).or(trailing_num);
        let heading = if heading_upper.starts_with("OMITTED (") {
            heading_text.to_string()
        } else {
            "OMITTED".to_string()
        };
        return Some((num, heading, true));
    }

    let prefixed = has_scene_heading_prefix(&heading_upper);
    if (is_all_caps(&heading_text) && prefixed)
        || (prefixed
            && has_interior_exterior_prefix(&heading_upper)
            && [" - ", " – ", " — "]
                .iter()
                .any(|dash| heading_text.contains(dash)))
        || (numbered
            && (is_numbered_location_line(&heading_text)
                || is_numbered_visual_heading(&heading_upper) && is_all_caps(&heading_text)
                || super::line_classification::is_shot(&heading_text)))
        || mirrored && is_mirrored_scene_text(&heading_text)
    {
        let num = leading_num.or(label_num).or(trailing_num);
        return Some((num, heading_text, false));
    }

    None
}

/// Isolated matching numbers in both gutters identify a numbered heading even
/// when the wording is a camera instruction or a location without an INT./EXT. prefix.
pub(in crate::pdf_import) fn is_mirrored_scene_text(text: &str) -> bool {
    is_all_caps(text)
}

fn is_numbered_visual_heading(upper: &str) -> bool {
    [
        "RESUME",
        "BACK TO",
        "BACK IN",
        "VISION",
        "MEMORY FLASH",
        "FLASHBACK",
        "FLASH BACK",
        "FLASH -",
        "INTERCUT",
        "INTERCUTTING",
        "NEW ANGLE",
        "ANGLE FROM",
        "ANGLE THROUGH",
        "TIGHT ON",
        "CLOSER ON",
        "WIDER TO",
    ]
    .iter()
    .any(|prefix| {
        upper
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with([' ', ':', '.', '-', '–', '—']))
    })
}

/// Split an outline row when a printed location and time are followed by prose.
/// Time qualifiers and dates enclosed in parentheses stay with the heading.
pub(in crate::pdf_import) fn split_inline_location(text: &str) -> Option<(&str, &str)> {
    let upper = text.to_ascii_uppercase();
    let location = upper.strip_prefix("RESUME ").unwrap_or(&upper);
    if !has_interior_exterior_prefix(location) {
        return None;
    }
    text.char_indices().find_map(|(index, delimiter)| {
        if !matches!(delimiter, '.' | ':' | '-' | '–' | '—') {
            return None;
        }
        let heading = text[..index].trim_end();
        let after = &text[index + delimiter.len_utf8()..];
        let action = after.trim_start();
        if !after.starts_with(char::is_whitespace)
            || action.starts_with(['(', '[', '-', '–', '—'])
            || !action.chars().any(char::is_alphabetic)
        {
            return None;
        }
        let time = upper[..heading.len()].trim_end();
        let time = if time.ends_with(')')
            && let Some((before, _)) = time.rsplit_once('(')
        {
            before.trim_end()
        } else {
            time
        };
        let timed = SCENE_TIMES.iter().any(|qualifier| {
            time.strip_suffix(qualifier)
                .is_some_and(|before| before.trim_end().ends_with(['-', '–', '—', '=']))
        });
        let more_timing = SCENE_TIMES.iter().any(|qualifier| {
            action.strip_prefix(qualifier).is_some_and(|rest| {
                rest.is_empty() || rest.trim_start().starts_with(['-', '–', '—', '.', ':'])
            })
        });
        (timed && !more_timing).then_some((heading, action))
    })
}

/// Repair scene-heading separators that OCR commonly drops or confuses with an equals sign.
/// Keep the original hyphen, en dash, or em dash when a printed separator is present.
fn normalize_scene_heading_text(text: &str) -> String {
    let characters = text.chars().collect::<Vec<_>>();
    let mut normalized = String::with_capacity(text.len());
    let mut has_separator = false;
    let mut index = 0;
    while index < characters.len() {
        let character = characters[index];
        let separator = matches!(character, '-' | '–' | '—' | '=');
        let surrounded = character == '='
            || index > 0 && characters[index - 1].is_whitespace()
            || characters
                .get(index + 1)
                .is_some_and(|next| next.is_whitespace());
        if separator && surrounded {
            while normalized.ends_with(char::is_whitespace) {
                normalized.pop();
            }
            normalized.push(' ');
            normalized.push(if character == '=' { '-' } else { character });
            normalized.push(' ');
            has_separator = true;
            index += 1;
            while index < characters.len()
                && (characters[index].is_whitespace()
                    || matches!(characters[index], '-' | '–' | '—' | '='))
            {
                index += 1;
            }
        } else {
            normalized.push(character);
            index += 1;
        }
    }
    let mut normalized = normalized.trim().to_owned();
    let upper = normalized.to_ascii_uppercase();
    if !has_separator {
        for &suffix in SCENE_TIMES {
            if upper.ends_with(suffix) {
                let split = normalized.len() - suffix.len();
                if split > 0 && normalized[..split].ends_with(char::is_whitespace) {
                    let location = normalized[..split].trim_end();
                    if !location.ends_with(['.', ':']) {
                        normalized = format!("{location} - {}", &normalized[split..]);
                    }
                    break;
                }
            }
        }
    }
    normalized
}

pub(in crate::pdf_import) fn is_numbered_location_line(text: &str) -> bool {
    let text = text.replace(['–', '—'], "-");
    is_all_caps(&text)
        && text.contains(" - ")
        && [
            " - DAY",
            " - NIGHT",
            " - CONTINUOUS",
            " - LATER",
            " - SAME TIME",
        ]
        .iter()
        .any(|suffix| text.ends_with(suffix))
}

fn strip_scene_number_labels(text: &str) -> (String, Option<String>) {
    let mut heading = text.trim().to_string();
    let mut scene_number = None;

    let mut leading = heading.splitn(3, char::is_whitespace);
    if leading
        .next()
        .is_some_and(|marker| marker.eq_ignore_ascii_case("SC"))
        && let (Some(number), Some(rest)) = (leading.next(), leading.next())
        && is_scene_number_token(number)
        && has_scene_heading_prefix(&rest.to_uppercase())
    {
        scene_number = normalized_scene_number_token(number);
        heading = rest.trim().to_string();
    }

    loop {
        let Some((before_number, number)) = heading.rsplit_once(char::is_whitespace) else {
            break;
        };
        let Some(normalized_number) = normalized_scene_number_token(number) else {
            break;
        };
        let before_number = before_number.trim_end();
        let Some((before_marker, marker)) = before_number.rsplit_once(char::is_whitespace) else {
            break;
        };

        let before_marker = before_marker.trim_end();
        let cleaned = if marker.eq_ignore_ascii_case("SC") {
            before_marker.to_string()
        } else if let Some(prefix) = marker.strip_suffix("SC")
            && !prefix.is_empty()
        {
            format!("{} {prefix}", before_marker)
        } else {
            break;
        };
        if !has_scene_heading_prefix(&cleaned.to_uppercase()) {
            break;
        }

        scene_number.get_or_insert(normalized_number);
        heading = cleaned;
    }

    (heading, scene_number)
}

fn strip_trailing_scene_number<'a>(
    heading: &'a str,
    leading_number: Option<&str>,
) -> (&'a str, Option<String>) {
    if let Some((before, last_tok)) = heading.rsplit_once(char::is_whitespace)
        && let Some(scene_number) = normalized_scene_number_token(last_tok)
        && (last_tok.starts_with('#') && last_tok.ends_with('#')
            || leading_number.is_some_and(|leading| scene_number.eq_ignore_ascii_case(leading)))
    {
        return (before.trim_end(), Some(scene_number));
    }
    // A figure within the heading, such as ROOM 101 or a flashback year, is
    // ordinary text. Isolated right-margin labels are handled by row geometry.
    (heading, None)
}

pub(in crate::pdf_import) fn is_scene_number_token(text: &str) -> bool {
    normalized_scene_number_token(text).is_some()
}

pub(in crate::pdf_import) fn normalized_scene_number_token(text: &str) -> Option<String> {
    let clean = text
        .trim()
        .trim_matches(|character: char| matches!(character, '*' | '#' | '.'))
        .trim();
    if clean.is_empty() || clean.len() > 10 {
        return None;
    }
    if let Some(number) = clean
        .strip_prefix('(')
        .and_then(|text| text.strip_suffix(')'))
        && number.starts_with(|c: char| c.is_ascii_digit())
        && number.bytes().all(|c| c.is_ascii_alphanumeric())
    {
        return Some(number.to_ascii_uppercase());
    }
    // Multi-camera scripts label scenes by section and number: A(1), C(14A).
    if let Some((section, number)) = clean.split_once('(')
        && section.len() == 1
        && section.bytes().all(|c| c.is_ascii_alphabetic())
        && let Some(number) = number.strip_suffix(')')
        && !number.is_empty()
        && number.as_bytes()[0].is_ascii_digit()
        && number.bytes().all(|c| c.is_ascii_alphanumeric())
    {
        return Some(clean.to_ascii_uppercase());
    }
    let valid = clean.split(['-', '/']).all(|component| {
        let digits = component.trim_start_matches(|c: char| c.is_ascii_alphabetic());
        let prefix_len = component.len() - digits.len();
        let suffix = digits.trim_start_matches(|c: char| c.is_ascii_digit());
        let suffix_letters = suffix.trim_end_matches(|c: char| c.is_ascii_digit());
        prefix_len <= 1
            && suffix.len() < digits.len()
            && suffix_letters.len() <= 2
            && suffix.len() - suffix_letters.len() <= 3
            && suffix_letters.bytes().all(|c| c.is_ascii_alphabetic())
    });
    valid.then(|| clean.to_ascii_uppercase())
}

fn has_interior_exterior_prefix(upper: &str) -> bool {
    ["INT", "EXT", "EST", "I/E", "E/I", "INTERIOR", "EXTERIOR"]
        .iter()
        .any(|prefix| {
            upper.strip_prefix(prefix).is_some_and(|rest| {
                rest.starts_with(['.', ' ', '/', '-']) && !rest.trim_matches(['.', ' ']).is_empty()
            })
        })
}

pub(in crate::pdf_import) fn has_scene_heading_prefix(upper: &str) -> bool {
    // A black or white screen can be the opening location in an unnumbered script.
    // Keep this narrow so ordinary descriptions of darkness remain action.
    if upper == "BLACK SCREEN"
        || upper == "WHITE SCREEN"
        || ["BLACK.", "WHITE.", "BLACK SCREEN.", "WHITE SCREEN."]
            .iter()
            .any(|prefix| upper.starts_with(prefix))
    {
        return true;
    }
    const SEQUENCE_PREFIXES: &[&str] = &[
        "MONTAGE:",
        "MONTAGE -",
        "MONTAGE ",
        "SUPERCUT:",
        "SUPERCUT -",
        "SUPERCUT ",
        "FLASHBACK:",
        "FLASHBACK -",
    ];
    if has_interior_exterior_prefix(upper)
        || SEQUENCE_PREFIXES
            .iter()
            .any(|&prefix| upper.starts_with(prefix))
        || upper == "SERIES OF SHOTS"
        || upper
            .strip_prefix("SERIES OF SHOTS")
            .is_some_and(|rest| rest.starts_with([':', ' ', '-', '–', '—']))
    {
        return true;
    }
    if upper.starts_with("INSIDE ") || upper.starts_with("OUTSIDE ") {
        return upper.contains(" - ") || upper.contains(" — ") || upper.contains(" – ");
    }
    if upper.starts_with("ON ") {
        let normalized = upper.replace(['–', '—'], "-");
        return [
            " - DAY",
            " - NIGHT",
            " - MORNING",
            " - EVENING",
            " - DAWN",
            " - DUSK",
            " - CONTINUOUS",
            " - LATER",
            " - MOMENTS LATER",
            " - SAME TIME",
        ]
        .iter()
        .any(|suffix| normalized.ends_with(suffix));
    }
    // A bare `SPACE.` is common action prose at the end of a sentence (for example,
    // "staring into space."). Keep standalone `SPACE` and labeled space slugs valid.
    if upper == "SPACE" || upper.starts_with("SPACE -") || upper.starts_with("SPACE:") {
        return true;
    }
    false
}

pub(in crate::pdf_import) fn is_scene_heading(text: &str) -> bool {
    parse_scene_heading(text).is_some()
}
