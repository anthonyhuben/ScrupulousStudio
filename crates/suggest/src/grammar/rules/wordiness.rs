//! Wordiness rules that flag redundant phrases.

mod harper_style;
mod over_plus;
mod phrase_redundancies;
mod redundant_acronyms;
mod redundant_modifiers;

pub mod sufficient_enough;

use crate::Issue;

pub fn check(text: &str, narrative: bool) -> Vec<Issue> {
    let mut issues = sufficient_enough::check(text);
    issues.extend(phrase_redundancies::check(text));
    issues.extend(over_plus::check(text));
    issues.extend(redundant_acronyms::check(text));
    issues.extend(redundant_modifiers::check(text));
    issues.extend(harper_style::check(text, narrative));
    issues.sort_by_key(|issue| (issue.start, issue.end));
    issues.dedup_by(|a, b| a.start == b.start && a.end == b.end);
    issues
}
