//! Adapts Harper's `weir_rules/FreeRein.weir` to Scrupulous word spans.
use super::super::word_choice_support::check_phrases;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    check_phrases(
        text,
        &[("free reign", "free rein")],
        "Use “free rein” for freedom to act.",
    )
}
