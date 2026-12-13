//! Adapted from Harper's `were_where` rule, with contexts useful in screenplay prose.
use super::super::word_choice_support::{
    is_likely_verb, token_gap_is_whitespace, tokenize, word_choice_issue,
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
        let separated = token_gap_is_whitespace(text, &spans, index, index + 1);
        if lower == "where"
            && matches!(previous, "we" | "they" | "you")
            && index > 0
            && token_gap_is_whitespace(text, &spans, index - 1, index)
            && separated
            && (is_likely_verb(next)
                || next.ends_with("ing")
                || matches!(
                    next,
                    "able" | "happy" | "ready" | "right" | "sure" | "wrong"
                ))
        {
            issues.push(word_choice_issue(
                start,
                end,
                word,
                "were",
                "Use the past-tense verb \"were\" here",
            ));
            continue;
        }
        if lower == "were"
            && matches!(
                previous,
                "ask"
                    | "asked"
                    | "discover"
                    | "discovered"
                    | "find"
                    | "found"
                    | "know"
                    | "knew"
                    | "remember"
                    | "remembered"
                    | "see"
                    | "saw"
                    | "tell"
                    | "told"
                    | "wonder"
                    | "wondered"
            )
            && separated
            && matches!(
                next,
                "he" | "she" | "they" | "we" | "you" | "it" | "the" | "a"
            )
            && token_gap_is_whitespace(text, &spans, index + 1, index + 2)
        {
            issues.push(word_choice_issue(
                start,
                end,
                word,
                "where",
                "Use \"where\" to introduce an indirect question or clause",
            ));
        }
    }
    issues
}
