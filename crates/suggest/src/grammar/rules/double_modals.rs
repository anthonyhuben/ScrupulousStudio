//! Adapted from Harper harper-core/src/linting/double_modal.rs for action narration.

use super::word_choice_support::case_like;
use crate::{Issue, IssueKind, words};

fn check_double_modals(text: &str, issues: &mut Vec<Issue>) {
    const MODALS: &[&str] = &[
        "can", "could", "may", "might", "must", "shall", "should", "will", "would", "ought",
    ];
    let spans = words(text);
    for pair in spans.windows(2) {
        let [(first_start, first_end), (second_start, second_end)] = pair else {
            continue;
        };
        let (Some(first), Some(second), Some(gap)) = (
            text.get(*first_start..*first_end),
            text.get(*second_start..*second_end),
            text.get(*first_end..*second_start),
        ) else {
            continue;
        };
        let first_lower = first.to_lowercase();
        let second_lower = second.to_lowercase();
        if !gap.chars().all(char::is_whitespace)
            || !MODALS.contains(&first_lower.as_str())
            || !MODALS.contains(&second_lower.as_str())
        {
            continue;
        }
        let keep_first = case_like(first, first);
        let keep_second = case_like(second, second);
        issues.push(Issue {
            start: *first_start,
            end: *second_end,
            kind: IssueKind::Grammar,
            message: "Two modal verbs in a row are rarely grammatical".into(),
            suggestions: vec![keep_first, keep_second],
        });
    }
}

pub fn check(text: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    check_double_modals(text, &mut issues);
    issues
}
