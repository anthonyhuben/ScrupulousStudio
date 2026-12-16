use super::super::text_utils::is_all_caps;

pub(in crate::pdf_import) fn is_shot(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    let upper = trimmed.to_uppercase();
    let all_caps = is_all_caps(trimmed);
    let explicit_prefix = has_explicit_shot_prefix(trimmed, &upper);
    if !all_caps && !explicit_prefix {
        return false;
    }
    const SHOT_PREFIXES: &[&str] = &[
        "ANGLE ON",
        "ANGLE AT",
        "ANGLE -",
        "ANOTHER ANGLE",
        "OPEN ON",
        "REVERSE ON",
        "TITLE ON SCREEN",
        "CLOSE ON",
        "CLOSE-UP",
        "CLOSE UP",
        "CLOSEUP",
        "EXTREME CLOSE-UP",
        "EXTREME CLOSE UP",
        "ECU",
        "CU ON",
        "WIDE SHOT",
        "POV",
        "P.O.V.",
        "PAN TO",
        "INSERT",
        "INSERT -",
        "INSERT:",
        "BACK TO SCENE",
        "TRACKING SHOT",
        "MOVING SHOT",
        "AERIAL SHOT",
        "TWO SHOT",
        "SUPER:",
        "SUPERIMPOSE:",
        "CHYRON:",
        "TITLE CARD:",
        "TITLE CARD -",
        "OVER BLACK",
        "ON BLACK",
        "BACK ON",
        "FROM ABOVE",
    ];
    // Visual inserts are often written as a subject followed by a camera treatment.
    let visual_suffix = all_caps
        && trimmed.len() <= 120
        && [
            " - SLOW MOTION",
            " - NORMAL SPEED",
            " - EXTREME CLOSE-UP",
            " - CLOSE-UP",
            " - LONG SHOT",
            " - WIDE SHOT",
        ]
        .iter()
        .any(|suffix| upper.ends_with(suffix));
    explicit_prefix
        || visual_suffix
        || (trimmed.len() <= 80
            && SHOT_PREFIXES
                .iter()
                .any(|prefix| has_word_boundary_prefix(&upper, prefix)))
}

/// Some scripts capitalize only the shot label and leave its description in
/// sentence case, for example `CLOSE ON: the window` or `INSERT: a letter`.
/// Require a recognizable shot cue and a cue-style initial word so ordinary
/// action prose such as `her photo` is not promoted based on capitalization.
fn has_explicit_shot_prefix(text: &str, upper: &str) -> bool {
    if !is_all_caps(text) {
        let Some(first_word) = text.split_whitespace().next() else {
            return false;
        };
        let first_word = first_word.trim_matches(|character: char| !character.is_alphabetic());
        let title_cased = first_word.chars().next().is_some_and(char::is_uppercase)
            && first_word.chars().skip(1).all(char::is_lowercase);
        if first_word.is_empty() || (!is_all_caps(first_word) && !title_cased) {
            return false;
        }
    }

    const PREFIXES: &[&str] = &[
        "ANGLE ON",
        "ANGLE AT",
        "ANGLE -",
        "ANOTHER ANGLE",
        "CLOSE ON",
        "CLOSE-UP",
        "CLOSE UP",
        "CLOSEUP",
        "EXTREME CLOSE-UP",
        "EXTREME CLOSE UP",
        "CU ON",
        "WIDE SHOT",
        "TWO SHOT",
        "POV",
        "P.O.V.",
        "PAN TO",
        "OPEN ON",
        "REVERSE ON",
        "TITLE ON SCREEN",
        "TEXT ON SCREEN",
        "ON THE SCREEN",
        "BACK ON",
        "FROM ABOVE",
        "SUBLIMINAL FLASH",
        "FLASH FRAME",
        "FLASH CUT",
        "INSERT SHOT",
        "INSERT SHOTS",
        "BACK TO SCENE",
        "TRACKING SHOT",
        "MOVING SHOT",
        "AERIAL SHOT",
    ];
    if PREFIXES
        .iter()
        .any(|prefix| has_word_boundary_prefix(upper, prefix))
    {
        return true;
    }

    [
        "INSERT",
        "SUPER",
        "SUPERIMPOSE",
        "CHYRON",
        "TITLE CARD",
        "ON SCREEN",
        "PHONE SCREEN",
        "REVEAL",
    ]
    .iter()
    .any(|label| {
        upper.strip_prefix(label).is_some_and(|rest| {
            let rest = rest.trim_start();
            rest.starts_with(':')
                || rest.starts_with('-')
                || rest.starts_with('–')
                || rest.starts_with('—')
        })
    }) || upper.starts_with("TITLE:")
}

fn has_word_boundary_prefix(text: &str, prefix: &str) -> bool {
    text.strip_prefix(prefix).is_some_and(|rest| {
        rest.is_empty()
            || rest.starts_with(char::is_whitespace)
            || rest.starts_with([':', '-', '–', '—'])
    })
}
