//! Adapts Harper's `weir_rules/CaseInPoint.weir` with an exception for “point out.”
use super::super::word_choice_support::RuleTokens;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let t = RuleTokens::new(text);
    let mut issues = Vec::new();
    for i in 0..t.spans.len() {
        if t.word(i) == "case"
            && t.word(i + 1) == "and"
            && t.word(i + 2) == "point"
            && t.connected(i, i + 2)
            && !(t.connected(i + 2, i + 3) && matches!(t.word(i + 3), "out" | "at" | "to"))
        {
            issues.push(t.issue(i + 1, i + 1, &["in"], "The expression is “case in point.”"));
        }
    }
    issues
}
