//! Adapted from Harper harper-core/src/linting/discourse_markers.rs for screenplay action and dialogue blocks.

use super::word_choice_support::word_choice_issue;
use crate::{Issue, words};

fn check_discourse_markers(text: &str, issues: &mut Vec<Issue>) {
    const MARKERS: &[&str] = &[
        "accordingly",
        "alternatively",
        "consequently",
        "conversely",
        "finally",
        "frankly",
        "furthermore",
        "hence",
        "honestly",
        "however",
        "incidentally",
        "indeed",
        "instead",
        "meanwhile",
        "moreover",
        "nevertheless",
        "otherwise",
        "subsequently",
        "therefore",
        "thus",
    ];
    let Some((start, end)) = words(text).first().copied() else {
        return;
    };
    if !text
        .get(..start)
        .unwrap_or("")
        .chars()
        .all(|c| c.is_whitespace() || matches!(c, '"' | '“' | '(' | '['))
    {
        return;
    }
    let Some(marker) = text.get(start..end) else {
        return;
    };
    if !MARKERS
        .iter()
        .any(|candidate| marker.eq_ignore_ascii_case(candidate))
    {
        return;
    }
    let rest = text.get(end..).unwrap_or("");
    let rest = rest.trim_start();
    if rest.is_empty()
        || rest
            .chars()
            .next()
            .is_some_and(|c| matches!(c, ',' | '.' | ';' | ':' | '!' | '?' | '—' | '–'))
    {
        return;
    }
    issues.push(word_choice_issue(
        start,
        end,
        marker,
        &format!("{marker},"),
        "Add a comma after this introductory word",
    ));
}

pub fn check(text: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    check_discourse_markers(text, &mut issues);
    issues
}
