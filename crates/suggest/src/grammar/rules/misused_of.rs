use super::word_choice_support::{token_gap_is_whitespace, word_choice_issue};
use crate::{Issue, words};

fn check_misused_of(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    issues: &mut Vec<Issue>,
) {
    for (index, (start, end)) in spans.iter().enumerate() {
        let word = tokens.get(index).map(String::as_str).unwrap_or("");
        if word != "of" || index == 0 || !token_gap_is_whitespace(text, spans, index - 1, index) {
            continue;
        }
        let previous = tokens.get(index - 1).map(String::as_str).unwrap_or("");
        if matches!(
            previous,
            "could" | "might" | "must" | "ought" | "should" | "would"
        ) {
            let Some(sample) = text.get(*start..*end) else {
                continue;
            };
            issues.push(word_choice_issue(
                *start,
                *end,
                sample,
                "have",
                "Use the auxiliary verb \"have\" here",
            ));
        }
    }
}

pub fn check(text: &str) -> Vec<Issue> {
    let spans = words(text);
    let tokens: Vec<String> = spans
        .iter()
        .filter_map(|(start, end)| text.get(*start..*end).map(str::to_lowercase))
        .collect();
    let mut issues = Vec::new();
    check_misused_of(text, &spans, &tokens, &mut issues);
    issues
}
