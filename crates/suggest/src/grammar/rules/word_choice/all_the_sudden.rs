//! Corrects `all the sudden` to the idiom `all of a sudden`.

use super::super::word_choice_support::{case_like, token_gap_is_whitespace, tokenize};
use crate::{Issue, IssueKind};

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 0..tokens.len().saturating_sub(2) {
        if tokens.get(index).map(String::as_str) != Some("all")
            || tokens.get(index + 1).map(String::as_str) != Some("the")
            || tokens.get(index + 2).map(String::as_str) != Some("sudden")
            || !token_gap_is_whitespace(text, &spans, index, index + 1)
            || !token_gap_is_whitespace(text, &spans, index + 1, index + 2)
        {
            continue;
        }
        let (Some((start, _)), Some((_, end))) = (spans.get(index), spans.get(index + 2)) else {
            continue;
        };
        let Some(sample) = text.get(*start..*end) else {
            continue;
        };
        issues.push(Issue {
            start: *start,
            end: *end,
            kind: IssueKind::Grammar,
            message: "The standard idiom is “all of a sudden”".into(),
            suggestions: vec![case_like("all of a sudden", sample)],
        });
    }
    issues
}
