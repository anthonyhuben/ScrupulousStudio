//! Uses object-case pronouns after clear prepositional phrases.
//! Informed by Harper's subject-pronoun checks; dialogue remains voice-sensitive.

use super::action_verb_data::{ACTION_VERB_FORMS, IRREGULAR_ACTION_PAST};
use super::word_choice_support::{
    is_likely_verb, token_gap_is_whitespace, tokenize, word_choice_issue,
};
use crate::Issue;

const PREPOSITIONS: &[&str] = &[
    "about", "above", "against", "among", "around", "at", "before", "behind", "below", "beside",
    "between", "beyond", "by", "despite", "for", "from", "in", "inside", "into", "near", "of",
    "on", "outside", "over", "through", "to", "toward", "under", "unto", "upon", "with", "within",
    "without",
];
const CLAUSE_INTRODUCERS: &[&str] = &[
    "after", "although", "as", "because", "before", "for", "if", "since", "though", "unless",
    "until", "when", "while", "and", "but", "or", "so", "yet", "that", "what", "where", "which",
    "who", "whom",
];
const SUBORDINATE_CLAUSE_WORDS: &[&str] = &[
    "although", "as", "because", "if", "since", "that", "though", "unless", "until", "when",
    "where", "which", "who", "whom", "what", "while",
];

fn has_preposition_before(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    index: usize,
) -> bool {
    let start = index.saturating_sub(5);
    (start..index).any(|candidate| {
        PREPOSITIONS.contains(&tokens.get(candidate).map(String::as_str).unwrap_or(""))
            && (candidate..index).all(|left| token_gap_is_whitespace(text, spans, left, left + 1))
            && (candidate + 1..index).all(|between| {
                !SUBORDINATE_CLAUSE_WORDS
                    .contains(&tokens.get(between).map(String::as_str).unwrap_or(""))
            })
    })
}

fn likely_verb(word: &str) -> bool {
    is_likely_verb(word)
        || ACTION_VERB_FORMS
            .iter()
            .any(|(base, third_person)| *base == word || *third_person == word)
        || IRREGULAR_ACTION_PAST.iter().any(|(past, _)| *past == word)
}

fn begins_clause(text: &str, spans: &[(usize, usize)], tokens: &[String], index: usize) -> bool {
    let previous = index
        .checked_sub(1)
        .and_then(|previous| tokens.get(previous))
        .map(String::as_str)
        .unwrap_or("");
    CLAUSE_INTRODUCERS.contains(&previous)
        && index > 0
        && token_gap_is_whitespace(text, spans, index - 1, index)
}

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 0..tokens.len() {
        let word = tokens.get(index).map(String::as_str).unwrap_or("");
        let replacement = match word {
            "i" => "me",
            "he" => "him",
            "she" => "her",
            "we" => "us",
            "they" => "them",
            _ => continue,
        };
        if !has_preposition_before(text, &spans, &tokens, index) {
            continue;
        }
        let next = tokens.get(index + 1).map(String::as_str).unwrap_or("");
        // A subject pronoun after a clause introducer starts a clause:
        // “before I leave,” “because she asked,” and “and he agreed.”
        if likely_verb(next) && begins_clause(text, &spans, &tokens, index) {
            continue;
        }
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
            "Use an object pronoun after a preposition",
        ));
    }
    issues
}
