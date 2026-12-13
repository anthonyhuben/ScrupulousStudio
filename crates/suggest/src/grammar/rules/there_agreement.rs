use super::screenplay_nouns::is_singular_noun;
use super::word_choice_support::{token_gap_is_whitespace, word_choice_issue};
use crate::{Issue, words};

pub(super) fn check_there_agreement(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    issues: &mut Vec<Issue>,
) {
    for index in 0..tokens.len() {
        let token = tokens.get(index).map(String::as_str).unwrap_or("");
        let next = tokens.get(index + 1).map(String::as_str).unwrap_or("");
        let noun_index = index + 2;
        let noun = tokens.get(noun_index).map(String::as_str).unwrap_or("");

        if token == "there's" {
            if token_gap_is_whitespace(text, spans, index, index + 1)
                && plurality_of(next) == Some(true)
            {
                let Some((start, end)) = spans.get(index).copied() else {
                    continue;
                };
                let Some(sample) = text.get(start..end) else {
                    continue;
                };
                issues.push(word_choice_issue(
                    start,
                    end,
                    sample,
                    "there are",
                    "Use a plural verb with a plural subject",
                ));
            }
            continue;
        }

        let (verb_index, plurality) = if token == "there" {
            if !token_gap_is_whitespace(text, spans, index, index + 1)
                || !token_gap_is_whitespace(text, spans, index + 1, index + 2)
            {
                continue;
            }
            (index + 1, plurality_of(noun))
        } else if matches!(token, "is" | "are" | "was" | "were") && next == "there" {
            if !token_gap_is_whitespace(text, spans, index, index + 1)
                || !token_gap_is_whitespace(text, spans, index + 1, index + 2)
            {
                continue;
            }
            (index, plurality_of(noun))
        } else {
            continue;
        };
        let verb = tokens.get(verb_index).map(String::as_str).unwrap_or("");
        let replacement = match (verb, plurality) {
            ("is", Some(true)) => Some("are"),
            ("was", Some(true)) => Some("were"),
            ("are", Some(false)) => Some("is"),
            ("were", Some(false)) => Some("was"),
            _ => None,
        };
        if let Some(replacement) = replacement {
            let Some((start, end)) = spans.get(verb_index).copied() else {
                continue;
            };
            let Some(sample) = text.get(start..end) else {
                continue;
            };
            issues.push(word_choice_issue(
                start,
                end,
                sample,
                replacement,
                "Check agreement with the subject after \"there\"",
            ));
        }
    }
}

fn plurality_of(word: &str) -> Option<bool> {
    if word.is_empty() {
        return None;
    }
    if matches!(
        word,
        "two"
            | "three"
            | "four"
            | "five"
            | "six"
            | "seven"
            | "eight"
            | "nine"
            | "ten"
            | "many"
            | "several"
            | "few"
            | "both"
            | "people"
            | "children"
            | "men"
            | "women"
            | "feet"
            | "teeth"
            | "mice"
            | "geese"
            | "police"
    ) || word.chars().all(char::is_numeric)
    {
        return Some(true);
    }
    if matches!(
        word,
        "a" | "an" | "this" | "that" | "one" | "each" | "every"
    ) || matches!(
        word,
        "news"
            | "series"
            | "species"
            | "business"
            | "glass"
            | "class"
            | "address"
            | "dress"
            | "grass"
            | "analysis"
    ) {
        return Some(false);
    }
    if is_singular_noun(word) {
        return Some(false);
    }
    word.ends_with('s').then_some(true)
}

pub fn check(text: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    check_there_agreement(
        text,
        &words(text),
        &words(text)
            .iter()
            .filter_map(|(start, end)| text.get(*start..*end).map(str::to_lowercase))
            .collect::<Vec<_>>(),
        &mut issues,
    );
    issues
}
