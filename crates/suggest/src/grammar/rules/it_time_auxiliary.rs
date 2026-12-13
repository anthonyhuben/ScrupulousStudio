//! Adapts Harper's `weir_rules/ItTimeAuxiliary.weir` to clear clause starts.
use super::word_choice_support::RuleTokens;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let t = RuleTokens::new(text);
    let mut issues = Vec::new();
    for i in 0..t.spans.len() {
        if t.word(i) != "it"
            || t.word(i + 1) != "time"
            || !matches!(t.word(i + 2), "to" | "for")
            || !t.connected(i, i + 2)
        {
            continue;
        }
        // “Give it time to heal” and “I think it time to leave” are valid.
        let clause_start = i == 0
            || !t.connected(i - 1, i)
            || matches!(
                t.previous(i),
                "if" | "when" | "because" | "since" | "although" | "whether"
            );
        if clause_start {
            issues.push(t.issue(
                i,
                i,
                &["it's", "it is"],
                "This clause needs “it's” or “it is” before “time.”",
            ));
        }
    }
    issues
}
