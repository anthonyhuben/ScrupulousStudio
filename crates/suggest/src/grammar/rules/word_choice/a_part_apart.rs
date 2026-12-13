//! Adapted from Harper's `a_part` rule for common screenplay prose mistakes.
use super::super::word_choice_support::{case_like, token_gap_is_whitespace, tokenize};
use crate::{Issue, IssueKind};

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();

    for index in 0..tokens.len() {
        let first = tokens.get(index).map(String::as_str).unwrap_or("");
        let second = tokens.get(index + 1).map(String::as_str).unwrap_or("");
        let third = tokens.get(index + 2).map(String::as_str).unwrap_or("");
        let contiguous_two = token_gap_is_whitespace(text, &spans, index, index + 1);
        let contiguous_three =
            contiguous_two && token_gap_is_whitespace(text, &spans, index + 1, index + 2);

        let (last_index, replacements, message) = match (first, second, third) {
            ("apart", "of", _) if contiguous_two => (
                index + 1,
                vec!["a part of", "apart from"],
                "Choose “a part of” for a piece belonging to something, or “apart from” to mean except for.",
            ),
            ("a", "part", "from") if contiguous_three => (
                index + 2,
                vec!["apart from", "a part of"],
                "Choose “apart from” to mean except for, or “a part of” for a piece; keep “a part from” when describing where a piece came from.",
            ),
            ("fall", "a", "part") if contiguous_three => (
                index + 2,
                vec!["fall apart"],
                "The phrase meaning “collapse into pieces” is “fall apart.”",
            ),
            ("far", "a", "part") if contiguous_three => (
                index + 2,
                vec!["far apart"],
                "Use “far apart” when describing distance.",
            ),
            _ => continue,
        };

        let (Some((start, _)), Some((_, end))) = (spans.get(index), spans.get(last_index)) else {
            continue;
        };
        let Some(sample) = text.get(*start..*end) else {
            continue;
        };
        let suggestions = replacements
            .into_iter()
            .map(|replacement| case_like(replacement, sample))
            .collect();
        issues.push(Issue {
            start: *start,
            end: *end,
            kind: IssueKind::Grammar,
            message: message.into(),
            suggestions,
        });
    }
    issues
}
