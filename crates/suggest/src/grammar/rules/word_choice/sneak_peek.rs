//! Corrects `sneak peak` in the common phrase `sneak peek`.

use super::super::word_choice_support::{token_gap_is_whitespace, tokenize, word_choice_issue};
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 0..tokens.len().saturating_sub(1) {
        if tokens.get(index).map(String::as_str) != Some("sneak")
            || tokens.get(index + 1).map(String::as_str) != Some("peak")
            || !token_gap_is_whitespace(text, &spans, index, index + 1)
        {
            continue;
        }
        let Some((start, end)) = spans.get(index + 1).copied() else {
            continue;
        };
        let Some(sample) = text.get(start..end) else {
            continue;
        };
        issues.push(word_choice_issue(
            start,
            end,
            sample,
            "peek",
            "The phrase for a brief preview is “sneak peek.”",
        ));
    }
    issues
}
