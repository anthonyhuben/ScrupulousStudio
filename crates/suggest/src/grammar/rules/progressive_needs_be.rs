//! Adapts Harper's `progressive_needs_be.rs`, retaining both possible meanings.
use super::{verb_forms, word_choice_support::RuleTokens};
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let t = RuleTokens::new(text);
    let mut issues = Vec::new();
    for i in 0..t.spans.len() {
        let (end, progressive, perfect) = match t.word(i) {
            "i've" => (i, "I'm", "I've been"),
            "we've" => (i, "we're", "we've been"),
            "you've" => (i, "you're", "you've been"),
            "they've" => (i, "they're", "they've been"),
            "i" if t.word(i + 1) == "have" => (i + 1, "I am", "I have been"),
            "we" if t.word(i + 1) == "have" => (i + 1, "we are", "we have been"),
            "you" if t.word(i + 1) == "have" => (i + 1, "you are", "you have been"),
            "they" if t.word(i + 1) == "have" => (i + 1, "they are", "they have been"),
            _ => continue,
        };
        let verb = if matches!(t.word(end + 1), "not" | "still" | "already" | "always") {
            end + 2
        } else {
            end + 1
        };
        if !t.connected(i, verb) || !verb_forms::is_progressive(t.word(verb)) {
            continue;
        }
        // “I have running water / swimming lessons” are ordinary noun phrases.
        // Only recognize a following clause end, adverb or verb complement.
        let complement = t.word(verb + 1);
        let clause_end = !t.connected(verb, verb + 1);
        if !clause_end
            && !matches!(
                complement,
                "at" | "for"
                    | "from"
                    | "in"
                    | "into"
                    | "on"
                    | "out"
                    | "over"
                    | "to"
                    | "with"
                    | "without"
                    | "it"
                    | "him"
                    | "her"
                    | "them"
                    | "me"
                    | "you"
                    | "today"
                    | "yesterday"
                    | "tomorrow"
                    | "now"
                    | "here"
                    | "there"
                    | "again"
                    | "hard"
                    | "late"
            )
        {
            continue;
        }
        let (issue_end, progressive, perfect) = if verb > end + 1 {
            let adverb = t.word(end + 1);
            let perfect_helper = perfect.strip_suffix(" been").unwrap_or(perfect);
            (
                end + 1,
                format!("{progressive} {adverb}"),
                format!("{perfect_helper} {adverb} been"),
            )
        } else {
            (end, progressive.to_owned(), perfect.to_owned())
        };
        let issue = t.issue(
            i,
            issue_end,
            &[&progressive, &perfect],
            "Use a progressive helper, or add “been” for a perfect progressive.",
        );
        issues.push(issue);
    }
    issues
}
