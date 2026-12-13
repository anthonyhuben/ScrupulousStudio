use super::action_subjects::is_subject_word;
use super::action_support::is_within_double_quotes;
use super::action_verb_data::ACTION_VERB_FORMS;
use super::word_choice_support::{token_gap_is_whitespace, word_choice_issue};
use crate::{Issue, words};

fn check_compound_subject_agreement(text: &str, issues: &mut Vec<Issue>) {
    let spans = words(text);
    let tokens: Vec<String> = spans
        .iter()
        .filter_map(|(start, end)| text.get(*start..*end).map(str::to_lowercase))
        .collect();

    for and_index in 1..tokens.len().saturating_sub(2) {
        if tokens.get(and_index).map(String::as_str) != Some("and") {
            continue;
        }
        let left_index = and_index - 1;
        let mut right_index = and_index + 1;
        if tokens
            .get(right_index)
            .is_some_and(|word| matches!(word.as_str(), "a" | "an" | "the" | "this" | "that"))
        {
            right_index += 1;
        }
        let verb_index = right_index + 1;
        if !token_gap_is_whitespace(text, &spans, left_index, and_index)
            || !token_gap_is_whitespace(text, &spans, and_index, and_index + 1)
            || right_index != and_index + 1
                && !token_gap_is_whitespace(text, &spans, and_index + 1, right_index)
            || !token_gap_is_whitespace(text, &spans, right_index, verb_index)
            || !is_subject_word(text, &spans, &tokens, left_index)
            || !is_subject_word(text, &spans, &tokens, right_index)
        {
            continue;
        }

        let Some((verb_start, verb_end)) = spans.get(verb_index).copied() else {
            continue;
        };
        let Some(verb) = text.get(verb_start..verb_end) else {
            continue;
        };
        if is_within_double_quotes(text, verb_start) {
            continue;
        }
        let verb_lower = tokens.get(verb_index).map(String::as_str).unwrap_or("");
        let replacement = match verb_lower {
            "am" | "is" => Some("are"),
            "has" => Some("have"),
            "does" => Some("do"),
            _ => ACTION_VERB_FORMS
                .iter()
                .find(|(_, third_person)| *third_person == verb_lower)
                .map(|(base, _)| *base),
        };
        if let Some(replacement) = replacement {
            issues.push(word_choice_issue(
                verb_start,
                verb_end,
                verb,
                replacement,
                "A compound subject joined by \"and\" takes a plural verb",
            ));
        }
    }
}

pub fn check(text: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    check_compound_subject_agreement(text, &mut issues);
    issues
}
