//! Distinguishes `fewer` with count nouns from `less` with mass nouns.

use super::screenplay_nouns::is_common_plural_noun;
use super::word_choice_support::{token_gap_is_whitespace, tokenize, word_choice_issue};
use crate::Issue;

const MASS_NOUNS: &[&str] = &[
    "air",
    "advice",
    "energy",
    "equipment",
    "food",
    "fun",
    "heat",
    "homework",
    "information",
    "money",
    "noise",
    "pain",
    "space",
    "time",
    "traffic",
    "water",
    "work",
];
const MEASUREMENTS: &[&str] = &[
    "days", "decades", "dollars", "feet", "hours", "inches", "months", "miles", "minutes",
    "pounds", "seconds", "weeks", "years",
];

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 0..tokens.len() {
        let current = tokens.get(index).map(String::as_str).unwrap_or("");
        if !matches!(current, "less" | "fewer") {
            continue;
        }
        let mut noun_index = index + 1;
        if tokens.get(noun_index).is_some_and(|word| word == "than") {
            if tokens
                .get(noun_index + 1)
                .is_some_and(|word| word.chars().all(char::is_numeric))
            {
                noun_index += 2;
            } else {
                continue;
            }
        }
        if noun_index >= tokens.len()
            || !token_gap_is_whitespace(text, &spans, noun_index - 1, noun_index)
        {
            continue;
        }
        let noun = tokens.get(noun_index).map(String::as_str).unwrap_or("");
        let count_noun = is_common_plural_noun(noun) && !MEASUREMENTS.contains(&noun);
        let mass_noun = MASS_NOUNS.contains(&noun);
        let replacement = if current == "less" && count_noun {
            Some("fewer")
        } else if current == "fewer" && mass_noun {
            Some("less")
        } else {
            None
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
        issues.push(word_choice_issue(
            start,
            end,
            sample,
            replacement,
            "Use “fewer” with countable items and “less” with amounts",
        ));
    }
    issues
}
