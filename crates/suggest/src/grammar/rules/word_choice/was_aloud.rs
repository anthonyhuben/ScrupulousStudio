//! Adapted from Harper's `was_aloud` rule, restricted to permission constructions.
use super::super::word_choice_support::{token_gap_is_whitespace, tokenize, word_choice_issue};
use crate::Issue;

const BE_FORMS: &[&str] = &["am", "are", "be", "been", "is", "was", "were"];

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 1..tokens.len().saturating_sub(1) {
        let previous = tokens.get(index - 1).map(String::as_str).unwrap_or("");
        if tokens.get(index).is_none_or(|word| word != "aloud")
            || tokens.get(index + 1).is_none_or(|word| word != "to")
            || !BE_FORMS.contains(&previous)
            || !token_gap_is_whitespace(text, &spans, index - 1, index)
            || !token_gap_is_whitespace(text, &spans, index, index + 1)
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
            "allowed",
            "Use “allowed” when you mean permission; “aloud” means audibly.",
        ));
    }
    issues
}
