//! Corrects `take for granite` in the fixed expression `take for granted`.

use super::super::word_choice_support::{token_gap_is_whitespace, tokenize, word_choice_issue};
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 0..tokens.len() {
        if !matches!(
            tokens.get(index).map(String::as_str),
            Some("take" | "takes" | "taking" | "took" | "taken")
        ) {
            continue;
        }
        let last_candidate = (index + 4).min(tokens.len().saturating_sub(2));
        let granite_index = (index + 1..=last_candidate).find_map(|candidate| {
            if tokens.get(candidate).map(String::as_str) != Some("for")
                || tokens.get(candidate + 1).map(String::as_str) != Some("granite")
                || !(index..candidate)
                    .all(|left| token_gap_is_whitespace(text, &spans, left, left + 1))
                || !token_gap_is_whitespace(text, &spans, candidate, candidate + 1)
            {
                return None;
            }
            Some(candidate + 1)
        });
        let Some(granite_index) = granite_index else {
            continue;
        };
        let Some((start, end)) = spans.get(granite_index).copied() else {
            continue;
        };
        let Some(sample) = text.get(start..end) else {
            continue;
        };
        issues.push(word_choice_issue(
            start,
            end,
            sample,
            "granted",
            "The phrase meaning “assume as given” is “take for granted.”",
        ));
    }
    issues
}
