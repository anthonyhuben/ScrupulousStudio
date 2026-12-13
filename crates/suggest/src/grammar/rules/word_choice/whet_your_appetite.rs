//! Adapts Harper's `weir_rules/WhetYourAppetite.weir`, including inflected forms.
use super::super::word_choice_support::RuleTokens;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let t = RuleTokens::new(text);
    let mut issues = Vec::new();
    for i in 0..t.spans.len() {
        let replacement = match t.word(i) {
            "wet" => "whet",
            "wets" => "whets",
            "wetted" => "whetted",
            "wetting" => "whetting",
            _ => continue,
        };
        if matches!(
            t.word(i + 1),
            "my" | "your" | "his" | "her" | "our" | "their"
        ) && t.word(i + 2) == "appetite"
            && t.connected(i, i + 2)
        {
            issues.push(t.issue(
                i,
                i,
                &[replacement],
                "Use “whet” to mean stimulate an appetite.",
            ));
        }
    }
    issues
}
