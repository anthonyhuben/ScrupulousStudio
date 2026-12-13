//! Adapted from Harper's `be_allowed` rule for the missing passive auxiliary.
use super::super::word_choice_support::{case_like, token_gap_is_whitespace, tokenize};
use crate::{Issue, IssueKind};

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 1..tokens.len() {
        if tokens.get(index).is_none_or(|word| word != "allowed")
            || tokens.get(index + 1).is_none_or(|word| word != "to")
            || !token_gap_is_whitespace(text, &spans, index, index + 1)
        {
            continue;
        }
        let previous = tokens.get(index - 1).map(String::as_str).unwrap_or("");
        let (missing_after_two_words, target_span) = if previous == "not" && index >= 2 {
            let helper = tokens.get(index - 2).map(String::as_str).unwrap_or("");
            (
                helper == "will"
                    && token_gap_is_whitespace(text, &spans, index - 2, index - 1)
                    && token_gap_is_whitespace(text, &spans, index - 1, index),
                index,
            )
        } else {
            (
                matches!(previous, "won't" | "won’t")
                    && token_gap_is_whitespace(text, &spans, index - 1, index),
                index,
            )
        };
        if !missing_after_two_words {
            continue;
        }
        let Some((start, end)) = spans.get(target_span).copied() else {
            continue;
        };
        let Some(sample) = text.get(start..end) else {
            continue;
        };
        issues.push(Issue {
            start,
            end,
            kind: IssueKind::Grammar,
            message: "Add “be” to complete the passive phrase “be allowed to.”".into(),
            suggestions: vec![case_like("be allowed", sample)],
        });
    }
    issues
}
