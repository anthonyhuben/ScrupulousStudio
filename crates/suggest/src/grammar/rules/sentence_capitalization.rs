//! Adapted from Harper harper-core/src/linting/sentence_capitalization.rs for screenplay fragments and parentheticals.

use super::sentence_support::{ends_sentence_at, ends_with_ellipsis_at, likely_full_sentence};
use crate::{Issue, IssueKind, Options, is_within_parenthetical, words};

fn follows_double_hyphen(text: &str, word_start: usize) -> bool {
    text.get(..word_start)
        .is_some_and(|prefix| prefix.trim_end().ends_with("--"))
}

fn check_sentence_capitalization(text: &str, opts: &Options, issues: &mut Vec<Issue>) {
    let spans = words(text);
    let mut after_sentence_end = true;
    let mut after_ellipsis = ends_with_ellipsis_at(text, 0);
    let mut saw_sentence_end = false;
    for (index, (start, end)) in spans.iter().enumerate() {
        let Some(word) = text.get(*start..*end) else {
            continue;
        };
        let in_parenthetical = opts.is_parenthetical || is_within_parenthetical(text, *start);
        if !in_parenthetical
            && after_sentence_end
            && !after_ellipsis
            && word.chars().next().is_some_and(char::is_lowercase)
            && word.chars().all(char::is_alphabetic)
            && !word.chars().skip(1).any(char::is_uppercase)
            && !follows_double_hyphen(text, *start)
            && (saw_sentence_end || likely_full_sentence(text, &spans, index, opts))
        {
            let fixed = word
                .chars()
                .next()
                .map(|first| first.to_uppercase().chain(word.chars().skip(1)).collect())
                .unwrap_or_default();
            issues.push(Issue {
                start: *start,
                end: *end,
                kind: IssueKind::Grammar,
                message: "Capitalize the first word of a sentence".into(),
                suggestions: vec![fixed],
            });
        }

        let ends_sentence = ends_sentence_at(text, *end, word);
        let ends_ellipsis = ends_sentence && ends_with_ellipsis_at(text, *end);
        saw_sentence_end |= ends_sentence;
        if !in_parenthetical {
            after_sentence_end = ends_sentence;
            after_ellipsis = ends_ellipsis;
        } else if ends_sentence {
            after_sentence_end = true;
            after_ellipsis = ends_ellipsis;
        }
    }
}

pub fn check(text: &str, opts: &Options) -> Vec<Issue> {
    let mut issues = Vec::new();
    check_sentence_capitalization(text, opts, &mut issues);
    issues
}
