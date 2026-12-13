//! Adapts Harper's `weir_rules/StrikeChord.weir` to clear figurative contexts.
//! A physical cord may legitimately be struck in action prose.
use super::super::word_choice_support::RuleTokens;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let t = RuleTokens::new(text);
    let mut issues = Vec::new();
    for i in 0..t.spans.len() {
        let audience = matches!(
            t.word(i + 4),
            "me" | "us" | "you" | "him" | "her" | "them" | "everyone" | "everybody"
        ) && (!t.connected(i + 4, i + 5)
            || matches!(t.word(i + 5), "and" | "but" | "today" | "again"))
            || t.word(i + 4) == "the"
                && matches!(t.word(i + 5), "audience" | "listeners" | "crowd")
                && t.connected(i + 3, i + 5);
        if matches!(t.word(i), "strike" | "strikes" | "struck" | "striking")
            && t.word(i + 1) == "a"
            && t.word(i + 2) == "cord"
            && matches!(t.word(i + 3), "with" | "in")
            && t.connected(i, i + 3)
            && audience
        {
            issues.push(t.issue(
                i + 2,
                i + 2,
                &["chord"],
                "Use “chord” in the expression about emotional resonance.",
            ));
        }
    }
    issues
}
