//! Adapts Harper's `loose`/`lose` confusion checks to unambiguous loss phrases.
//! Pattern informed by Harper's `weir_rules/ToLoseTooLoose.weir`.

use super::super::word_choice_support::{token_gap_is_whitespace, tokenize, word_choice_issue};
use crate::Issue;

const HELPERS: &[&str] = &[
    "can",
    "can't",
    "can’t",
    "cannot",
    "could",
    "couldn't",
    "couldn’t",
    "did",
    "didn't",
    "might",
    "must",
    "should",
    "shouldn't",
    "shouldn’t",
    "to",
    "will",
    "won't",
    "won’t",
    "would",
    "wouldn't",
    "wouldn’t",
];
const OBJECTS: &[&str] = &[
    "control", "ground", "money", "sight", "sleep", "time", "touch", "track", "weight",
];

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 0..tokens.len().saturating_sub(1) {
        if tokens.get(index).map(String::as_str) != Some("loose") {
            continue;
        }
        let previous = index
            .checked_sub(1)
            .and_then(|i| tokens.get(i))
            .map(String::as_str)
            .unwrap_or("");
        let next = tokens.get(index + 1).map(String::as_str).unwrap_or("");
        if !HELPERS.contains(&previous)
            || !OBJECTS.contains(&next)
            || !token_gap_is_whitespace(text, &spans, index, index + 1)
            || index == 0
            || !token_gap_is_whitespace(text, &spans, index - 1, index)
        {
            continue;
        }
        let Some((start, end)) = spans.get(index).copied() else {
            continue;
        };
        let Some(sample) = text.get(start..end) else {
            continue;
        };
        issues.push(word_choice_issue(
            start,
            end,
            sample,
            "lose",
            "Use “lose” for failing to keep or find something; “loose” means not tight.",
        ));
    }
    issues
}
