//! Adapted from Harper's `ever_every` typo rule.
use super::super::word_choice_support::{token_gap_is_whitespace, tokenize, word_choice_issue};
use crate::Issue;

const HELPERS: &[&str] = &[
    "are",
    "aren't",
    "aren’t",
    "arent",
    "can",
    "can't",
    "can’t",
    "could",
    "couldn't",
    "couldn’t",
    "did",
    "didn't",
    "didn’t",
    "didnt",
    "do",
    "does",
    "doesn't",
    "doesn’t",
    "doesnt",
    "don't",
    "don’t",
    "dont",
    "had",
    "hadn't",
    "hadn’t",
    "hadnt",
    "has",
    "hasn't",
    "hasn’t",
    "hasnt",
    "have",
    "haven't",
    "haven’t",
    "havent",
    "is",
    "isn't",
    "isn’t",
    "isnt",
    "may",
    "might",
    "must",
    "shall",
    "should",
    "shouldn't",
    "shouldn’t",
    "was",
    "wasn't",
    "wasn’t",
    "wasnt",
    "were",
    "weren't",
    "weren’t",
    "werent",
    "will",
    "won't",
    "won’t",
    "would",
    "wouldn't",
    "wouldn’t",
];

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 2..tokens.len() {
        let helper = tokens.get(index - 2).map(String::as_str).unwrap_or("");
        let subject = tokens.get(index - 1).map(String::as_str).unwrap_or("");
        let word = tokens.get(index).map(String::as_str).unwrap_or("");
        let follows_with_space = token_gap_is_whitespace(text, &spans, index - 2, index - 1)
            && token_gap_is_whitespace(text, &spans, index - 1, index);
        let is_subject_pronoun =
            matches!(subject, "i" | "you" | "he" | "she" | "it" | "we" | "they");
        let followed_by_it = tokens.get(index + 1).is_some_and(|next| next == "it");

        if word == "every"
            && HELPERS.contains(&helper)
            && is_subject_pronoun
            && follows_with_space
            && !followed_by_it
            && let Some((start, end)) = spans.get(index).copied()
            && let Some(sample) = text.get(start..end)
        {
            issues.push(word_choice_issue(
                start,
                end,
                sample,
                "ever",
                "Check whether “every” should be “ever” here",
            ));
        }
    }
    issues
}
