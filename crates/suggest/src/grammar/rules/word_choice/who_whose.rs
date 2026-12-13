//! Adapted from Harper's `who's`/`whose` confusion rule.
use super::super::screenplay_nouns::is_common_possessive_noun;
use super::super::word_choice_support::{token_gap_is_whitespace, tokenize, word_choice_issue};
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for (index, (start, end)) in spans.iter().copied().enumerate() {
        let Some(word) = text.get(start..end) else {
            continue;
        };
        let lower = tokens.get(index).map(String::as_str).unwrap_or("");
        let next = tokens.get(index + 1).map(String::as_str).unwrap_or("");
        if matches!(lower, "who's" | "who’s")
            && token_gap_is_whitespace(text, &spans, index, index + 1)
            && is_common_possessive_noun(next)
        {
            issues.push(word_choice_issue(
                start,
                end,
                word,
                "whose",
                "Use the possessive determiner \"whose\" before a noun",
            ));
        } else if lower == "whose"
            && token_gap_is_whitespace(text, &spans, index, index + 1)
            && matches!(next, "coming" | "going" | "here" | "there" | "ready")
        {
            issues.push(word_choice_issue(
                start,
                end,
                word,
                "who's",
                "Use \"who's\" to mean \"who is\"",
            ));
        }
    }
    issues
}
