//! Flags numeric phrases that combine the overlapping markers `over` and `plus`.

use super::super::word_choice_support::{case_like, tokenize};
use crate::{Issue, IssueKind};

const NUMBER_WORDS: &[&str] = &[
    "a",
    "an",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
    "twenty",
    "thirty",
    "forty",
    "fifty",
    "sixty",
    "seventy",
    "eighty",
    "ninety",
    "hundred",
    "thousand",
    "million",
    "billion",
    "trillion",
];
const SCALES: &[&str] = &["hundred", "thousand", "million", "billion", "trillion"];

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    for index in 0..tokens.len().saturating_sub(2) {
        if tokens[index] != "over" {
            continue;
        }
        let mut plus_index = index + 2;
        if !is_number(&tokens[index + 1]) {
            continue;
        }
        while tokens
            .get(plus_index)
            .is_some_and(|word| is_number(word) || SCALES.contains(&word.as_str()))
            && plus_index < index + 6
        {
            plus_index += 1;
        }
        if tokens.get(plus_index).map(String::as_str) != Some("plus")
            || !(index..plus_index).all(|offset| {
                spans.get(offset + 1).is_some_and(|_| {
                    text.get(spans[offset].1..spans[offset + 1].0)
                        .is_some_and(|gap| !gap.is_empty() && gap.chars().all(char::is_whitespace))
                })
            })
            || tokens.get(plus_index + 1).map(String::as_str) == Some("size")
        {
            continue;
        }

        let (Some((start, _)), Some((_, end))) = (spans.get(index), spans.get(plus_index)) else {
            continue;
        };
        let Some(sample) = text.get(*start..*end) else {
            continue;
        };
        let without_plus = text
            .get(*start..spans[plus_index].0)
            .unwrap_or("")
            .trim_end();
        let without_over = text.get(spans[index].1..*end).unwrap_or("").trim_start();
        issues.push(Issue {
            start: *start,
            end: *end,
            kind: IssueKind::Redundancy,
            message: "It's redundant to use both `over` and `plus` for the same number.".into(),
            suggestions: vec![
                case_like(without_plus, sample),
                case_like(without_over, sample),
            ],
        });
    }
    issues
}

fn is_number(token: &str) -> bool {
    token.chars().all(|character| character.is_ascii_digit()) || NUMBER_WORDS.contains(&token)
}
