//! Redundant modifier sequences adapted from Harper's style rules.

use super::super::word_choice_support::{case_like, token_gap_is_whitespace, tokenize};
use crate::{Issue, IssueKind};

const FREQUENCY_ADVERBS: &[&str] = &[
    "always",
    "frequently",
    "generally",
    "never",
    "normally",
    "occasionally",
    "often",
    "rarely",
    "regularly",
    "seldom",
    "sometimes",
    "usually",
];
const REFLEXIVE_PRONOUNS: &[&str] = &[
    "herself",
    "himself",
    "itself",
    "myself",
    "oneself",
    "ourselves",
    "themself",
    "themselves",
    "yourself",
    "yourselves",
];
const REDUNDANT_SELF_VERBS: &[&str] = &[
    "censor",
    "censored",
    "censors",
    "censoring",
    "correct",
    "corrected",
    "correcting",
    "corrects",
    "defend",
    "defended",
    "defending",
    "defends",
    "describe",
    "described",
    "describes",
    "describing",
    "diagnose",
    "diagnosed",
    "diagnoses",
    "diagnosing",
    "govern",
    "governed",
    "governing",
    "governs",
    "harm",
    "harmed",
    "harming",
    "harms",
    "identify",
    "identified",
    "identifies",
    "identifying",
    "medicate",
    "medicated",
    "medicates",
    "medicating",
    "regulate",
    "regulated",
    "regulates",
    "regulating",
    "right",
    "righted",
    "righting",
    "rights",
    "sabotage",
    "sabotaged",
    "sabotages",
    "sabotaging",
    "teach",
    "taught",
    "teaches",
    "teaching",
    "host",
    "hosted",
    "hosting",
    "hosts",
];
const PROGRESSIVE_ADJECTIVES: &[&str] = &[
    "available",
    "accessible",
    "accurate",
    "comprehensive",
    "common",
    "complex",
    "difficult",
    "efficient",
    "effective",
    "expensive",
    "frequent",
    "important",
    "likely",
    "popular",
    "prevalent",
    "rare",
    "severe",
    "useful",
];
const FIRST_IMPLYING_VERBS: &[&str] = &[
    "coined",
    "discovered",
    "founded",
    "introduced",
    "invented",
    "originated",
    "released",
];
const ABSOLUTE_QUALIFIERS: &[&str] = &["fairly", "pretty", "quite", "rather", "somewhat", "very"];

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    check_almost_nearly(text, &spans, &tokens, &mut issues);
    check_additive_adverbs(text, &spans, &tokens, &mut issues);
    check_frequency_adverbs(text, &spans, &tokens, &mut issues);
    check_progressive_comparatives(text, &spans, &tokens, &mut issues);
    check_firsts(text, &spans, &tokens, &mut issues);
    check_unique_qualifiers(text, &spans, &tokens, &mut issues);
    check_redundant_self(text, &spans, &tokens, &mut issues);
    issues
}

fn check_almost_nearly(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    issues: &mut Vec<Issue>,
) {
    for index in 0..tokens.len().saturating_sub(1) {
        let pair = (tokens[index].as_str(), tokens[index + 1].as_str());
        if !matches!(pair, ("almost", "nearly") | ("nearly", "almost"))
            || !token_gap_is_whitespace(text, spans, index, index + 1)
        {
            continue;
        }
        push_issue(
            text,
            spans,
            index,
            index + 1,
            &["almost", "nearly"],
            "Use just one of `almost` or `nearly`.",
            issues,
        );
    }
}

fn check_additive_adverbs(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    issues: &mut Vec<Issue>,
) {
    let mut index = 0;
    while index < tokens.len() {
        let Some((first_value, first_end_index)) = additive_unit(text, spans, tokens, index) else {
            index += 1;
            continue;
        };
        let Some((second_value, second_end_index)) =
            additive_unit(text, spans, tokens, first_end_index + 1)
        else {
            index = first_end_index + 1;
            continue;
        };
        if !token_gap_is_whitespace(text, spans, first_end_index, first_end_index + 1)
            || first_value == second_value
            || (first_value == "also" && second_value == "too")
        {
            index = first_end_index + 1;
            continue;
        }

        let mut choices = vec![first_value, second_value];
        let mut last_end = second_end_index;
        while let Some((value, unit_end)) = additive_unit(text, spans, tokens, last_end + 1) {
            if !token_gap_is_whitespace(text, spans, last_end, last_end + 1) {
                break;
            }
            last_end = unit_end;
            if !choices.contains(&value) {
                choices.push(value);
            }
        }

        let is_as_well_as = tokens.get(last_end + 1).map(String::as_str) == Some("as")
            && choices.last() == Some(&"as well");
        if choices.len() > 1 && !is_as_well_as {
            push_issue(
                text,
                spans,
                index,
                last_end,
                &choices,
                "Use just one of these additive expressions.",
                issues,
            );
        }
        index = last_end + 1;
    }
}

