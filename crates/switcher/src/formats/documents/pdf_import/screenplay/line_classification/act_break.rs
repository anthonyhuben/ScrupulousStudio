use super::super::text_utils::is_all_caps;

pub(in crate::pdf_import) fn is_centered_or_act_break(text: &str, min_x: f32) -> bool {
    let upper = text.trim().to_uppercase();
    let normalized = upper
        .trim_matches(['*', '_', '-', '=', '~', '.', ':', '•'])
        .trim();

    const EXACT_MATCHES: &[&str] = &[
        "ACT ONE",
        "ACT TWO",
        "ACT THREE",
        "ACT FOUR",
        "ACT FIVE",
        "ACT SIX",
        "ACT SEVEN",
        "ACT I",
        "ACT II",
        "ACT III",
        "ACT IV",
        "ACT V",
        "ACT VI",
        "ACT 1",
        "ACT 2",
        "ACT 3",
        "ACT 4",
        "ACT 5",
        "END OF ACT ONE",
        "END OF ACT TWO",
        "END OF ACT THREE",
        "END OF ACT FOUR",
        "END OF ACT FIVE",
        "END ACT ONE",
        "END ACT TWO",
        "END ACT THREE",
        "END ACT FOUR",
        "END ACT FIVE",
        "END OF EPISODE",
        "END OF EPISODE ONE",
        "END OF PILOT",
        "END PILOT",
        "END OF SHOW",
        "END OF TEASER",
        "TEASER",
        "OPENING TEASER",
        "COLD OPEN",
        "COLD OPENING",
        "END COLD OPEN",
        "END OF COLD OPEN",
        "PROLOGUE",
        "END OF PROLOGUE",
        "EPILOGUE",
        "END OF EPILOGUE",
        "TAG",
        "END OF TAG",
        "CODA",
        "THE END",
        "FIN",
        "INTERMISSION",
    ];

    if EXACT_MATCHES.contains(&normalized) {
        return true;
    }

    for prefix in ["ACT ", "END OF ACT ", "END ACT "] {
        if let Some(number) = normalized.strip_prefix(prefix)
            && section_number(number.trim_end_matches(':').trim())
        {
            return true;
        }
    }

    // Centered text enclosed in > <
    if text.starts_with('>') && text.ends_with('<') {
        return true;
    }

    // Lines positioned with centered margins (~200pt to ~320pt) that are short act/section markers
    if (190.0..=350.0).contains(&min_x) && is_all_caps(text) {
        for prefix in ["PART ", "EPISODE ", "CHAPTER "] {
            if let Some(number) = normalized.strip_prefix(prefix).and_then(|tail| {
                tail.split(|c: char| c.is_whitespace() || matches!(c, ':' | '.' | '-'))
                    .next()
            }) && section_number(number)
            {
                return true;
            }
        }
    }

    false
}

fn section_number(text: &str) -> bool {
    matches!(
        text,
        "ONE" | "TWO" | "THREE" | "FOUR" | "FIVE" | "SIX" | "SEVEN" | "EIGHT" | "NINE" | "TEN"
    ) || (!text.is_empty()
        && text.len() <= 5
        && (text.bytes().all(|c| c.is_ascii_digit())
            || text.bytes().all(|c| matches!(c, b'I' | b'V' | b'X'))))
}
