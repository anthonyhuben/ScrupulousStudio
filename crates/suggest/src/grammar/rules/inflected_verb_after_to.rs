//! Adapts Harper's `inflected_verb_after_to.rs` only in clear infinitive contexts.
use super::{verb_forms, word_choice_support::RuleTokens};
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let t = RuleTokens::new(text);
    let mut issues = Vec::new();
    for i in 1..t.spans.len() {
        if t.word(i) != "to"
            || !verb_forms::infinitive_controller(t.previous(i))
            || !t.connected(i - 1, i + 1)
        {
            continue;
        }
        if let Some(base) = verb_forms::base_form(t.word(i + 1)) {
            issues.push(t.issue(
                i + 1,
                i + 1,
                &[base],
                "Use the base verb after infinitive “to.”",
            ));
        }
    }
    issues
}
