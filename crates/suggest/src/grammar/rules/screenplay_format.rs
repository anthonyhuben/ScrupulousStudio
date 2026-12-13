use crate::grammar::ScreenplayContext;
use crate::{Issue, IssueKind};

fn is_uppercase_element(context: ScreenplayContext) -> bool {
    matches!(
        context,
        ScreenplayContext::SceneHeading
            | ScreenplayContext::CharacterCue
            | ScreenplayContext::Transition
            | ScreenplayContext::Shot
    )
}

fn check_uppercase_element(text: &str, context: ScreenplayContext, issues: &mut Vec<Issue>) {
    let trimmed = text.trim();
    if trimmed.is_empty() || !trimmed.chars().any(char::is_alphabetic) {
        return;
    }
    if trimmed.chars().any(char::is_lowercase) {
        let start = text.len() - text.trim_start().len();
        let end = text.trim_end().len();
        let label = match context {
            ScreenplayContext::SceneHeading => "Scene headings",
            ScreenplayContext::CharacterCue => "Character cues",
            ScreenplayContext::Transition => "Transitions",
            ScreenplayContext::Shot => "Shot headings",
            _ => "Screenplay elements",
        };
        issues.push(Issue {
            start,
            end,
            kind: IssueKind::Formatting,
            message: format!("{label} are usually written in uppercase"),
            suggestions: vec![trimmed.to_uppercase()],
        });
    }
}

pub fn check(text: &str, context: ScreenplayContext) -> Vec<Issue> {
    let mut issues = Vec::new();
    if is_uppercase_element(context) {
        check_uppercase_element(text, context, &mut issues);
    }
    issues
}
