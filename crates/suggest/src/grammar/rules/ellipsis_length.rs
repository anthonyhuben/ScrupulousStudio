//! Adapted from Harper's ellipsis-length formatting rule for screenplay prose.
use crate::{Issue, IssueKind};

pub fn check(text: &str) -> Vec<Issue> {
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut issues = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        if chars[index].1 != '.' {
            index += 1;
            continue;
        }
        let run_start = index;
        while index < chars.len() && chars[index].1 == '.' {
            index += 1;
        }
        let run_len = index - run_start;
        if run_len == 1 || run_len == 3 {
            continue;
        }
        let start = chars[run_start].0;
        let end = chars
            .get(index)
            .map(|(offset, _)| *offset)
            .unwrap_or(text.len());
        issues.push(Issue {
            start,
            end,
            kind: IssueKind::Formatting,
            message: "Use three periods for a screenplay ellipsis.".into(),
            suggestions: vec!["...".into()],
        });
    }
    issues
}
