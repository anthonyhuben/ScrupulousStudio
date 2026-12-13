//! Adapted from Harper's pronoun–verb agreement behavior for screenplay action subjects.
use super::action_subjects::*;
use super::action_support::is_within_double_quotes;
use super::action_verb_data::ACTION_VERB_FORMS;
use super::word_choice_support::{token_gap_is_whitespace, word_choice_issue};
use crate::{Issue, words};

fn check_action_agreement(text: &str, issues: &mut Vec<Issue>) {
    let spans = words(text);
    let tokens: Vec<String> = spans
        .iter()
        .filter_map(|(start, end)| text.get(*start..*end).map(str::to_lowercase))
        .collect();
    for subject_index in 0..tokens.len().saturating_sub(1) {
        let Some((subject_start, subject_end)) = spans.get(subject_index).copied() else {
            continue;
        };
        let subject = tokens.get(subject_index).map(String::as_str).unwrap_or("");
        let subject_text = text.get(subject_start..subject_end).unwrap_or("");

        // Compound-subject agreement owns the final subject in constructions
        // such as “the actor and director run.”
        if is_coordinated_action_subject(text, &spans, &tokens, subject_index) {
            continue;
        }

        let mut verb_index = subject_index + 1;
        while verb_index + 1 < tokens.len()
            && tokens
                .get(verb_index)
                .is_some_and(|word| is_action_adverb(word))
            && token_gap_is_whitespace(text, &spans, verb_index, verb_index + 1)
        {
            verb_index += 1;
        }
        if !(subject_index..verb_index)
            .all(|left| token_gap_is_whitespace(text, &spans, left, left + 1))
        {
            continue;
        }
        let Some((verb_start, verb_end)) = spans.get(verb_index).copied() else {
            continue;
        };
        if is_within_double_quotes(text, verb_start) {
            continue;
        }
        let Some(verb) = text.get(verb_start..verb_end) else {
            continue;
        };
        let verb_lower = tokens.get(verb_index).map(String::as_str).unwrap_or("");
        let one_of_the_subject = is_one_of_the_plural_head(text, &spans, &tokens, subject_index);
        let singular_action_subject =
            is_action_singular_subject(subject, subject_text) || one_of_the_subject;
        let plural_action_subject = !one_of_the_subject
            && (is_plural_subject(subject) || is_plural_action_subject(subject));
        let auxiliary_fix = match (subject, verb_lower) {
            ("i", "is" | "are") => Some("am"),
            ("you", "is" | "am") => Some("are"),
            ("we" | "they" | "these" | "those", "is" | "am") => Some("are"),
            ("he" | "she" | "it" | "this" | "that", "are" | "am") => Some("is"),
            ("i" | "you" | "we" | "they" | "these" | "those", "has") => Some("have"),
            ("he" | "she" | "it" | "this" | "that", "do") => Some("does"),
            ("i" | "you" | "we" | "they" | "these" | "those", "does") => Some("do"),
            _ if singular_action_subject => match verb_lower {
                "am" | "are" => Some("is"),
                "have" => Some("has"),
                "do" => Some("does"),
                _ => None,
            },
            _ if plural_action_subject => match verb_lower {
                "am" | "is" => Some("are"),
                "has" => Some("have"),
                "does" => Some("do"),
                _ => None,
            },
            _ => None,
        };
        if let Some(replacement) = auxiliary_fix {
            issues.push(word_choice_issue(
                verb_start,
                verb_end,
                verb,
                replacement,
                "Check subject–verb agreement",
            ));
            continue;
        }

        for (base, third_person) in ACTION_VERB_FORMS {
            let replacement = if singular_action_subject && verb_lower == *base {
                Some(*third_person)
            } else if plural_action_subject && verb_lower == *third_person {
                Some(*base)
            } else {
                None
            };
            if let Some(replacement) = replacement {
                issues.push(word_choice_issue(
                    verb_start,
                    verb_end,
                    verb,
                    replacement,
                    "Check subject–verb agreement",
                ));
                break;
            }
        }
    }
}

pub fn check(text: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    check_action_agreement(text, &mut issues);
    issues
}
