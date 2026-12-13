use crate::{Issue, IssueKind};

fn check_extra_spaces(text: &str, issues: &mut Vec<Issue>) {
    for (start, _) in text.match_indices("  ") {
        if start > 0
            && text
                .get(..start)
                .is_some_and(|prefix| prefix.ends_with(' '))
        {
            continue;
        }
        let mut end = start;
        while text
            .get(end..)
            .is_some_and(|remaining| remaining.starts_with(' '))
        {
            end += 1;
        }
        issues.push(Issue {
            start,
            end,
            kind: IssueKind::Grammar,
            message: "Extra space".into(),
            suggestions: vec![" ".into()],
        });
    }
}

pub fn check(text: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    check_extra_spaces(text, &mut issues);
    issues
}
