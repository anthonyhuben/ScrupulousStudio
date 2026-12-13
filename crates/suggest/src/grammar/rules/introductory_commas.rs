//! Adds the comma after common introductory time and transition phrases.
//! Complements Harper's introductory discourse-marker check with screenplay blocking beats.

use crate::{Issue, IssueKind, words};

const PHRASES: &[&[&str]] = &[
    &["at", "first"],
    &["at", "last"],
    &["at", "that", "moment"],
    &["after", "a", "moment"],
    &["after", "a", "while"],
    &["a", "moment", "later"],
    &["a", "few", "minutes", "later"],
    &["a", "few", "seconds", "later"],
    &["by", "then"],
    &["for", "a", "moment"],
    &["in", "the", "meantime"],
    &["in", "the", "morning"],
    &["in", "the", "afternoon"],
    &["in", "the", "evening"],
    &["in", "the", "end"],
    &["soon", "after"],
    &["without", "warning"],
];

pub fn check(text: &str) -> Vec<Issue> {
    let spans = words(text);
    let tokens: Vec<String> = spans
        .iter()
        .filter_map(|(start, end)| text.get(*start..*end).map(str::to_lowercase))
        .collect();
    let mut issues = Vec::new();

    for phrase in PHRASES {
        if phrase.len() >= tokens.len()
            || !phrase.iter().enumerate().all(|(offset, word)| {
                tokens
                    .get(offset)
                    .is_some_and(|token| token.as_str() == *word)
            })
        {
            continue;
        }
        let Some((_, phrase_end)) = spans.get(phrase.len() - 1).copied() else {
            continue;
        };
        let Some((next_start, _)) = spans.get(phrase.len()).copied() else {
            continue;
        };
        if phrase.len() == 2
            && phrase[0] == "at"
            && phrase[1] == "first"
            && tokens
                .get(phrase.len())
                .is_some_and(|word| matches!(word.as_str(), "glance" | "light"))
        {
            continue;
        }
        if phrase.len() == 2
            && phrase[0] == "at"
            && phrase[1] == "last"
            && tokens
                .get(phrase.len())
                .is_some_and(|word| word == "resort")
        {
            continue;
        }
        if phrase.len() == 3
            && phrase[0] == "in"
            && phrase[1] == "the"
            && phrase[2] == "morning"
            && tokens.get(phrase.len()).is_some_and(|word| {
                matches!(
                    word.as_str(),
                    "air" | "hours" | "light" | "sun" | "sunlight"
                )
            })
        {
            continue;
        }
        let Some(gap) = text.get(phrase_end..next_start) else {
            continue;
        };
        if !gap.chars().all(char::is_whitespace) || gap.is_empty() {
            continue;
        }
        let label = phrase.join(" ");
        issues.push(Issue {
            start: phrase_end,
            end: next_start,
            kind: IssueKind::Grammar,
            message: format!("Add a comma after the introductory phrase “{label}”"),
            suggestions: vec![format!(",{gap}")],
        });
    }
    issues
}
