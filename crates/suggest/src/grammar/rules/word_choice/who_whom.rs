//! Corrects `whom` forms used as the subject of an immediately following verb.
//! Adapted from Harper's `whom_subject_of_verb` pattern, with inversion exceptions.

use super::super::action_subjects::{is_action_determiner, is_subject_word};
use super::super::action_verb_data::{ACTION_VERB_FORMS, IRREGULAR_ACTION_PAST};
use super::super::word_choice_support::{token_gap_is_whitespace, tokenize, word_choice_issue};
use crate::Issue;

const AUXILIARIES: &[&str] = &[
    "am", "are", "be", "been", "being", "can", "could", "did", "do", "does", "had", "has", "have",
    "is", "may", "might", "must", "shall", "should", "was", "were", "will", "would",
];
const CLAUSE_SUBJECTS: &[&str] = &[
    "anybody",
    "anyone",
    "everybody",
    "everyone",
    "he",
    "i",
    "it",
    "neither",
    "nobody",
    "noone",
    "people",
    "she",
    "somebody",
    "someone",
    "that",
    "they",
    "this",
    "we",
    "you",
];
const PARTITIVE_PREDECESSORS: &[&str] = &["any", "each", "many", "none", "one", "some"];

fn has_explicit_subject_after_auxiliary(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    auxiliary_index: usize,
) -> bool {
    let subject_index = auxiliary_index + 1;
    if !token_gap_is_whitespace(text, spans, auxiliary_index, subject_index) {
        return false;
    }
    let subject = tokens.get(subject_index).map(String::as_str).unwrap_or("");
    if CLAUSE_SUBJECTS.contains(&subject) || is_subject_word(text, spans, tokens, subject_index) {
        return true;
    }
    is_action_determiner(subject)
        && token_gap_is_whitespace(text, spans, subject_index, subject_index + 1)
        && is_subject_word(text, spans, tokens, subject_index + 1)
}

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 0..tokens.len().saturating_sub(1) {
        let word = tokens.get(index).map(String::as_str).unwrap_or("");
        let replacement = match word {
            "whom" => "who",
            "whomever" => "whoever",
            "whomsoever" => "whosoever",
            _ => continue,
        };
        let previous = index
            .checked_sub(1)
            .and_then(|previous| tokens.get(previous))
            .map(String::as_str)
            .unwrap_or("");
        let before_previous = index
            .checked_sub(2)
            .and_then(|previous| tokens.get(previous))
            .map(String::as_str)
            .unwrap_or("");
        if previous == "of" && PARTITIVE_PREDECESSORS.contains(&before_previous) {
            continue;
        }

        let mut verb_index = index + 1;
        if !token_gap_is_whitespace(text, &spans, index, verb_index) {
            continue;
        }
        while tokens
            .get(verb_index)
            .is_some_and(|token| matches!(token.as_str(), "always" | "often" | "really" | "still"))
            && token_gap_is_whitespace(text, &spans, verb_index, verb_index + 1)
        {
            verb_index += 1;
        }
        let verb = tokens.get(verb_index).map(String::as_str).unwrap_or("");
        let finite_verb = AUXILIARIES.contains(&verb)
            || ACTION_VERB_FORMS
                .iter()
                .any(|(base, third_person)| *base == verb || *third_person == verb)
            || IRREGULAR_ACTION_PAST.iter().any(|(past, _)| *past == verb)
            || verb.ends_with("ed");
        if !finite_verb {
            continue;
        }
        if AUXILIARIES.contains(&verb)
            && has_explicit_subject_after_auxiliary(text, &spans, &tokens, verb_index)
        {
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
            "Use “who” when the pronoun is the subject of a verb",
        ));
    }
    issues
}
