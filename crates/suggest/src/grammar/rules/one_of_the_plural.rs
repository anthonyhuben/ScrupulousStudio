//! Adapted from Harper harper-core/src/linting/one_of_the_singular.rs with a bounded screenplay noun lexicon.

use super::screenplay_nouns::*;
use super::word_choice_support::{token_gap_is_whitespace, word_choice_issue};
use crate::{Issue, words};

fn check_one_of_the_plural(text: &str, issues: &mut Vec<Issue>) {
    let spans = words(text);
    let tokens: Vec<String> = spans
        .iter()
        .filter_map(|(start, end)| text.get(*start..*end).map(str::to_lowercase))
        .collect();

    for index in 0..tokens.len().saturating_sub(3) {
        if tokens.get(index).map(String::as_str) != Some("one")
            || tokens.get(index + 1).map(String::as_str) != Some("of")
            || tokens.get(index + 2).map(String::as_str) != Some("the")
            || !token_gap_is_whitespace(text, &spans, index, index + 1)
            || !token_gap_is_whitespace(text, &spans, index + 1, index + 2)
            || !token_gap_is_whitespace(text, &spans, index + 2, index + 3)
        {
            continue;
        }

        let mut noun_index = None;
        let mut already_plural = false;
        let limit = (index + 9).min(tokens.len());
        for candidate in index + 3..limit {
            if candidate > index + 3
                && !token_gap_is_whitespace(text, &spans, candidate - 1, candidate)
            {
                break;
            }
            let word = tokens.get(candidate).map(String::as_str).unwrap_or("");
            if matches!(word, "and" | "or" | "but" | "who" | "which") {
                break;
            }
            if is_common_plural_noun(word) {
                already_plural = true;
                break;
            }
            if is_one_of_singular_noun(word) {
                noun_index = Some(candidate);
            }
        }
        if already_plural {
            continue;
        }
        let Some(noun_index) = noun_index else {
            continue;
        };
        let Some((start, end)) = spans.get(noun_index).copied() else {
            continue;
        };
        let Some(noun) = text.get(start..end) else {
            continue;
        };
        let Some(plural) = pluralize_screenplay_noun(&tokens[noun_index]) else {
            continue;
        };
        issues.push(word_choice_issue(
            start,
            end,
            noun,
            &plural,
            "Use a plural noun after \"one of the\"",
        ));
    }
}

pub fn check(text: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    check_one_of_the_plural(text, &mut issues);
    issues
}
