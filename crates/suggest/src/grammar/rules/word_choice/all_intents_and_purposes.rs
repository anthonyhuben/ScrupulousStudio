//! Adapted from Harper's `all_intents_and_purposes` phrase-confusion rule.
use super::super::word_choice_support::{case_like, token_gap_is_whitespace, tokenize};
use crate::{Issue, IssueKind};

const WRONG_SINGLE_WORD_FORMS: &[&str] = &["intended", "intense", "intensive", "intrinsic"];
const WRONG_AND_FORMS: &[&str] = &["extents", "intense"];

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 0..tokens.len().saturating_sub(3) {
        let preposition = tokens.get(index).map(String::as_str).unwrap_or("");
        let all = tokens.get(index + 1).map(String::as_str).unwrap_or("");
        let second = tokens.get(index + 2).map(String::as_str).unwrap_or("");
        if !matches!(preposition, "for" | "to") || all != "all" {
            continue;
        }
        let (end_index, incorrect) = if WRONG_SINGLE_WORD_FORMS.contains(&second)
            && tokens
                .get(index + 3)
                .is_some_and(|word| word == "purposes" || word == "purpose")
        {
            (index + 3, true)
        } else if WRONG_AND_FORMS.contains(&second)
            && tokens.get(index + 3).is_some_and(|word| word == "and")
            && tokens
                .get(index + 4)
                .is_some_and(|word| word == "purposes" || word == "purpose")
        {
            (index + 4, true)
        } else if second == "intents"
            && tokens
                .get(index + 3)
                .is_some_and(|word| word == "purposes" || word == "purpose")
        {
            (index + 3, true)
        } else {
            (index, false)
        };
        if !incorrect {
            continue;
        }
        let has_spaces =
            (index..end_index).all(|left| token_gap_is_whitespace(text, &spans, left, left + 1));
        if !has_spaces {
            continue;
        }
        let (Some((start, _)), Some((_, end))) = (spans.get(index), spans.get(end_index)) else {
            continue;
        };
        let Some(sample) = text.get(*start..*end) else {
            continue;
        };
        let replacement = format!("{} all intents and purposes", preposition);
        issues.push(Issue {
            start: *start,
            end: *end,
            kind: IssueKind::Grammar,
            message: "The standard phrase is “for all intents and purposes” or “to all intents and purposes.”".into(),
            suggestions: vec![case_like(&replacement, sample)],
        });
    }
    issues
}
