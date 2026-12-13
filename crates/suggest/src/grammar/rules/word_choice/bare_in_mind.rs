//! Adapts Harper's `weir_rules/BareInMind.weir` to Scrupulous word spans.
use super::super::word_choice_support::check_phrases;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    check_phrases(
        text,
        &[("bare in mind", "bear in mind")],
        "The expression is “bear in mind.”",
    )
}
