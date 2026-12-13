//! Distinguishes `their`, `there`, and `they're` before common screenplay nouns.
use super::super::screenplay_nouns::{is_common_possessive_noun, is_singular_noun};
use super::super::word_choice_support::{token_gap_is_whitespace, tokenize, word_choice_issue};
use crate::Issue;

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
        let replacement =
            if lower == "their" && separated && matches!(next, "is" | "are" | "was" | "were") {
                Some(("there", "Use \"there\" to introduce a clause"))
            } else if lower == "there" && separated && is_common_possessive_noun(next) {
                Some((
                    "their",
                    "Use the possessive determiner \"their\" before a noun",
                ))
            } else if lower == "there" && next == "own" && separated {
                Some((
                    "their",
                    "Use the possessive determiner \"their\" before \"own\"",
                ))
            } else if lower == "they're" && separated && (next == "own" || is_singular_noun(next)) {
                Some((
                    "their",
                    "Use the possessive determiner \"their\" before a noun",
                ))
            } else {
                None
            };
        if let Some((replacement, message)) = replacement {
            issues.push(word_choice_issue(start, end, word, replacement, message));
        }
    }
    issues
}
