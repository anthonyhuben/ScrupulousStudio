//! Screenplay-safe possessive/contraction distinctions for `your` and `you're`.
use super::super::screenplay_nouns::is_singular_noun;
use super::super::word_choice_support::{
    case_like, is_base_verb, token_gap_is_whitespace, tokenize, word_choice_issue,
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
        let after_next = tokens.get(index + 2).map(String::as_str).unwrap_or("");
        let separated = token_gap_is_whitespace(text, &spans, index, index + 1);
        if lower == "your"
            && separated
            && matches!(next, "is" | "are" | "was" | "were" | "has" | "have")
        {
            let (replacement, issue_end) = match next {
                "is" => ("you are", spans.get(index + 1).map(|s| s.1).unwrap_or(end)),
                "was" => ("you were", spans.get(index + 1).map(|s| s.1).unwrap_or(end)),
                "has" => ("you have", spans.get(index + 1).map(|s| s.1).unwrap_or(end)),
                _ => ("you", end),
            };
            issues.push(Issue {
                start,
                end: issue_end,
                kind: IssueKind::Grammar,
                message: "Use the subject pronoun \"you\" before a verb".into(),
                suggestions: vec![case_like(replacement, word)],
            });
        } else if lower == "your"
            && next == "welcome"
            && separated
            && (after_next.is_empty()
                || matches!(after_next, "back" | "here" | "again")
                || (after_next == "to"
                    && tokens
                        .get(index + 3)
                        .map(String::as_str)
                        .is_some_and(is_base_verb)))
        {
            issues.push(word_choice_issue(
                start,
                end,
                word,
                "you're",
                "Use the contraction \"you're\" in this greeting",
            ));
        } else if lower == "you're" && separated && (next == "own" || is_singular_noun(next)) {
            issues.push(word_choice_issue(
                start,
                end,
                word,
                "your",
                "Use the possessive determiner \"your\" before a noun",
            ));
        }
    }
    issues
}
