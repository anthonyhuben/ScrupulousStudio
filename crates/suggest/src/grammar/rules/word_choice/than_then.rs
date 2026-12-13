//! Adapted from Harper's comparative `then`/`than` usage patterns.
use super::super::word_choice_support::{token_gap_is_whitespace, tokenize, word_choice_issue};
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for (index, (start, end)) in spans.iter().copied().enumerate() {
        let Some(word) = text.get(start..end) else {
            continue;
        };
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
        let after_next = tokens.get(index + 2).map(String::as_str).unwrap_or("");
        let separated = token_gap_is_whitespace(text, &spans, index, index + 1);

        if tokens.get(index).map(String::as_str) == Some("then")
            && separated
            && index > 0
            && token_gap_is_whitespace(text, &spans, index - 1, index)
            && should_be_than(previous, before_previous, next, after_next)
        {
            issues.push(word_choice_issue(
                start,
                end,
                word,
                "than",
                "Use \"than\" to make a comparison",
            ));
        } else if tokens.get(index).map(String::as_str) == Some("than")
            && previous == "and"
            && before_previous == "now"
            && index >= 2
            && token_gap_is_whitespace(text, &spans, index - 2, index - 1)
            && token_gap_is_whitespace(text, &spans, index - 1, index)
        {
            issues.push(word_choice_issue(
                start,
                end,
                word,
                "then",
                "Use \"then\" in the phrase \"now and then\"",
            ));
        }
    }
    issues
}

fn should_be_than(previous: &str, before_previous: &str, next: &str, after_next: &str) -> bool {
    if matches!(previous, "rather" | "other") || (before_previous == "easier" && previous == "said")
    {
        return true;
    }
    let comparative = matches!(
        previous,
        "better" | "worse" | "more" | "less" | "greater" | "fewer" | "farther" | "further"
    ) || (previous.ends_with("er")
        && !matches!(previous, "never" | "ever" | "after" | "under" | "over"));
    comparative
        && (matches!(
            next,
            "the"
                | "a"
                | "an"
                | "one"
                | "another"
                | "this"
                | "that"
                | "you"
                | "i"
                | "he"
                | "she"
                | "it"
                | "we"
                | "they"
                | "him"
                | "her"
                | "us"
                | "them"
        ) || (next == "once" && after_next.is_empty()))
}
