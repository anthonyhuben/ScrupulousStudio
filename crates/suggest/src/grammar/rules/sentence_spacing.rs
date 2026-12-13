use super::sentence_support::is_abbreviation;
use crate::{Issue, IssueKind, words};

fn check_sentence_spacing(text: &str, issues: &mut Vec<Issue>) {
    let spans = words(text);
    for pair in spans.windows(2) {
        let [(left_start, left_end), (right_start, right_end)] = pair else {
            continue;
        };
        let (Some(left), Some(right), Some(gap)) = (
            text.get(*left_start..*left_end),
            text.get(*right_start..*right_end),
            text.get(*left_end..*right_start),
        ) else {
            continue;
        };
        let punctuation_bytes: usize = gap
            .char_indices()
            .take_while(|(_, ch)| matches!(*ch, '.' | '!' | '?' | '…'))
            .map(|(_, ch)| ch.len_utf8())
            .sum();
        if punctuation_bytes == 0 {
            continue;
        }
        if left.chars().all(char::is_numeric) && right.chars().all(char::is_numeric) {
            continue;
        }
        let punctuation = gap.get(..punctuation_bytes).unwrap_or("");
        // Screenplay dialogue may use an ellipsis as a tight hesitation or
        // interruption marker, so do not require a following space here.
        if punctuation == "..." {
            continue;
        }
        if punctuation == "." && (left.chars().count() == 1 || is_abbreviation(left)) {
            continue;
        }
        let closing = gap.get(punctuation_bytes..).unwrap_or("");
        let closing = closing.trim_start_matches(['"', '”', '\'', '’', ')', ']', '}']);
        if closing.is_empty() {
            let replacement = format!("{gap} ");
            issues.push(Issue {
                start: *left_end,
                end: *right_start,
                kind: IssueKind::Grammar,
                message: "Use a space after sentence-ending punctuation".into(),
                suggestions: vec![replacement],
            });
        }
    }
}

pub fn check(text: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    check_sentence_spacing(text, &mut issues);
    issues
}
