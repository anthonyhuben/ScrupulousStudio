//! Adapts Harper's `phrase_set_corrections/mod.rs: WreakHavoc` to Scrupulous word spans.
use super::super::word_choice_support::check_phrases;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    check_phrases(
        text,
        &[
            ("wreck havoc", "wreak havoc"),
            ("wrecks havoc", "wreaks havoc"),
            ("wrecked havoc", "wreaked havoc"),
            ("wrecking havoc", "wreaking havoc"),
        ],
        "The expression is “wreak havoc.”",
    )
}
