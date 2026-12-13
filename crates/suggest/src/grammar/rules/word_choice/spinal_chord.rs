//! Adapts Harper's `weir_rules/SpinalChord.weir` to Scrupulous word spans.
use super::super::word_choice_support::check_phrases;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    check_phrases(
        text,
        &[
            ("spinal chord", "spinal cord"),
            ("spinal chords", "spinal cords"),
            ("vocal chord", "vocal cord"),
            ("vocal chords", "vocal cords"),
            ("umbilical chord", "umbilical cord"),
            ("umbilical chords", "umbilical cords"),
            ("electrical chord", "electrical cord"),
            ("electrical chords", "electrical cords"),
        ],
        "Use “cord” for anatomy or wiring; “chord” is a musical term.",
    )
}
