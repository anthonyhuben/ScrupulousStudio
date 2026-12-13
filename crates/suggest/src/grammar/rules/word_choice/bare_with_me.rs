//! Adapts Harper's `weir_rules/BareWithMe.weir` to Scrupulous word spans.
use super::super::word_choice_support::check_phrases;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    check_phrases(
        text,
        &[
            ("bare with me", "bear with me"),
            ("bare with us", "bear with us"),
            ("bare with him", "bear with him"),
            ("bare with her", "bear with her"),
            ("bare with them", "bear with them"),
        ],
        "Use “bear with” to ask for patience.",
    )
}
