//! Adapts Harper's `pique_interest.rs` without its POS engine.
use super::super::word_choice_support::RuleTokens;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let t = RuleTokens::new(text);
    let mut issues = Vec::new();
    for i in 0..t.spans.len() {
        let replacement = match t.word(i) {
            "peak" | "peek" => "pique",
            "peaked" | "peeked" => "piqued",
            "peaks" | "peeks" => "piques",
            "peaking" | "peeking" => "piquing",
            _ => continue,
        };
        if matches!(
            t.word(i + 1),
            "my" | "your" | "his" | "her" | "its" | "our" | "their"
        ) && t.word(i + 2) == "interest"
            && t.connected(i, i + 2)
        {
            issues.push(t.issue(i, i, &[replacement], "Use “pique” to mean arouse interest."));
        }
    }
    issues
}
