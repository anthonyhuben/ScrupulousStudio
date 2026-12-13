//! Adapts Harper's `phrase_set_corrections/mod.rs: WorseOrWorst`.
use super::super::word_choice_support::{RuleTokens, check_phrases};
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let message = "Use “worse” for a comparison and “worst” for the most extreme case.";
    let mut issues = check_phrases(
        text,
        &[
            ("a lot worst", "a lot worse"),
            ("far worst", "far worse"),
            ("much worst", "much worse"),
            ("turn for the worst", "turn for the worse"),
            ("worse case scenario", "worst-case scenario"),
            ("worse-case scenario", "worst-case scenario"),
        ],
        message,
    );
    let t = RuleTokens::new(text);
    for i in 0..t.spans.len() {
        if t.word(i) == "worse"
            && i > 0
            && t.previous(i) == "at"
            && t.connected(i - 1, i)
            && (!t.connected(i, i + 1)
                || matches!(
                    t.word(i + 1),
                    "we" | "they" | "you" | "i" | "he" | "she" | "it"
                ))
        {
            issues.push(t.issue(i, i, &["worst"], message));
        }
        if t.word(i) == "worst"
            && i > 0
            && t.connected(i - 1, i)
            && !(t.word(i + 1) == "case" && t.connected(i, i + 1))
            && matches!(
                t.previous(i),
                "get"
                    | "gets"
                    | "getting"
                    | "got"
                    | "gotten"
                    | "become"
                    | "becomes"
                    | "became"
                    | "becoming"
            )
        {
            issues.push(t.issue(i, i, &["worse"], message));
        }
    }
    issues.sort_by_key(|issue| (issue.start, issue.end));
    issues
}
