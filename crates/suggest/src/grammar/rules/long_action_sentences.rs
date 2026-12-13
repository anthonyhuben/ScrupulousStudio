//! Adapted from Harper harper-core/src/linting/long_sentences.rs.

use super::sentence_support::ends_sentence_at;
use crate::{Issue, IssueKind, words};

fn check_long_action_sentences(text: &str, issues: &mut Vec<Issue>) {
    let spans = words(text);
    let mut sentence_start = 0;
    for (index, (start, end)) in spans.iter().copied().enumerate() {
        let Some(word) = text.get(start..end) else {
            continue;
        };
        if ends_sentence_at(text, end, word) {
            add_long_sentence_issue(&spans, sentence_start, index, issues);
            sentence_start = index + 1;
        }
    }
    if sentence_start < spans.len() {
        add_long_sentence_issue(&spans, sentence_start, spans.len() - 1, issues);
    }
}

fn add_long_sentence_issue(
    spans: &[(usize, usize)],
    sentence_start: usize,
    sentence_end: usize,
    issues: &mut Vec<Issue>,
) {
    let count = sentence_end.saturating_sub(sentence_start) + 1;
    if count <= 40 {
        return;
    }
    let (Some((start, _)), Some((_, end))) = (spans.get(sentence_start), spans.get(sentence_end))
    else {
        return;
    };
    issues.push(Issue {
        start: *start,
        end: *end,
        kind: IssueKind::Grammar,
        message: format!("This sentence is {count} words long; consider splitting it"),
        suggestions: Vec::new(),
    });
}

pub fn check(text: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    check_long_action_sentences(text, &mut issues);
    issues
}
