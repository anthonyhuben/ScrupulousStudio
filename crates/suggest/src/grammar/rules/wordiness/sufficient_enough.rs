//! Corrects redundant `sufficient enough` to either `sufficient` or `enough`.

use super::super::word_choice_support::{case_like, token_gap_is_whitespace, tokenize};
use crate::{Issue, IssueKind};

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();

    for index in 0..tokens.len().saturating_sub(1) {
        if tokens.get(index).map(String::as_str) != Some("sufficient")
            || tokens.get(index + 1).map(String::as_str) != Some("enough")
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
            kind: IssueKind::Redundancy,
            message: "Use `sufficient` or `enough` alone instead of redundant `sufficient enough`."
                .into(),
            suggestions: vec![case_like("sufficient", sample), case_like("enough", sample)],
        });
    }

    issues
}

#[cfg(test)]
mod tests {
    use super::check;
    use crate::IssueKind;

    fn apply(text: &str, issue: &crate::Issue, replacement: &str) -> String {
        format!(
            "{}{}{}",
            &text[..issue.start],
            replacement,
            &text[issue.end..]
        )
    }

    #[test]
    fn suggests_either_word_in_long_sentence() {
        let text = "Padium and Pone Sauce, got off with a small fine in time served, meaning the time they spent in jail awaiting trial was deemed sufficient enough by the judge.";
        let mut issues = check(text);
        assert_eq!(issues.len(), 1);
        let issue = issues.remove(0);

        assert_eq!(issue.kind, IssueKind::Redundancy);
        assert_eq!(
            issue.message,
            "Use `sufficient` or `enough` alone instead of redundant `sufficient enough`."
        );
        assert_eq!(issue.suggestions, ["sufficient", "enough"]);
        assert_eq!(
            apply(text, &issue, &issue.suggestions[0]),
            "Padium and Pone Sauce, got off with a small fine in time served, meaning the time they spent in jail awaiting trial was deemed sufficient by the judge."
        );
    }

    #[test]
    fn can_replace_phrase_with_enough() {
        let text = "Cannot locate handler error message is not sufficient enough";
        let mut issues = check(text);
        assert_eq!(issues.len(), 1);
        let issue = issues.remove(0);

        assert_eq!(issue.suggestions, ["sufficient", "enough"]);
        assert_eq!(
            apply(text, &issue, &issue.suggestions[1]),
            "Cannot locate handler error message is not enough"
        );
    }
}
