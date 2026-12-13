//! Distinguishes the noun `breath` from the verb `breathe` in clear contexts.

use super::super::word_choice_support::{case_like, token_gap_is_whitespace, tokenize};
use crate::{Issue, IssueKind};

const BREATH_MODIFIERS: &[&str] = &["deep", "last", "long", "short", "slow", "steady"];
const SUBJECTS: &[&str] = &["i", "you", "he", "she", "it", "we", "they"];

fn followed_by_terminal_punctuation(text: &str, end: usize) -> bool {
    text.get(end..)
        .and_then(|tail| tail.trim_start().chars().next())
        .is_some_and(|character| matches!(character, '.' | ',' | '!' | '?' | ';' | ':'))
}

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 0..tokens.len() {
        let word = tokens.get(index).map(String::as_str).unwrap_or("");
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
        let (replacement, message) = if word == "breathe"
            && (matches!(previous, "a" | "an" | "the" | "one")
                || BREATH_MODIFIERS.contains(&previous)
                    && matches!(before_previous, "a" | "an" | "the" | "one"))
        {
            (Some("breath"), "Use the noun “breath” for an inhalation")
        } else if word == "breath"
            && SUBJECTS.contains(&previous)
            && token_gap_is_whitespace(text, &spans, index - 1, index)
            && (next.is_empty()
                || matches!(next, "deeply" | "freely" | "hard" | "in" | "out" | "slowly")
                || spans
                    .get(index)
                    .is_some_and(|(_, end)| followed_by_terminal_punctuation(text, *end)))
        {
            (
                Some("breathe"),
                "Use the verb “breathe” for the act of taking a breath",
            )
        } else {
            (None, "")
        };
        let Some(replacement) = replacement else {
            continue;
        };
        let Some((start, end)) = spans.get(index).copied() else {
            continue;
        };
        let Some(sample) = text.get(start..end) else {
            continue;
        };
        issues.push(Issue {
            start,
            end,
            kind: IssueKind::Grammar,
            message: message.into(),
            suggestions: vec![case_like(replacement, sample)],
        });
    }
    issues
}
