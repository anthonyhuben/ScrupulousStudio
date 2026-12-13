//! Corrects `deep seeded` in the fixed expression `deep-seated`.

use super::super::word_choice_support::{token_gap_is_whitespace, tokenize, word_choice_issue};
use crate::Issue;

const ABSTRACTS: &[&str] = &[
    "anger",
    "attitude",
    "belief",
    "conviction",
    "desire",
    "fear",
    "feeling",
    "hatred",
    "habit",
    "idea",
    "issue",
    "need",
    "problem",
    "resentment",
    "tradition",
    "trait",
];

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for (index, word) in tokens.iter().enumerate() {
        if word != "deep-seeded" {
            continue;
        }
        let next = tokens.get(index + 1).map(String::as_str).unwrap_or("");
        let Some((start, end)) = spans.get(index).copied() else {
            continue;
        };
        let abstract_noun =
            ABSTRACTS.contains(&next) && token_gap_is_whitespace(text, &spans, index, index + 1);
        let sentence_end = text.get(end..).is_some_and(|tail| {
            let tail = tail.trim_start();
            tail.is_empty()
                || tail
                    .chars()
                    .next()
                    .is_some_and(|character| matches!(character, '.' | ',' | '!' | '?' | ';' | ':'))
        });
        if !abstract_noun && !sentence_end {
            continue;
        }
        let Some(sample) = text.get(start..end) else {
            continue;
        };
        issues.push(word_choice_issue(
            start,
            end,
            sample,
            "deep-seated",
            "Use “deep-seated” to mean firmly established or ingrained.",
        ));
    }
    for index in 0..tokens.len().saturating_sub(1) {
        if tokens.get(index).map(String::as_str) != Some("deep")
            || tokens.get(index + 1).map(String::as_str) != Some("seeded")
            || !token_gap_is_whitespace(text, &spans, index, index + 1)
        {
            continue;
        }
        let Some((_, phrase_end)) = spans.get(index + 1).copied() else {
            continue;
        };
        let next = tokens.get(index + 2).map(String::as_str).unwrap_or("");
        let abstract_noun = ABSTRACTS.contains(&next)
            && token_gap_is_whitespace(text, &spans, index + 1, index + 2);
        let sentence_end = text.get(phrase_end..).is_some_and(|tail| {
            let tail = tail.trim_start();
            tail.is_empty()
                || tail
                    .chars()
                    .next()
                    .is_some_and(|character| matches!(character, '.' | ',' | '!' | '?' | ';' | ':'))
        });
        if !abstract_noun && !sentence_end {
            continue;
        }
        let Some((start, _)) = spans.get(index) else {
            continue;
        };
        let start = *start;
        let end = phrase_end;
        let Some(sample) = text.get(start..end) else {
            continue;
        };
        issues.push(word_choice_issue(
            start,
            end,
            sample,
            "deep-seated",
            "Use “deep-seated” to mean firmly established or ingrained.",
        ));
    }
    issues
}
