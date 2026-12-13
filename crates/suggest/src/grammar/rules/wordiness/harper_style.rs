//! Additional clarity and style checks inspired by Harper's wordiness group.

use super::super::word_choice_support::{case_like, token_gap_is_whitespace, tokenize};
use crate::{Issue, IssueKind};

const POSSESSIVES: &[&str] = &["my", "your", "his", "her", "its", "our", "their"];
const ORDINAL_ADJECTIVES: &[&str] = &[
    "first", "second", "third", "fourth", "fifth", "last", "final", "former", "latter", "next",
    "previous", "other", "entire", "whole",
];
const PART_NOUNS: &[&str] = &[
    "column", "draft", "edition", "half", "line", "part", "point", "portion", "row", "section",
    "segment", "verse", "year",
];
const EVER_WORDS: &[&str] = &["whatever", "whenever", "wherever", "whichever", "whoever"];
const SUBJECT_PRONOUNS: &[&str] = &["i", "you", "he", "she", "it", "we", "they"];
const PRONOUN_CONTRACTIONS: &[&str] = &[
    "i've", "we've", "you've", "he's", "she's", "it's", "they've",
];
const RELATIVE_PRONOUNS: &[&str] = &["which", "who", "whom"];
const PERCEPTION_VERBS: &[&str] = &[
    "appear", "appears", "feel", "feels", "look", "looks", "seem", "seems", "smell", "smells",
    "sound", "sounds", "taste", "tastes",
];
const ADJECTIVES: &[&str] = &[
    "adorable",
    "awesome",
    "bad",
    "beautiful",
    "big",
    "boring",
    "bright",
    "calm",
    "cheap",
    "clean",
    "clear",
    "cold",
    "complicated",
    "confusing",
    "cool",
    "cute",
    "dark",
    "delicious",
    "different",
    "dirty",
    "easy",
    "elegant",
    "excellent",
    "expensive",
    "familiar",
    "fast",
    "fine",
    "fresh",
    "funny",
    "good",
    "great",
    "handsome",
    "hard",
    "healthy",
    "heavy",
    "helpful",
    "hot",
    "important",
    "interesting",
    "loud",
    "lovely",
    "lumpy",
    "messy",
    "modern",
    "natural",
    "necessary",
    "nice",
    "normal",
    "old",
    "ordinary",
    "perfect",
    "pleasant",
    "popular",
    "pretty",
    "quiet",
    "rare",
    "ready",
    "real",
    "rough",
    "safe",
    "shabby",
    "sharp",
    "simple",
    "small",
    "soft",
    "strange",
    "strong",
    "successful",
    "sweet",
    "terrible",
    "tired",
    "unpleasant",
    "useful",
    "valuable",
    "warm",
    "weak",
    "weird",
    "wonderful",
    "yucky",
];
const HEDGES: &[(&[&str], &str)] = &[
    (
        &["i", "would", "argue", "that"],
        "This phrase hedges the statement; consider stating the point directly.",
    ),
    (
        &["so", "to", "speak"],
        "This phrase may weaken the statement; consider whether it adds meaning.",
    ),
    (
        &["to", "a", "certain", "degree"],
        "This phrase hedges the statement; consider stating the point directly.",
    ),
];
const VIVID_REPLACEMENTS: &[(&str, &str)] = &[
    ("very good", "excellent"),
    ("very cold", "freezing"),
    ("really cold", "freezing"),
    ("extremely cold", "freezing"),
    ("very hungry", "starving"),
    ("really hungry", "starving"),
    ("extremely hungry", "starving"),
];

pub fn check(text: &str, narrative: bool) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();
    check_double_possessives(text, &spans, &tokens, &mut issues);
    check_ever_relatives(text, &spans, &tokens, &mut issues);
    check_perception_like(text, &spans, &tokens, &mut issues);
    check_widely(text, &spans, &tokens, &mut issues);
    if narrative {
        check_hedging(text, &spans, &tokens, &mut issues);
        check_fillers(text, &spans, &tokens, &mut issues);
        check_vivid_phrases(text, &spans, &tokens, &mut issues);
    }
    issues
}

