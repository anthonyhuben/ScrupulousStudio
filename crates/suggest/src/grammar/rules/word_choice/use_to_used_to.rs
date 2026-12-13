//! Adapts Harper's `phrase_set_corrections/mod.rs: UseToUsedTo` to Scrupulous word spans.
use super::super::word_choice_support::check_phrases;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    check_phrases(
        text,
        &[
            ("am use to", "am used to"),
            ("are use to", "are used to"),
            ("is use to", "is used to"),
            ("was use to", "was used to"),
            ("were use to", "were used to"),
            ("be use to", "be used to"),
            ("i'm use to", "i'm used to"),
            ("we're use to", "we're used to"),
            ("you're use to", "you're used to"),
            ("they're use to", "they're used to"),
            ("he's use to", "he's used to"),
            ("she's use to", "she's used to"),
            ("it's use to", "it's used to"),
            ("getting use to", "getting used to"),
            ("get use to", "get used to"),
            ("gets use to", "gets used to"),
            ("got use to", "got used to"),
        ],
        "Use “used to” when meaning accustomed to.",
    )
}
