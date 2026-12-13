//! Distinguishes the possessive `its` from the contraction `it's`.
use super::super::word_choice_support::{
    case_like, token_gap_is_whitespace, tokenize, word_choice_issue,
};
use crate::{Issue, IssueKind};

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for (index, (start, end)) in spans.iter().copied().enumerate() {
        let Some(word) = text.get(start..end) else {
            continue;
        };
        let lower = tokens.get(index).map(String::as_str).unwrap_or("");
        let next = tokens.get(index + 1).map(String::as_str).unwrap_or("");
        let separated = token_gap_is_whitespace(text, &spans, index, index + 1);
        if lower == "its" && separated && matches!(next, "a" | "an" | "the") {
            issues.push(word_choice_issue(
                start,
                end,
                word,
                "it's",
                "Use \"it's\" for \"it is\"",
            ));
        } else if lower == "its" && separated && matches!(next, "is" | "was" | "has") {
            let replacement = match next {
                "is" => "it is",
                "was" => "it was",
                _ => "it has",
            };
            let issue_end = spans.get(index + 1).map(|s| s.1).unwrap_or(end);
            issues.push(Issue {
                start,
                end: issue_end,
                kind: IssueKind::Grammar,
                message: "Use the pronoun \"it\" before a verb".into(),
                suggestions: vec![case_like(replacement, word)],
            });
        } else if lower == "it's" && next == "own" && separated {
            issues.push(word_choice_issue(
                start,
                end,
                word,
                "its",
                "Use the possessive form \"its\" before a noun",
            ));
        }
    }
    issues
}
