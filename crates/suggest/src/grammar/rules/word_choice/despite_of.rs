//! Adapted from Harper's `despite_of` rule.
use super::super::word_choice_support::{case_like, token_gap_is_whitespace, tokenize};
use crate::{Issue, IssueKind};

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 0..tokens.len().saturating_sub(1) {
        if tokens.get(index).is_none_or(|word| word != "despite")
            || tokens.get(index + 1).is_none_or(|word| word != "of")
            || !token_gap_is_whitespace(text, &spans, index, index + 1)
        {
            continue;
        }
        let (Some((start, _)), Some((_, end))) = (spans.get(index), spans.get(index + 1)) else {
            continue;
        };
        let Some(sample) = text.get(*start..*end) else {
            continue;
        };
        issues.push(Issue {
            start: *start,
            end: *end,
            kind: IssueKind::Grammar,
            message: "Use “despite” or “in spite of”; “despite of” is not standard.".into(),
            suggestions: vec![
                case_like("despite", sample),
                case_like("in spite of", sample),
            ],
        });
    }
    issues
}
