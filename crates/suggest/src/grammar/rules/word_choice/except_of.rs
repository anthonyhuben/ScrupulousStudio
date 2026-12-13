//! Adapted from Harper's `except_of` rule, including its fixed phrase exception.
use super::super::word_choice_support::{token_gap_is_whitespace, tokenize, word_choice_issue};
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 0..tokens.len().saturating_sub(1) {
        if tokens.get(index).is_none_or(|word| word != "except")
            || tokens.get(index + 1).is_none_or(|word| word != "of")
            || !token_gap_is_whitespace(text, &spans, index, index + 1)
            || tokens.get(index + 2).is_some_and(|word| word == "course")
        {
            continue;
        }
        let previous = index
            .checked_sub(1)
            .and_then(|previous| tokens.get(previous))
            .map(String::as_str)
            .unwrap_or("");
        let (target_index, replacement, message) =
            if matches!(previous, "the" | "notable" | "possible") {
                (
                    index,
                    "exception",
                    "Use the noun “exception” in this construction.",
                )
            } else {
                (
                    index + 1,
                    "for",
                    "Use “except for” to introduce an exception.",
                )
            };
        if target_index == index
            && index > 0
            && !token_gap_is_whitespace(text, &spans, index - 1, index)
        {
            continue;
        }
        let Some((start, end)) = spans.get(target_index).copied() else {
            continue;
        };
        let Some(sample) = text.get(start..end) else {
            continue;
        };
        issues.push(word_choice_issue(start, end, sample, replacement, message));
    }
    issues
}
