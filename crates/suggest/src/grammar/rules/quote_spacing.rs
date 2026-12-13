use crate::{Issue, IssueKind};

fn check_quote_spacing(text: &str, issues: &mut Vec<Issue>) {
    let mut next_straight_is_opening = true;
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (index, (start, quote)) in chars.iter().copied().enumerate() {
        if !matches!(quote, '"' | '“' | '”') {
            continue;
        }
        let end = start + quote.len_utf8();
        let opening = match quote {
            '“' => true,
            '”' => false,
            _ => {
                let opening = next_straight_is_opening;
                next_straight_is_opening = !next_straight_is_opening;
                opening
            }
        };
        let previous = index.checked_sub(1).and_then(|i| chars.get(i)).map(|v| v.1);
        let next = chars.get(index + 1).map(|v| v.1);
        if opening
            && previous
                .is_some_and(|c| !c.is_whitespace() && !matches!(c, '(' | '[' | '{' | '—' | '–'))
            && next.is_some_and(char::is_alphanumeric)
        {
            issues.push(Issue {
                start,
                end,
                kind: IssueKind::Grammar,
                message: "Add a space before the opening quotation mark".into(),
                suggestions: vec![format!(" {quote}")],
            });
        } else if !opening
            && next.is_some_and(char::is_alphanumeric)
            && previous.is_some_and(char::is_alphanumeric)
        {
            issues.push(Issue {
                start,
                end,
                kind: IssueKind::Grammar,
                message: "Add a space after the closing quotation mark".into(),
                suggestions: vec![format!("{quote} ")],
            });
        }
    }
}

pub fn check(text: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    check_quote_spacing(text, &mut issues);
    issues
}
