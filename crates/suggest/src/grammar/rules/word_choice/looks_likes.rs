//! Adapts Harper's `weir_rules/LooksLikes.weir` to Scrupulous word spans.
use super::super::word_choice_support::check_phrases;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    check_phrases(
        text,
        &[
            ("looks likes", "looks like"),
            ("looked likes", "looked like"),
            ("looking likes", "looking like"),
        ],
        "Use “like” after this form of “look.”",
    )
}
