//! Corrects the idiom `could care less` when it is used to mean indifference.

use super::super::word_choice_support::{case_like, token_gap_is_whitespace, tokenize};
use crate::{Issue, IssueKind};

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 0..tokens.len().saturating_sub(2) {
        let modal = tokens.get(index).map(String::as_str).unwrap_or("");
        if !matches!(modal, "could" | "couldn't" | "couldn’t")
            || tokens.get(index + 1).map(String::as_str) != Some("care")
            || tokens.get(index + 2).map(String::as_str) != Some("less")
            || !token_gap_is_whitespace(text, &spans, index, index + 1)
            || !token_gap_is_whitespace(text, &spans, index + 1, index + 2)
        {
            continue;
        }
        if modal != "could" {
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
            message: "The idiom meaning complete indifference is “couldn’t care less”".into(),
            suggestions: vec![case_like("couldn't care less", sample)],
        });
    }
    issues
}
