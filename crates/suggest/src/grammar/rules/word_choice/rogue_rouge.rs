//! Adapts the unambiguous phrases from Harper's `rogue_rouge.rs`.
//! Brand, character, and place names outside these phrases are left alone.
use super::super::word_choice_support::RuleTokens;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let t = RuleTokens::new(text);
    let mut issues = Vec::new();
    for i in 0..t.spans.len() {
        let replacement = if t.word(i) == "rouge"
            && i > 0
            && t.connected(i - 1, i)
            && matches!(t.previous(i), "go" | "goes" | "going" | "gone" | "went")
        {
            "rogue"
        } else if t.word(i) == "rogue"
            && (i > 0
                && t.connected(i - 1, i)
                && matches!(t.previous(i), "baton" | "moulin" | "khmer")
                || t.connected(i, i + 1) && t.word(i + 1) == "lipstick")
        {
            "rouge"
        } else {
            continue;
        };
        issues.push(t.issue(
            i,
            i,
            &[replacement],
            "“Rouge” is a color or makeup; “rogue” means acting outside the rules.",
        ));
    }
    issues
}
