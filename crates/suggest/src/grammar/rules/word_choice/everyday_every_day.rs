//! Distinguishes the adjective `everyday` from the frequency phrase `every day`.
//! Pattern inspired by Harper's `harper-core/src/linting/everyday.rs`.

use super::super::action_verb_data::{ACTION_VERB_FORMS, IRREGULAR_ACTION_PAST};
use super::super::word_choice_support::{case_like, token_gap_is_whitespace, tokenize};
use crate::{Issue, IssueKind};

const ADJECTIVE_NOUNS: &[&str] = &[
    "activities",
    "clothes",
    "experience",
    "experiences",
    "life",
    "object",
    "objects",
    "occurrence",
    "occurrences",
    "routine",
    "routines",
    "task",
    "tasks",
    "use",
    "wear",
];

fn likely_verb(word: &str) -> bool {
    COMMON_VERBS.contains(&word)
        || ACTION_VERB_FORMS
            .iter()
            .any(|(base, third_person)| *base == word || *third_person == word)
        || IRREGULAR_ACTION_PAST.iter().any(|(past, _)| *past == word)
}

fn followed_by_terminal_punctuation(text: &str, end: usize) -> bool {
    text.get(end..)
        .and_then(|tail| tail.trim_start().chars().next())
        .is_some_and(|character| matches!(character, '.' | ',' | '!' | '?' | ';' | ':'))
}
const COMMON_VERBS: &[&str] = &[
    "appear", "arrive", "begin", "change", "come", "continue", "do", "drive", "eat", "feel", "get",
    "go", "happen", "hear", "help", "leave", "live", "look", "meet", "move", "need", "occur",
    "play", "read", "run", "see", "sleep", "speak", "start", "stay", "take", "talk", "use",
    "visit", "walk", "watch", "work", "write",
];
const HELPERS: &[&str] = &[
    "am", "are", "can", "could", "did", "do", "does", "had", "has", "have", "is", "may", "might",
    "must", "should", "was", "were", "will", "would",
];

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 0..tokens.len() {
        let current = tokens.get(index).map(String::as_str).unwrap_or("");
        if current == "everyday" {
            let next = tokens.get(index + 1).map(String::as_str).unwrap_or("");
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
            let likely_adverb = likely_verb(previous)
                || previous.ends_with("ed")
                || likely_verb(before_previous)
                || index >= 3 && tokens.get(index - 3).is_some_and(|word| likely_verb(word))
                || likely_verb(next)
                    && (index == 0
                        || HELPERS.contains(&previous)
                        || matches!(previous, "i" | "you" | "he" | "she" | "it" | "we" | "they"));
            if !ADJECTIVE_NOUNS.contains(&next)
                && likely_adverb
                && spans.get(index).is_some_and(|(_, end)| {
                    likely_verb(next)
                        || followed_by_terminal_punctuation(text, *end)
                        || index + 1 == tokens.len()
                })
            {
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
                    message: "Use “every day” as a two-word adverbial phrase".into(),
                    suggestions: vec![case_like("every day", sample)],
                });
            }
        } else if current == "every"
            && tokens.get(index + 1).is_some_and(|word| word == "day")
            && ADJECTIVE_NOUNS.contains(&tokens.get(index + 2).map(String::as_str).unwrap_or(""))
            && token_gap_is_whitespace(text, &spans, index, index + 1)
            && token_gap_is_whitespace(text, &spans, index + 1, index + 2)
        {
            let (Some((start, _)), Some((_, end))) = (spans.get(index), spans.get(index + 1))
            else {
                continue;
            };
            let Some(sample) = text.get(*start..*end) else {
                continue;
            };
            issues.push(Issue {
                start: *start,
                end: *end,
                kind: IssueKind::Grammar,
                message: "Use “everyday” as one word when it means ordinary or routine".into(),
                suggestions: vec![case_like("everyday", sample)],
            });
        }
    }
    issues
}