fn check_double_possessives(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    issues: &mut Vec<Issue>,
) {
    for index in 0..tokens.len().saturating_sub(5) {
        let possessive = tokens[index].as_str();
        if !POSSESSIVES.contains(&possessive)
            || !ORDINAL_ADJECTIVES.contains(&tokens[index + 1].as_str())
            || !PART_NOUNS.contains(&tokens[index + 2].as_str())
            || tokens[index + 3] != "of"
            || tokens[index + 4] != possessive
            || !(index..index + 4).all(|left| token_gap_is_whitespace(text, spans, left, left + 1))
        {
            continue;
        }
        let Some((start, end)) = spans.get(index).copied() else {
            continue;
        };
        let Some(sample) = text.get(start..end) else {
            continue;
        };
        issues.push(Issue {
            start,
            end,
            kind: IssueKind::Redundancy,
            message: "Avoid the repeated possessive; use `the` before the ordinal adjective."
                .into(),
            suggestions: vec![case_like("the", sample)],
        });
    }
}

fn check_ever_relatives(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    issues: &mut Vec<Issue>,
) {
    for index in 0..tokens.len().saturating_sub(1) {
        if !EVER_WORDS.contains(&tokens[index].as_str())
            || !token_gap_is_whitespace(text, spans, index, index + 1)
        {
            continue;
        }
        let relative_index = index + 1;
        let following = tokens
            .get(relative_index + 1)
            .map(String::as_str)
            .unwrap_or("");
        if tokens[relative_index] == "that"
            && (SUBJECT_PRONOUNS.contains(&following) || PRONOUN_CONTRACTIONS.contains(&following))
            && token_gap_is_whitespace(text, spans, relative_index, relative_index + 1)
        {
            let start = spans[relative_index].0;
            let end = spans[relative_index + 1].0;
            issues.push(Issue {
                start,
                end,
                kind: IssueKind::Redundancy,
                message: "The relative pronoun is not needed after this word.".into(),
                suggestions: vec![String::new()],
            });
        } else if RELATIVE_PRONOUNS.contains(&tokens[relative_index].as_str()) {
            let Some((word_start, word_end)) = spans.get(relative_index).copied() else {
                continue;
            };
            let (start, end) = if let Some((next_start, _)) = spans.get(relative_index + 1).copied()
                && token_gap_is_whitespace(text, spans, relative_index, relative_index + 1)
            {
                (word_start, next_start)
            } else if let Some((_, previous_end)) = relative_index
                .checked_sub(1)
                .and_then(|i| spans.get(i))
                .copied()
            {
                (previous_end, word_end)
            } else {
                (word_start, word_end)
            };
            issues.push(Issue {
                start,
                end,
                kind: IssueKind::Redundancy,
                message: "The relative pronoun is not needed after this word.".into(),
                suggestions: vec![String::new()],
            });
        }
    }
}

fn check_perception_like(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    issues: &mut Vec<Issue>,
) {
    for index in 0..tokens.len().saturating_sub(2) {
        if !PERCEPTION_VERBS.contains(&tokens[index].as_str())
            || tokens[index + 1] != "like"
            || !ADJECTIVES.contains(&tokens[index + 2].as_str())
            || !token_gap_is_whitespace(text, spans, index, index + 1)
            || !token_gap_is_whitespace(text, spans, index + 1, index + 2)
        {
            continue;
        }
        issues.push(Issue {
            start: spans[index + 1].0,
            end: spans[index + 2].0,
            kind: IssueKind::Redundancy,
            message: "Verbs of perception can be followed directly by an adjective.".into(),
            suggestions: vec![String::new()],
        });
    }
}