fn additive_unit<'a>(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &'a [String],
    index: usize,
) -> Option<(&'a str, usize)> {
    match tokens.get(index).map(String::as_str)? {
        "also" | "too" => Some((tokens[index].as_str(), index)),
        "as" if tokens.get(index + 1).map(String::as_str) == Some("well")
            && token_gap_is_whitespace(text, spans, index, index + 1) =>
        {
            Some(("as well", index + 1))
        }
        _ => None,
    }
}

fn check_frequency_adverbs(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    issues: &mut Vec<Issue>,
) {
    for index in 0..tokens.len().saturating_sub(1) {
        let first = tokens[index].as_str();
        let second = tokens[index + 1].as_str();
        if !FREQUENCY_ADVERBS.contains(&first)
            || !FREQUENCY_ADVERBS.contains(&second)
            || first == second
        {
            continue;
        }
        let gap = text.get(spans[index].1..spans[index + 1].0).unwrap_or("");
        let gap_without_comma = gap.replace(',', "");
        if gap_without_comma.is_empty()
            || !gap_without_comma.chars().all(char::is_whitespace)
            || gap.matches(',').count() > 1
        {
            continue;
        }
        push_issue(
            text,
            spans,
            index,
            index + 1,
            &[first, second],
            "These adjacent frequency adverbs may be redundant or contradictory. Keep the one you mean.",
            issues,
        );
    }
}

fn check_progressive_comparatives(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    issues: &mut Vec<Issue>,
) {
    for index in 0..tokens.len().saturating_sub(2) {
        let direction = match tokens[index + 1].as_str() {
            "more" => "more",
            "less" => "less",
            _ => continue,
        };
        let adjective = tokens[index + 2].as_str();
        if tokens[index] != "increasingly"
            || !(PROGRESSIVE_ADJECTIVES.contains(&adjective)
                || adjective.ends_with("er")
                || adjective.ends_with("ier")
                || [
                    "able", "ible", "ive", "ous", "ful", "less", "al", "ic", "ent", "ant", "ary",
                    "ory", "ish",
                ]
                .iter()
                .any(|suffix| adjective.ends_with(suffix)))
            || !token_gap_is_whitespace(text, spans, index, index + 1)
            || !token_gap_is_whitespace(text, spans, index + 1, index + 2)
        {
            continue;
        }
        let replacement = if direction == "more" {
            "more and more"
        } else {
            "less and less"
        };
        push_issue(
            text,
            spans,
            index,
            index + 1,
            &[replacement],
            "This phrasing is redundant; use a direct comparative instead.",
            issues,
        );
    }
}

fn check_firsts(text: &str, spans: &[(usize, usize)], tokens: &[String], issues: &mut Vec<Issue>) {
    for index in 0..tokens.len().saturating_sub(1) {
        if tokens[index] != "first"
            || !FIRST_IMPLYING_VERBS.contains(&tokens[index + 1].as_str())
            || !token_gap_is_whitespace(text, spans, index, index + 1)
        {
            continue;
        }
        let replacement = tokens[index + 1].as_str();
        push_issue(
            text,
            spans,
            index,
            index + 1,
            &[replacement],
            "This verb already implies the event's first occurrence; consider removing `first`.",
            issues,
        );
    }

    for phrase_start in 1..tokens.len().saturating_sub(3) {
        let verb_index = phrase_start - 1;
        if !FIRST_IMPLYING_VERBS.contains(&tokens[verb_index].as_str())
            || tokens[phrase_start..=phrase_start + 2]
                .iter()
                .map(String::as_str)
                .ne(["for", "the", "first"])
            || tokens.get(phrase_start + 3).map(String::as_str) != Some("time")
            || !(phrase_start..=phrase_start + 3)
                .all(|right| token_gap_is_whitespace(text, spans, right - 1, right))
        {
            continue;
        }
        let Some((_, phrase_start_byte)) = spans.get(verb_index) else {
            continue;
        };
        let Some((_, byte_end)) = spans.get(phrase_start + 3) else {
            continue;
        };
        issues.push(Issue {
            start: *phrase_start_byte,
            end: *byte_end,
            kind: IssueKind::Redundancy,
            message: "This verb already implies the event's first occurrence; consider removing `for the first time`.".into(),
            suggestions: vec![String::new()],
        });
    }
}

