//! Adapted from Harper's `all_hell_break_loose` fixed-phrase rule.
use super::super::word_choice_support::{case_like, token_gap_is_whitespace, tokenize};
use crate::{Issue, IssueKind};

const BREAK_FORMS: &[&str] = &["break", "breaking", "breaks", "broke", "broken"];

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 0..tokens.len().saturating_sub(3) {
        let phrase_matches = tokens.get(index).is_some_and(|word| word == "all")
            && tokens.get(index + 1).is_some_and(|word| word == "hell")
            && tokens
                .get(index + 2)
                .is_some_and(|word| BREAK_FORMS.contains(&word.as_str()))
            && tokens.get(index + 3).is_some_and(|word| word == "out");
        let has_spaces = token_gap_is_whitespace(text, &spans, index, index + 1)
            && token_gap_is_whitespace(text, &spans, index + 1, index + 2)
            && token_gap_is_whitespace(text, &spans, index + 2, index + 3);
        if !phrase_matches || !has_spaces {
            continue;
        }
        let Some((start, end)) = spans.get(index + 3).copied() else {
            continue;
        };
        let Some(sample) = text.get(start..end) else {
            continue;
        };
        issues.push(Issue {
            start,
            end,
            kind: IssueKind::Grammar,
            message: "The idiom is “all hell breaks loose.”".into(),
            suggestions: vec![case_like("loose", sample)],
        });
    }
    issues
}
