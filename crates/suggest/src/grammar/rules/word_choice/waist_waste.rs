//! Adapted from Harper's `waist_waste` rule for clear abstract-noun contexts.
use super::super::word_choice_support::{token_gap_is_whitespace, tokenize, word_choice_issue};
use crate::Issue;

const ABSTRACT_NOUNS: &[&str] = &["effort", "money", "resources", "space", "time"];

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 0..tokens.len().saturating_sub(2) {
        if tokens.get(index).is_none_or(|word| word != "waist")
            || tokens.get(index + 1).is_none_or(|word| word != "of")
            || tokens
                .get(index + 2)
                .is_none_or(|word| !ABSTRACT_NOUNS.contains(&word.as_str()))
            || !token_gap_is_whitespace(text, &spans, index, index + 1)
            || !token_gap_is_whitespace(text, &spans, index + 1, index + 2)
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
            "waste",
            "Use “waste” for careless or unnecessary use; “waist” is part of the body.",
        ));
    }
    issues
}
