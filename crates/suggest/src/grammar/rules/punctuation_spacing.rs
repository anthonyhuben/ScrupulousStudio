//! Adapted from Harper harper-core/src/linting/comma_fixes.rs where the punctuation rule applies to screenplay prose.

use crate::{Issue, IssueKind, words};

fn check_punctuation_spacing(text: &str, issues: &mut Vec<Issue>) {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for pair in chars.windows(2) {
        let [(space_start, space), (punct_start, punctuation)] = pair else {
            continue;
        };
        if space.is_whitespace() && matches!(punctuation, ',' | '.' | ';' | ':' | '!' | '?') {
            let punct_end = *punct_start + punctuation.len_utf8();
            let punct = text.get(*punct_start..punct_end).unwrap_or("");
            issues.push(Issue {
                start: *space_start,
                end: punct_end,
                kind: IssueKind::Grammar,
                message: "Remove the space before the punctuation".into(),
                suggestions: vec![punct.to_string()],
            });
        }
    }

    let spans = words(text);
    for pair in spans.windows(2) {
        let [(left_start, left_end), (right_start, right_end)] = pair else {
            continue;
        };
        let (Some(left), Some(right), Some(gap)) = (
            text.get(*left_start..*left_end),
            text.get(*right_start..*right_end),
            text.get(*left_end..*right_start),
        ) else {
            continue;
        };
        if !matches!(gap, "," | ";" | ":")
            || left.chars().all(char::is_numeric) && right.chars().all(char::is_numeric)
            || gap == ":" && is_clock_time(left, right)
        {
            continue;
        }
        let punctuation_end = *left_end + gap.len();
        issues.push(Issue {
            start: *left_end,
            end: punctuation_end,
            kind: IssueKind::Grammar,
            message: "Use a space after punctuation".into(),
            suggestions: vec![format!("{gap} ")],
        });
    }
}

fn is_clock_time(hour: &str, minute_and_meridiem: &str) -> bool {
    let bytes = minute_and_meridiem.as_bytes();
    if bytes.len() != 4
        || !bytes[..2].iter().all(u8::is_ascii_digit)
        || !(minute_and_meridiem[2..].eq_ignore_ascii_case("am")
            || minute_and_meridiem[2..].eq_ignore_ascii_case("pm"))
    {
        return false;
    }
    let Ok(hour) = hour.parse::<u8>() else {
        return false;
    };
    let Ok(minutes) = minute_and_meridiem[..2].parse::<u8>() else {
        return false;
    };
    (1..=12).contains(&hour) && minutes <= 59
}

pub fn check(text: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    check_punctuation_spacing(text, &mut issues);
    issues
}
