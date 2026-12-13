//! Adapts Harper's `criteria_phenomena` rules in explicit number contexts.
use super::word_choice_support::RuleTokens;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let t = RuleTokens::new(text);
    let mut issues = Vec::new();
    for i in 1..t.spans.len() {
        if !t.connected(i - 1, i) {
            continue;
        }
        let previous = t.previous(i);
        let singular = matches!(
            previous,
            "a" | "an" | "one" | "1" | "this" | "that" | "each" | "every"
        );
        let plural = matches!(
            previous,
            "two" | "three" | "four" | "five" | "several" | "many" | "these" | "those"
        ) || previous.parse::<u64>().is_ok_and(|number| number > 1);
        let replacement = match t.word(i) {
            "criteria" if singular => "criterion",
            "phenomena" if singular => "phenomenon",
            "criterion" if plural => "criteria",
            "phenomenon" if plural => "phenomena",
            _ => continue,
        };
        issues.push(t.issue(
            i,
            i,
            &[replacement],
            "Match the singular or plural noun to its determiner.",
        ));
    }
    issues
}
