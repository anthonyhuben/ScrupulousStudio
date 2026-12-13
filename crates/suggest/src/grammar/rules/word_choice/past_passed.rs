//! Adapted from Harper's `PassedPast` rule for movement and time expressions.
use super::super::word_choice_support::{
    is_subject_pronoun, token_gap_is_whitespace, tokenize, word_choice_issue,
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
        let before_previous = index
            .checked_sub(2)
            .and_then(|i| tokens.get(i))
            .map(String::as_str)
            .unwrap_or("");
        let next = tokens.get(index + 1).map(String::as_str).unwrap_or("");
        let separated = token_gap_is_whitespace(text, &spans, index, index + 1);
        if lower == "past"
            && separated
            && (matches!(previous, "have" | "has" | "had")
                || (is_subject_pronoun(previous)
                    && matches!(
                        next,
                        "a" | "an" | "away" | "him" | "her" | "it" | "out" | "the" | "them"
                    )))
        {
            issues.push(word_choice_issue(
                start,
                end,
                word,
                "passed",
                "Use \"passed\" as the past-tense form of \"pass\"",
            ));
            continue;
        }
        if lower == "passed"
            && separated
            && (matches!(
                previous,
                "advance"
                    | "advanced"
                    | "continue"
                    | "continued"
                    | "fly"
                    | "flew"
                    | "go"
                    | "goes"
                    | "going"
                    | "gone"
                    | "look"
                    | "looked"
                    | "move"
                    | "moved"
                    | "proceed"
                    | "proceeded"
                    | "progress"
                    | "progressed"
                    | "walk"
                    | "walked"
                    | "walking"
                    | "went"
            ) || (matches!(previous, "right" | "straight")
                && matches!(
                    before_previous,
                    "go" | "goes"
                        | "going"
                        | "look"
                        | "looked"
                        | "move"
                        | "moved"
                        | "walk"
                        | "walked"
                        | "went"
                ))
                || (matches!(previous, "quarter" | "half")
                    && matches!(next, "one" | "two" | "three" | "four" | "five" | "ten")))
        {
            issues.push(word_choice_issue(
                start,
                end,
                word,
                "past",
                "Use \"past\" for movement beyond a point or a time reference",
            ));
        }
    }
    issues
}
