use super::word_choice_support::*;
use crate::{Issue, IssueKind, words};

fn check_wrong_apostrophe(text: &str, spans: &[(usize, usize)], issues: &mut Vec<Issue>) {
    let contraction_endings = ["d", "ll", "m", "re", "s", "t", "ve"];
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
        let right_lower = right.to_lowercase();
        if !matches!(gap, ";" | "´" | "`" | "｀")
            || !contraction_endings.contains(&right_lower.as_str())
            || left.is_empty()
            || !left.chars().all(char::is_alphabetic)
        {
            continue;
        }
        let mut replacement = format!("{left}'{}", right.to_lowercase());
        let sample = format!("{left}{right}");
        if sample.chars().all(char::is_uppercase) {
            replacement = replacement.to_uppercase();
        }
        issues.push(Issue {
            start: *left_start,
            end: *right_end,
            kind: IssueKind::Grammar,
            message: "Use an apostrophe in this contraction or possessive".into(),
            suggestions: vec![replacement],
        });
    }
}

fn check_unapostrophized_contractions(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    issues: &mut Vec<Issue>,
) {
    const FIXES: &[(&str, &str)] = &[
        ("arent", "aren't"),
        ("couldnt", "couldn't"),
        ("didnt", "didn't"),
        ("doesnt", "doesn't"),
        ("dont", "don't"),
        ("hadnt", "hadn't"),
        ("hasnt", "hasn't"),
        ("havent", "haven't"),
        ("isnt", "isn't"),
        ("mustnt", "mustn't"),
        ("shouldnt", "shouldn't"),
        ("wasnt", "wasn't"),
        ("werent", "weren't"),
        ("wont", "won't"),
        ("wouldnt", "wouldn't"),
    ];
    for (index, (start, end)) in spans.iter().enumerate() {
        let word = tokens.get(index).map(String::as_str).unwrap_or("");
        let Some((_, replacement)) = FIXES.iter().copied().find(|(source, _)| *source == word)
        else {
            continue;
        };
        let Some(sample) = text.get(*start..*end) else {
            continue;
        };
        issues.push(word_choice_issue(
            *start,
            *end,
            sample,
            replacement,
            "Contractions need an apostrophe",
        ));
    }
    // "lets" is a real verb, so keep its apostrophe correction context-sensitive.
    for (index, (start, end)) in spans.iter().enumerate() {
        if tokens.get(index).map(String::as_str) != Some("lets") {
            continue;
        }
        let next = tokens.get(index + 1).map(String::as_str).unwrap_or("");
        let previous = index
            .checked_sub(1)
            .and_then(|i| tokens.get(i))
            .map(String::as_str)
            .unwrap_or("");
        let clause_start = index == 0
            || !token_gap_is_whitespace(text, spans, index - 1, index)
            || matches!(
                previous,
                "so" | "then" | "and" | "now" | "well" | "okay" | "please"
            );
        if !token_gap_is_whitespace(text, spans, index, index + 1)
            || !clause_start
            || !(is_base_verb(next) || matches!(next, "not" | "try" | "take" | "talk"))
        {
            continue;
        }
        let Some(sample) = text.get(*start..*end) else {
            continue;
        };
        issues.push(word_choice_issue(
            *start,
            *end,
            sample,
            "let's",
            "Use \"let's\" to suggest an action",
        ));
    }
}

pub fn check(text: &str) -> Vec<Issue> {
    let spans = words(text);
    let tokens: Vec<String> = spans
        .iter()
        .filter_map(|(start, end)| text.get(*start..*end).map(str::to_lowercase))
        .collect();
    let mut issues = Vec::new();
    check_wrong_apostrophe(text, &spans, &mut issues);
    check_unapostrophized_contractions(text, &spans, &tokens, &mut issues);
    // Harper's `lets_confusion/let_us_redundancy.rs`: the verb meaning
    // “permits” has no apostrophe. A comma before “let's” starts a new clause.
    let t = RuleTokens::new(text);
    for index in 1..t.spans.len() {
        if t.word(index) != "let's" || !t.connected(index - 1, index + 1) {
            continue;
        }
        let previous = t.previous(index);
        let subject = matches!(previous, "he" | "she" | "it" | "that" | "who")
            || super::screenplay_nouns::is_singular_noun(previous)
            || !matches!(
                previous,
                "and" | "but" | "so" | "now" | "then" | "please" | "well" | "okay"
            ) && text[t.spans[index - 1].0..t.spans[index - 1].1]
                .chars()
                .next()
                .is_some_and(char::is_uppercase);
        if subject
            && matches!(
                t.word(index + 1),
                "me" | "us" | "him" | "her" | "them" | "you" | "it" | "go"
            )
        {
            issues.push(t.issue(
                index,
                index,
                &["lets"],
                "The verb meaning “permits” is “lets,” without an apostrophe.",
            ));
        }
    }
    issues
}
