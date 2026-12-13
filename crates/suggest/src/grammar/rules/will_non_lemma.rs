//! Adapts Harper's `will_non_lemma.rs`; preserves interrogative noun phrases.
use super::{verb_forms, word_choice_support::RuleTokens};
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let t = RuleTokens::new(text);
    let mut issues = Vec::new();
    for i in 1..t.spans.len() {
        if !matches!(t.word(i), "will" | "shall") || !t.connected(i - 1, i) {
            continue;
        }
        let previous_span = t.spans[i - 1];
        let named_subject = text[previous_span.0..previous_span.1]
            .chars()
            .next()
            .is_some_and(char::is_uppercase);
        if !super::word_choice_support::is_subject_pronoun(t.previous(i))
            && !super::screenplay_nouns::is_common_plural_noun(t.previous(i))
            && !named_subject
        {
            continue;
        }
        let verb = if t.word(i + 1) == "not" { i + 2 } else { i + 1 };
        if !t.connected(i, verb) {
            continue;
        }
        if let Some(base) = verb_forms::base_form(t.word(verb)) {
            let progressive = format!("be {}", t.word(verb));
            let replacements = if verb_forms::is_progressive(t.word(verb)) {
                vec![base, progressive.as_str()]
            } else {
                vec![base]
            };
            issues.push(t.issue(
                verb,
                verb,
                &replacements,
                "Use the base verb after “will” or “shall,” or add “be” for a progressive form.",
            ));
        }
    }
    issues
}