fn check_widely(text: &str, spans: &[(usize, usize)], tokens: &[String], issues: &mut Vec<Issue>) {
    for index in 0..tokens.len().saturating_sub(1) {
        if tokens[index] != "wide"
            || !matches!(
                tokens[index + 1].as_str(),
                "accepted" | "acceptable" | "used"
            )
            || !token_gap_is_whitespace(text, spans, index, index + 1)
        {
            continue;
        }
        let (Some((start, end)), Some(_)) = (spans.get(index).copied(), spans.get(index + 1))
        else {
            continue;
        };
        let Some(sample) = text.get(start..end) else {
            continue;
        };
        issues.push(Issue {
            start,
            end,
            kind: IssueKind::Grammar,
            message: "Use the adverb `widely` in this context.".into(),
            suggestions: vec![case_like("widely", sample)],
        });
    }
}

fn check_hedging(text: &str, spans: &[(usize, usize)], tokens: &[String], issues: &mut Vec<Issue>) {
    for (pattern, message) in HEDGES {
        for start_index in 0..tokens.len() {
            let end_index = start_index + pattern.len().saturating_sub(1);
            if end_index >= tokens.len()
                || !pattern.iter().enumerate().all(|(offset, word)| {
                    let index = start_index + offset;
                    tokens.get(index).map(String::as_str) == Some(*word)
                        && (offset == 0 || token_gap_is_whitespace(text, spans, index - 1, index))
                })
            {
                continue;
            }
            issues.push(Issue {
                start: spans[start_index].0,
                end: spans[end_index].1,
                kind: IssueKind::Style,
                message: (*message).into(),
                suggestions: Vec::new(),
            });
        }
    }
}

fn check_fillers(text: &str, spans: &[(usize, usize)], tokens: &[String], issues: &mut Vec<Issue>) {
    for (index, token) in tokens.iter().enumerate() {
        if !matches!(token.as_str(), "uh" | "um") {
            continue;
        }
        let Some((word_start, word_end)) = spans.get(index).copied() else {
            continue;
        };
        let (start, end) = if let Some((next_start, _)) = spans.get(index + 1).copied() {
            let gap = text.get(word_end..next_start).unwrap_or("");
            if gap
                .chars()
                .any(|character| matches!(character, '.' | '!' | '?'))
            {
                continue;
            }
            (word_start, next_start)
        } else if let Some((_, previous_end)) =
            index.checked_sub(1).and_then(|i| spans.get(i)).copied()
        {
            (previous_end, word_end)
        } else {
            let trailing_punctuation = text
                .get(word_end..)
                .unwrap_or("")
                .char_indices()
                .take_while(|(_, character)| ",.!?;:".contains(*character))
                .map(|(offset, character)| word_end + offset + character.len_utf8())
                .last()
                .unwrap_or(word_end);
            (word_start, trailing_punctuation)
        };
        issues.push(Issue {
            start,
            end,
            kind: IssueKind::Style,
            message: "Consider removing this filler word.".into(),
            suggestions: vec![String::new()],
        });
    }
}

fn check_vivid_phrases(
    text: &str,
    spans: &[(usize, usize)],
    tokens: &[String],
    issues: &mut Vec<Issue>,
) {
    for (source, replacement) in VIVID_REPLACEMENTS {
        let pattern: Vec<_> = source.split_whitespace().collect();
        for start_index in 0..tokens.len() {
            let end_index = start_index + pattern.len().saturating_sub(1);
            if end_index >= tokens.len()
                || !pattern.iter().enumerate().all(|(offset, word)| {
                    let index = start_index + offset;
                    tokens.get(index).map(String::as_str) == Some(*word)
                        && (offset == 0 || token_gap_is_whitespace(text, spans, index - 1, index))
                })
                || (*source == "very good"
                    && tokens.get(end_index + 1).map(String::as_str) == Some("morning"))
            {
                continue;
            }
            let start = spans[start_index].0;
            let end = spans[end_index].1;
            let Some(sample) = text.get(start..end) else {
                continue;
            };
            issues.push(Issue {
                start,
                end,
                kind: IssueKind::Style,
                message: format!("Consider the more concise word `{replacement}`."),
                suggestions: vec![case_like(replacement, sample)],
            });
        }
    }
}
