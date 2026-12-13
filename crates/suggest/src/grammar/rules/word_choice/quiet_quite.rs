//! Adapted from Harper's `quite_quiet` rule for common screenplay prose contexts.
use super::super::word_choice_support::{
    is_base_verb, token_gap_is_whitespace, tokenize, word_choice_issue,
};
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for (index, (start, end)) in spans.iter().copied().enumerate() {
        let Some(word) = text.get(start..end) else {
            continue;
        };
        let lower = tokens.get(index).map(String::as_str).unwrap_or("");
        let previous = index
            .checked_sub(1)
            .and_then(|i| tokens.get(i))
            .map(String::as_str)
            .unwrap_or("");
        let next = tokens.get(index + 1).map(String::as_str).unwrap_or("");
        let after_next = tokens.get(index + 2).map(String::as_str).unwrap_or("");
        let separated = token_gap_is_whitespace(text, &spans, index, index + 1);
        if lower == "quiet"
            && separated
            && (matches!(
                next,
                "often"
                    | "frequently"
                    | "sure"
                    | "certain"
                    | "likely"
                    | "possibly"
                    | "really"
                    | "amazing"
                    | "good"
                    | "bad"
            ) || (next == "a" && after_next == "lot")
                || (matches!(
                    previous,
                    "doesn't" | "don't" | "didn't" | "isn't" | "wasn't"
                ) && is_base_verb(next)))
        {
            issues.push(word_choice_issue(
                start,
                end,
                word,
                "quite",
                "Use \"quite\" to mean \"rather\" or \"very\"",
            ));
        } else if lower == "quite"
            && previous == "very"
            && index > 0
            && token_gap_is_whitespace(text, &spans, index - 1, index)
        {
            issues.push(word_choice_issue(
                start,
                end,
                word,
                "quiet",
                "Use \"quiet\" to mean \"not noisy\"",
            ));
        }
    }
    issues
}
