//! Adapts Harper's `weir_rules/BeckAndCall.weir`, preserving “step back and call.”
use super::super::word_choice_support::RuleTokens;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let t = RuleTokens::new(text);
    let mut issues = Vec::new();
    for i in 1..t.spans.len() {
        if !matches!(
            t.previous(i),
            "my" | "your" | "his" | "her" | "its" | "our" | "their"
        ) || !t.connected(i - 1, i)
        {
            continue;
        }
        let end = if t.word(i) == "back" && t.word(i + 1) == "and" && t.word(i + 2) == "call" {
            i + 2
        } else if t.word(i) == "beckon" && t.word(i + 1) == "call" {
            i + 1
        } else {
            continue;
        };
        if t.connected(i, end) {
            issues.push(t.issue(
                i,
                end,
                &["beck and call"],
                "The expression is “at someone's beck and call.”",
            ));
        }
    }
    issues
}
