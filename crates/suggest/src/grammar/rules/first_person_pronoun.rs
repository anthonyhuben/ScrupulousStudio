use super::word_choice_support::word_choice_issue;
use crate::{Issue, words};

fn check_first_person_pronoun(text: &str, issues: &mut Vec<Issue>) {
    let spans = words(text);
    for (index, (start, end)) in spans.iter().copied().enumerate() {
        if text.get(start..end) != Some("i") {
            continue;
        }
        let abbreviation = spans
            .get(index + 1)
            .and_then(|(next_start, next_end)| {
                Some((
                    text.get(end..*next_start)?,
                    text.get(*next_start..*next_end)?,
                ))
            })
            .is_some_and(|(gap, next)| gap == "." && matches!(next, "e" | "g"));
        if abbreviation {
            continue;
        }
        issues.push(word_choice_issue(
            start,
            end,
            "i",
            "I",
            "Capitalize the first-person pronoun",
        ));
    }
}

pub fn check(text: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    check_first_person_pronoun(text, &mut issues);
    issues
}
