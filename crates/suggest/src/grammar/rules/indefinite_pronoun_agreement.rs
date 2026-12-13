//! Singular agreement for `each`, `either`, and `neither` with partitive phrases.
//! Extends Harper's pronoun–verb agreement patterns to Scrupulous's token spans.

use super::action_subjects::is_action_adverb;
use super::action_verb_data::ACTION_VERB_FORMS;
use super::screenplay_nouns::is_common_plural_noun;
use super::word_choice_support::{case_like, token_gap_is_whitespace, tokenize};
use crate::{Issue, IssueKind};

const SINGULAR_PARTITIVES: &[&str] = &["each", "either", "neither", "one"];
const OBJECT_PRONOUNS: &[&str] = &["them", "us", "you"];
const DETERMINERS: &[&str] = &[
    "a", "an", "few", "his", "her", "many", "my", "our", "several", "some", "the", "their",
    "these", "those", "your",
];

fn singular_verb(verb: &str) -> Option<String> {
    let auxiliary = match verb {
        "are" => Some("is"),
        "were" => Some("was"),
        "have" => Some("has"),
        "do" => Some("does"),
        _ => None,
    };
    auxiliary.map(str::to_owned).or_else(|| {
        ACTION_VERB_FORMS
            .iter()
            .find(|(base, _)| *base == verb)
            .map(|(_, third_person)| (*third_person).to_owned())
    })
}

fn phrase_verb_index(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    of_index: usize,
) -> Option<usize> {
    let first = of_index + 1;
    let word = tokens.get(first).map(String::as_str).unwrap_or("");
    let subject_index = if DETERMINERS.contains(&word) {
        (first + 1..(first + 6).min(tokens.len())).find(|index| {
            is_common_plural_noun(tokens.get(*index).map(String::as_str).unwrap_or(""))
                && (first..=*index).all(|left| token_gap_is_whitespace(text, spans, left, left + 1))
        })?
    } else if OBJECT_PRONOUNS.contains(&word) {
        first
    } else {
        return None;
    };

    let mut verb_index = subject_index + 1;
    while tokens
        .get(verb_index)
        .is_some_and(|word| is_action_adverb(word))
        && token_gap_is_whitespace(text, spans, verb_index, verb_index + 1)
    {
        verb_index += 1;
    }
    Some(verb_index)
}

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 0..tokens.len().saturating_sub(1) {
        if !SINGULAR_PARTITIVES.contains(&tokens.get(index).map(String::as_str).unwrap_or(""))
            || tokens.get(index + 1).map(String::as_str) != Some("of")
            || !token_gap_is_whitespace(text, &spans, index, index + 1)
        {
            continue;
        }
        let Some(verb_index) = phrase_verb_index(text, &spans, &tokens, index + 1) else {
            continue;
        };
        // The existing one-of-the rule already checks this exact construction.
        if tokens.get(index).is_some_and(|word| word == "one")
            && tokens.get(index + 2).is_some_and(|word| word == "the")
        {
            continue;
        }
        if !(index + 1..verb_index)
            .all(|left| token_gap_is_whitespace(text, &spans, left, left + 1))
        {
            continue;
        }
        let verb = tokens.get(verb_index).map(String::as_str).unwrap_or("");
        let Some(replacement) = singular_verb(verb) else {
            continue;
        };
        let Some((start, end)) = spans.get(verb_index).copied() else {
            continue;
        };
        let Some(sample) = text.get(start..end) else {
            continue;
        };
        issues.push(Issue {
            start,
            end,
            kind: IssueKind::Grammar,
            message: "Use singular agreement with “each,” “either,” or “neither”".into(),
            suggestions: vec![case_like(&replacement, sample)],
        });
    }
    issues
}
