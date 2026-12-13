//! Finds an unmatched straight or typographic double-quote mark.
//! Adapted from Harper's `unclosed_quotes` rule for paragraph-level contexts.

use crate::{Issue, IssueKind};

pub fn check(text: &str) -> Vec<Issue> {
    let mut open_quotes: Vec<char> = Vec::new();
    let mut issues = Vec::new();

    for (index, character) in text.char_indices() {
        match character {
            '"' => {
                let escaped = text
                    .get(..index)
                    .map(|prefix| prefix.chars().rev().take_while(|c| *c == '\\').count() % 2 == 1)
                    .unwrap_or(false);
                if escaped {
                    continue;
                }
                if let Some(open_index) = open_quotes.iter().rposition(|quote| *quote == '"') {
                    open_quotes.remove(open_index);
                } else {
                    open_quotes.push('"');
                }
            }
            '“' => open_quotes.push('“'),
            '”' => {
                if let Some(open_index) = open_quotes.iter().rposition(|quote| *quote == '“') {
                    open_quotes.remove(open_index);
                } else {
                    issues.push(Issue {
                        start: index,
                        end: index + character.len_utf8(),
                        kind: IssueKind::Formatting,
                        message: "This closing quotation mark has no matching opening mark".into(),
                        suggestions: Vec::new(),
                    });
                }
            }
            _ => {}
        }
    }

    if !open_quotes.is_empty() {
        let closing: String = open_quotes
            .iter()
            .rev()
            .map(|quote| if *quote == '“' { '”' } else { '"' })
            .collect();
        issues.push(Issue {
            start: text.len(),
            end: text.len(),
            kind: IssueKind::Formatting,
            message: "This quotation needs matching closing marks".into(),
            suggestions: vec![closing],
        });
    }
    issues
}
