//! Flags comma splices when both sides look like complete clauses.
//!
//! This intentionally uses a conservative, local pattern instead of trying to
//! parse every comma. Scrupulous has no POS tagger, so conjunctions and
//! list-like constructions are left alone.

use super::action_subjects::{is_action_determiner, is_subject_word};
use super::action_verb_data::{ACTION_VERB_FORMS, IRREGULAR_ACTION_PAST};
use super::word_choice_support::{token_gap_is_whitespace, tokenize};
use crate::{Issue, IssueKind};

const SUBJECTS: &[&str] = &[
    "i", "you", "he", "she", "it", "we", "they", "this", "that", "there",
];
const COORDINATORS: &[&str] = &["and", "but", "or", "nor", "for", "so", "yet"];
const AUXILIARIES: &[&str] = &[
    "am", "is", "are", "was", "were", "be", "been", "being", "has", "have", "had", "do", "does",
    "did", "can", "could", "may", "might", "must", "shall", "should", "will", "would",
];
const ADVERBS: &[&str] = &[
    "almost", "already", "always", "finally", "just", "never", "now", "often", "quickly", "really",
    "simply", "still", "then", "usually",
];

fn likely_finite_verb(word: &str) -> bool {
    AUXILIARIES.contains(&word)
        || ACTION_VERB_FORMS
            .iter()
            .any(|(base, third_person)| *base == word || *third_person == word)
        || IRREGULAR_ACTION_PAST.iter().any(|(past, _)| *past == word)
        || word.ends_with("ed")
}

fn has_subject_and_verb_before(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    end: usize,
) -> bool {
    let start = end.saturating_sub(6);
    (start..end).any(|subject_index| {
        let subject = tokens.get(subject_index).map(String::as_str).unwrap_or("");
        let proper_name = spans
            .get(subject_index)
            .and_then(|(start, end)| text.get(*start..*end))
            .is_some_and(|sample| sample.chars().next().is_some_and(char::is_uppercase));
        if !SUBJECTS.contains(&subject)
            && !proper_name
            && !is_subject_word(text, spans, tokens, subject_index)
        {
            return false;
        }
        let verb_start = subject_index + 1;
        (verb_start..end).any(|verb_index| {
            let word = tokens.get(verb_index).map(String::as_str).unwrap_or("");
            likely_finite_verb(word)
                && (subject_index + 1..=verb_index).all(|index| {
                    tokens
                        .get(index)
                        .is_some_and(|token| ADVERBS.contains(&token.as_str()))
                        || index == verb_index
                })
        })
    })
}

fn right_clause_verb(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    subject_index: usize,
) -> Option<usize> {
    let subject = tokens.get(subject_index).map(String::as_str).unwrap_or("");
    let subject_end = if is_action_determiner(subject)
        && is_subject_word(text, spans, tokens, subject_index + 1)
        && token_gap_is_whitespace(text, spans, subject_index, subject_index + 1)
    {
        subject_index + 1
    } else {
        subject_index
    };
    let mut index = subject_end + 1;
    while tokens
        .get(index)
        .is_some_and(|word| ADVERBS.contains(&word.as_str()))
    {
        index += 1;
    }
    tokens
        .get(index)
        .is_some_and(|word| likely_finite_verb(word))
        .then_some(index)
}

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();

    for left_index in 0..tokens.len().saturating_sub(1) {
        let right_index = left_index + 1;
        let (Some((_, left_end)), Some((right_start, _))) =
            (spans.get(left_index), spans.get(right_index))
        else {
            continue;
        };
        let Some(gap) = text.get(*left_end..*right_start) else {
            continue;
        };
        let Some(after_comma) = gap.strip_prefix(',') else {
            continue;
        };
        if after_comma.is_empty()
            || !after_comma.chars().all(char::is_whitespace)
            || !has_subject_and_verb_before(text, &spans, &tokens, left_index + 1)
        {
            continue;
        }

        let right_subject = tokens.get(right_index).map(String::as_str).unwrap_or("");
        let proper_name = spans
            .get(right_index)
            .and_then(|(start, end)| text.get(*start..*end))
            .is_some_and(|sample| sample.chars().next().is_some_and(char::is_uppercase));
        if COORDINATORS.contains(&right_subject)
            || (!SUBJECTS.contains(&right_subject)
                && !proper_name
                && !is_subject_word(text, &spans, &tokens, right_index)
                && !(is_action_determiner(right_subject)
                    && is_subject_word(text, &spans, &tokens, right_index + 1)))
        {
            continue;
        }
        let clause_subject_index = if is_action_determiner(right_subject)
            && is_subject_word(text, &spans, &tokens, right_index + 1)
        {
            right_index + 1
        } else {
            right_index
        };
        let Some(verb_index) = right_clause_verb(text, &spans, &tokens, clause_subject_index)
        else {
            continue;
        };
        if !(right_index..verb_index)
            .all(|left| token_gap_is_whitespace(text, &spans, left, left + 1))
        {
            continue;
        }

        let comma_start = *left_end;
        let comma_end = comma_start + 1;
        issues.push(Issue {
            start: comma_start,
            end: comma_end,
            kind: IssueKind::Grammar,
            message: "These clauses need stronger punctuation or a conjunction".into(),
            suggestions: vec![";".into()],
        });
    }
    issues
}
