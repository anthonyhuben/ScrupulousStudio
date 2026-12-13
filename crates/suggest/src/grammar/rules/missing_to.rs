//! Adapts Harper's `missing_to.rs` with a curated controller/verb vocabulary.
use super::word_choice_support::{RuleTokens, is_base_verb};
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let t = RuleTokens::new(text);
    let mut issues = Vec::new();
    for i in 0..t.spans.len() {
        if !super::verb_forms::infinitive_controller(t.word(i))
            || !is_base_verb(t.word(i + 1))
            || !t.connected(i, i + 1)
        {
            continue;
        }
        // These can be noun phrases: “need help,” “want change,” “ready aim.”
        let strict = matches!(
            t.word(i),
            "manage" | "managed" | "manages" | "fail" | "failed" | "fails" | "eager" | "unable"
        );
        if !strict
            && !matches!(
                t.word(i + 1),
                "be" | "breathe" | "disappear" | "go" | "know" | "leave" | "understand"
            )
        {
            continue;
        }
        let (start, _) = t.spans[i + 1];
        let mut issue = t.issue(
            i,
            i,
            &["to"],
            "This verb phrase needs “to” before the next verb.",
        );
        issue.start = start;
        issue.end = start;
        issue.suggestions = vec![if text[t.spans[i].0..t.spans[i].1]
            .chars()
            .all(|c| !c.is_lowercase())
        {
            "TO ".into()
        } else {
            "to ".into()
        }];
        issues.push(issue);
    }
    issues
}
