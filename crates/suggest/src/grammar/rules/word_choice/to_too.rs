//! Adapts Harper's `to_two_too` and `phrase_set_corrections` (ToTooIdioms/TooTo).
use super::super::word_choice_support::{RuleTokens, check_phrases};
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let mut issues = check_phrases(
        text,
        &[
            ("to big to fail", "too big to fail"),
            ("too big too fail", "too big to fail"),
            ("to good to be true", "too good to be true"),
            ("too good too be true", "too good to be true"),
            ("spoke to soon", "spoke too soon"),
            ("spoken to soon", "spoken too soon"),
            ("to big for", "too big for"),
        ],
        "Use “to” for an infinitive and “too” for excess or addition.",
    );
    let t = RuleTokens::new(text);
    for i in 0..t.spans.len() {
        if t.word(i) != "to" {
            continue;
        }
        let excess = (t.word(i + 1) == "much"
            || t.word(i + 1) == "many"
                && i > 0
                && t.connected(i - 1, i)
                && matches!(
                    t.previous(i),
                    "have" | "has" | "had" | "is" | "are" | "was" | "were"
                ))
            && t.word(i + 2) != "of"
            && t.connected(i, i + 1);
        let clause_end = i + 1 == t.spans.len() || !t.connected(i, i + 1);
        // Preserve prepositional “who to ask” and “Who are you talking to?”
        let addition = clause_end
            && i == 1
            && t.connected(i - 1, i)
            && (matches!(t.previous(i), "me" | "us")
                || t.previous(i) == "you" && !text[t.spans[i].1..].trim_start().starts_with('?'));
        if excess || addition {
            issues.push(t.issue(i, i, &["too"], "Use “too” to mean excessively or also."));
        }
    }
    issues.sort_by_key(|issue| (issue.start, issue.end));
    issues
}
