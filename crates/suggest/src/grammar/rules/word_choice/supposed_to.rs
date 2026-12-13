//! Adapts Harper's `weir_rules/SupposedTo.weir` only after forms of “be.”
use super::super::word_choice_support::RuleTokens;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let t = RuleTokens::new(text);
    let mut issues = Vec::new();
    for i in 1..t.spans.len() {
        if t.word(i) != "suppose" || t.word(i + 1) != "to" || !t.connected(i, i + 1) {
            continue;
        }
        let helper = if matches!(t.previous(i), "not" | "never") && i >= 2 {
            i - 2
        } else {
            i - 1
        };
        if t.connected(helper, i)
            && matches!(
                t.word(helper),
                "am" | "are"
                    | "is"
                    | "was"
                    | "were"
                    | "be"
                    | "been"
                    | "being"
                    | "i'm"
                    | "you're"
                    | "he's"
                    | "she's"
                    | "it's"
                    | "we're"
                    | "they're"
                    | "that's"
                    | "isn't"
                    | "aren't"
                    | "wasn't"
                    | "weren't"
            )
        {
            issues.push(t.issue(
                i,
                i,
                &["supposed"],
                "Use “supposed to” after a form of “be.”",
            ));
        }
    }
    issues
}