fn check_unique_qualifiers(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    issues: &mut Vec<Issue>,
) {
    for index in 0..tokens.len().saturating_sub(1) {
        if !ABSOLUTE_QUALIFIERS.contains(&tokens[index].as_str())
            || tokens[index + 1] != "unique"
            || !token_gap_is_whitespace(text, spans, index, index + 1)
        {
            continue;
        }
        push_issue(
            text,
            spans,
            index,
            index + 1,
            &["unique", "special", "rare", "unusual"],
            "`Unique` is absolute; consider using it alone or choosing a more precise adjective.",
            issues,
        );
    }
}

fn check_redundant_self(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    issues: &mut Vec<Issue>,
) {
    for index in 0..tokens.len().saturating_sub(1) {
        let verb = tokens[index]
            .strip_prefix("self-")
            .or_else(|| tokens[index].strip_prefix("self"));
        let Some(verb) = verb.filter(|verb| REDUNDANT_SELF_VERBS.contains(verb)) else {
            continue;
        };
        let mut reflexive_index = index + 1;
        let mut is_transitive = false;
        if verb == "host"
            && tokens
                .get(index + 1)
                .is_some_and(|word| matches!(word.as_str(), "it" | "them" | "one"))
        {
            reflexive_index += 1;
            is_transitive = true;
        } else if token_gap_is_whitespace(text, spans, index, index + 1)
            && tokens.get(index + 1).map(String::as_str) == Some("to")
        {
            reflexive_index += 1;
        }
        if !REFLEXIVE_PRONOUNS.contains(
            &tokens
                .get(reflexive_index)
                .map(String::as_str)
                .unwrap_or(""),
        ) || !(index..reflexive_index)
            .all(|right| token_gap_is_whitespace(text, spans, right, right + 1))
        {
            continue;
        }
        let (Some((start, _)), Some((_, end))) = (spans.get(index), spans.get(reflexive_index))
        else {
            continue;
        };
        let Some(sample) = text.get(*start..*end) else {
            continue;
        };
        let prefix = verb;
        let remove_reflexive = if is_transitive {
            tokens[index..reflexive_index]
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(" ")
        } else {
            tokens[index].clone()
        };
        let keep_reflexive = if is_transitive {
            format!("{prefix} {} {}", tokens[index + 1], tokens[reflexive_index])
        } else {
            format!("{prefix} {}", tokens[reflexive_index])
        };
        let suggestions = if remove_reflexive == keep_reflexive {
            vec![case_like(&keep_reflexive, sample)]
        } else {
            vec![
                case_like(&keep_reflexive, sample),
                case_like(&remove_reflexive, sample),
            ]
        };
        issues.push(Issue {
            start: *start,
            end: *end,
            kind: IssueKind::Redundancy,
            message: "Avoid using `self` twice in this phrase.".into(),
            suggestions,
        });
    }
}

fn push_issue(
    text: &str,
    spans: &[(usize, usize)],
    start_index: usize,
    end_index: usize,
    replacements: &[&str],
    message: &str,
    issues: &mut Vec<Issue>,
) {
    let (Some((start, _)), Some((_, end))) = (spans.get(start_index), spans.get(end_index)) else {
        return;
    };
    let Some(sample) = text.get(*start..*end) else {
        return;
    };
    issues.push(Issue {
        start: *start,
        end: *end,
        kind: IssueKind::Redundancy,
        message: message.into(),
        suggestions: replacements
            .iter()
            .map(|replacement| case_like(replacement, sample))
            .collect(),
    });
}
