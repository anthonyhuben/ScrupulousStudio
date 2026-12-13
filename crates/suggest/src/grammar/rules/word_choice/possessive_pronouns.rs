//! Removes apostrophes from possessive pronouns such as `hers` and `theirs`.
use super::super::word_choice_support::{tokenize, word_choice_issue};
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for (index, (start, end)) in spans.iter().copied().enumerate() {
        let lower = tokens.get(index).map(String::as_str).unwrap_or("");
        let Some(replacement) = (match lower {
            "her's" => Some("hers"),
            "our's" => Some("ours"),
            "their's" => Some("theirs"),
            "your's" => Some("yours"),
            _ => None,
        }) else {
            continue;
        };
        let Some(word) = text.get(start..end) else {
            continue;
        };
        issues.push(word_choice_issue(
            start,
            end,
            word,
            replacement,
            "Possessive pronouns do not take an apostrophe",
        ));
    }
    issues
}
