//! Removes redundant comparative or superlative markers.
//! Mirrors Harper's adjective-degree check with an intentionally short lexicon.

use super::word_choice_support::{case_like, token_gap_is_whitespace, tokenize};
use crate::{Issue, IssueKind};

const DOUBLE_COMPARATIVES: &[&str] = &[
    "better", "closer", "easier", "earlier", "farther", "faster", "fewer", "greater", "happier",
    "harder", "higher", "larger", "later", "less", "longer", "lower", "more", "nearer", "older",
    "quicker", "shorter", "slower", "smaller", "sooner", "stronger", "taller", "tighter", "warmer",
    "weaker", "worse", "younger",
];
const DOUBLE_SUPERLATIVES: &[&str] = &[
    "best",
    "biggest",
    "closest",
    "easiest",
    "earliest",
    "fastest",
    "fewest",
    "greatest",
    "happiest",
    "hardest",
    "highest",
    "largest",
    "latest",
    "least",
    "longest",
    "lowest",
    "nearest",
    "oldest",
    "quickest",
    "shortest",
    "slowest",
    "smallest",
    "strongest",
    "tallest",
    "tightest",
    "warmest",
    "weakest",
    "worst",
    "youngest",
];

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 0..tokens.len().saturating_sub(1) {
        let marker = tokens.get(index).map(String::as_str).unwrap_or("");
        let adjective = tokens.get(index + 1).map(String::as_str).unwrap_or("");
        let redundant = match marker {
            "more" => DOUBLE_COMPARATIVES.contains(&adjective),
            "most" => DOUBLE_SUPERLATIVES.contains(&adjective),
            _ => false,
        };
        if !redundant || !token_gap_is_whitespace(text, &spans, index, index + 1) {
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
            kind: IssueKind::Redundancy,
            message: format!(
                "“{marker}” already marks “{adjective}” as comparative or superlative"
            ),
            suggestions: vec![case_like(adjective, sample)],
        });
    }
    issues
}
