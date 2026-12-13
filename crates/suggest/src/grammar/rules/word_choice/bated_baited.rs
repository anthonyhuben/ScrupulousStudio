//! Corrects `baited breath` in the fixed expression `with bated breath`.
//! Adapts Harper's `weir_rules/BatedBreath.weir` phrase rule.

use super::super::word_choice_support::{token_gap_is_whitespace, tokenize, word_choice_issue};
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 1..tokens.len().saturating_sub(1) {
        if tokens.get(index).map(String::as_str) != Some("baited")
            || tokens.get(index + 1).map(String::as_str) != Some("breath")
            || !token_gap_is_whitespace(text, &spans, index, index + 1)
        {
            continue;
        }
        let has_with = tokens.get(index - 1).is_some_and(|word| {
            word == "with" || word == "his" || word == "her" || word == "their"
        });
        if !has_with || !token_gap_is_whitespace(text, &spans, index - 1, index) {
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
            "bated",
            "The fixed expression is “bated breath”; “baited” means lured with bait.",
        ));
    }
    issues
}
