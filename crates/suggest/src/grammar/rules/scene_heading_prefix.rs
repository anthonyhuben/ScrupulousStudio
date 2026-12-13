use crate::{Issue, IssueKind};

fn check_scene_heading_prefix(text: &str, issues: &mut Vec<Issue>) {
    let leading = text.len() - text.trim_start().len();
    let heading = text.get(leading..).unwrap_or("");
    let heading_upper = heading.to_ascii_uppercase();
    for prefix in ["INT", "EXT"] {
        if !heading_upper.starts_with(prefix) {
            continue;
        }
        let next = heading_upper.as_bytes().get(prefix.len()).copied();
        if !matches!(
            next,
            None | Some(b'.') | Some(b' ') | Some(b'\t') | Some(b'/') | Some(b'-')
        ) {
            continue;
        }
        if heading_upper.as_bytes().get(prefix.len()) == Some(&b'.') {
            continue;
        }
        if heading.get(..prefix.len()).is_none() {
            continue;
        }
        issues.push(Issue {
            start: leading,
            end: leading + prefix.len(),
            kind: IssueKind::Formatting,
            message: "Scene headings use a period after INT or EXT".into(),
            suggestions: vec![format!("{prefix}.")],
        });
        return;
    }
}

pub fn check(text: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    check_scene_heading_prefix(text, &mut issues);
    issues
}
