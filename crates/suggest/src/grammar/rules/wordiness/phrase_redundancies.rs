//! Fixed phrase reductions adapted from Harper's Style and Redundancy rules.

use super::super::word_choice_support::{case_like, token_gap_is_whitespace, tokenize};
use crate::{Issue, IssueKind};

struct PhraseRule {
    source: &'static str,
    replacements: &'static [&'static str],
    message: &'static str,
}

const RULES: &[PhraseRule] = &[
    PhraseRule {
        source: "a couple of more",
        replacements: &["a couple more"],
        message: "The correct wording is `a couple more`, without `of`.",
    },
    PhraseRule {
        source: "an another",
        replacements: &["another"],
        message: "Use `another` on its own.",
    },
    PhraseRule {
        source: "a another",
        replacements: &["another"],
        message: "Use `another` on its own.",
    },
    PhraseRule {
        source: "another an",
        replacements: &["another"],
        message: "Use `another` on its own.",
    },
    PhraseRule {
        source: "as if though",
        replacements: &["as if", "as though"],
        message: "This should be `as if` or `as though`.",
    },
    PhraseRule {
        source: "and also",
        replacements: &["and"],
        message: "Consider using just `and`.",
    },
    PhraseRule {
        source: "all of the",
        replacements: &["all the"],
        message: "Consider simplifying `all of the` to `all the`.",
    },
    PhraseRule {
        source: "kinda of",
        replacements: &["kind of", "kinda"],
        message: "`Kinda` already means `kind of`, so `kinda of` is redundant.",
    },
    PhraseRule {
        source: "if iirc",
        replacements: &["iirc"],
        message: "`IIRC` already means `if I recall correctly`; remove the extra `if`.",
    },
    PhraseRule {
        source: "iirc correctly",
        replacements: &["iirc"],
        message: "`IIRC` already means `if I recall correctly`; remove the extra `correctly`.",
    },
    PhraseRule {
        source: "pretty decent",
        replacements: &["decent"],
        message: "`Pretty` is redundant when it modifies `decent`.",
    },
    PhraseRule {
        source: "more optimal",
        replacements: &["optimal"],
        message: "Avoid redundant degree modifiers; use the adjective on its own.",
    },
    PhraseRule {
        source: "most optimal",
        replacements: &["optimal"],
        message: "Avoid redundant degree modifiers; use the adjective on its own.",
    },
    PhraseRule {
        source: "more ideal",
        replacements: &["ideal"],
        message: "Avoid redundant degree modifiers; use the adjective on its own.",
    },
    PhraseRule {
        source: "most ideal",
        replacements: &["ideal"],
        message: "Avoid redundant degree modifiers; use the adjective on its own.",
    },
    PhraseRule {
        source: "whole entire",
        replacements: &["whole", "entire"],
        message: "Use either `whole` or `entire` to refer to the complete amount or extent.",
    },
    PhraseRule {
        source: "a whole entire",
        replacements: &["a whole", "an entire"],
        message: "Use either `whole` or `entire` to refer to the complete amount or extent.",
    },
    PhraseRule {
        source: "that that",
        replacements: &["that"],
        message: "Consider whether the second `that` adds meaning here.",
    },
    PhraseRule {
        source: "send an email to",
        replacements: &["email"],
        message: "Use the shorter verb form `email`.",
    },
    PhraseRule {
        source: "the all the",
        replacements: &["all the"],
        message: "Remove the redundant `the`.",
    },
    PhraseRule {
        source: "to towards",
        replacements: &["towards"],
        message: "Use `towards` without the preceding `to`.",
    },
    PhraseRule {
        source: "side tangent",
        replacements: &["tangent", "aside"],
        message: "The word `side` is redundant in this phrase.",
    },
    PhraseRule {
        source: "side tangents",
        replacements: &["tangents", "asides"],
        message: "The word `side` is redundant in this phrase.",
    },
    PhraseRule {
        source: "for free of charge",
        replacements: &["for free", "free of charge"],
        message: "Use either `for free` or `free of charge`.",
    },
    PhraseRule {
        source: "fatal outcome",
        replacements: &["death"],
        message: "Consider the more direct word `death`.",
    },
    PhraseRule {
        source: "truth to the fact",
        replacements: &["claim", "allegation", "idea", "rumor", "rumour", "story"],
        message: "A fact is something that is true. Consider a more precise noun.",
    },
    PhraseRule {
        source: "was comprised of",
        replacements: &["consisted of"],
        message: "Consider the clearer construction `consisted of`.",
    },
    PhraseRule {
        source: "fellow coworker",
        replacements: &["coworker", "fellow worker"],
        message: "Using `fellow` with a `co-` word is redundant.",
    },
    PhraseRule {
        source: "fellow coworkers",
        replacements: &["coworkers", "fellow workers"],
        message: "Using `fellow` with a `co-` word is redundant.",
    },
    PhraseRule {
        source: "fellow co-worker",
        replacements: &["co-worker", "fellow worker"],
        message: "Using `fellow` with a `co-` word is redundant.",
    },
    PhraseRule {
        source: "fellow co-workers",
        replacements: &["co-workers", "fellow workers"],
        message: "Using `fellow` with a `co-` word is redundant.",
    },
    PhraseRule {
        source: "fellow co worker",
        replacements: &["co worker", "fellow worker"],
        message: "Using `fellow` with a `co-` word is redundant.",
    },
    PhraseRule {
        source: "fellow co workers",
        replacements: &["co workers", "fellow workers"],
        message: "Using `fellow` with a `co-` word is redundant.",
    },
    PhraseRule {
        source: "way with which",
        replacements: &["way"],
        message: "Consider removing the redundant `with which`.",
    },
    PhraseRule {
        source: "at this point in time",
        replacements: &["now"],
        message: "Consider the shorter word `now`.",
    },
    PhraseRule {
        source: "due to the fact that",
        replacements: &["because"],
        message: "Consider the shorter conjunction `because`.",
    },
    PhraseRule {
        source: "in close proximity to",
        replacements: &["near"],
        message: "Consider the shorter preposition `near`.",
    },
    PhraseRule {
        source: "in order to",
        replacements: &["to"],
        message: "Consider removing the unnecessary `in order`.",
    },
    PhraseRule {
        source: "end result",
        replacements: &["result"],
        message: "`Result` already refers to an outcome; `end` is redundant here.",
    },
    PhraseRule {
        source: "past history",
        replacements: &["history"],
        message: "`History` already refers to the past.",
    },
    PhraseRule {
        source: "future plans",
        replacements: &["plans"],
        message: "Plans refer to the future, so `future` is usually redundant.",
    },
    PhraseRule {
        source: "unexpected surprise",
        replacements: &["surprise"],
        message: "A surprise is unexpected by definition.",
    },
    PhraseRule {
        source: "each and every",
        replacements: &["each", "every"],
        message: "Consider using just `each` or `every`.",
    },
    PhraseRule {
        source: "any and all",
        replacements: &["any", "all"],
        message: "Consider using just `any` or `all`.",
    },
    PhraseRule {
        source: "for the most part",
        replacements: &["mostly", "generally"],
        message: "Consider the shorter adverb `mostly` or `generally`.",
    },
    PhraseRule {
        source: "in the event that",
        replacements: &["if"],
        message: "Consider the shorter conjunction `if`.",
    },
    PhraseRule {
        source: "at the present time",
        replacements: &["now"],
        message: "Consider the shorter word `now`.",
    },
    PhraseRule {
        source: "at this moment in time",
        replacements: &["now"],
        message: "Consider the shorter word `now`.",
    },
    PhraseRule {
        source: "at the current time",
        replacements: &["now"],
        message: "Consider the shorter word `now`.",
    },
    PhraseRule {
        source: "in the near future",
        replacements: &["soon"],
        message: "Consider the shorter word `soon`.",
    },
    PhraseRule {
        source: "on a daily basis",
        replacements: &["daily"],
        message: "Consider the shorter adverb `daily`.",
    },
    PhraseRule {
        source: "on a weekly basis",
        replacements: &["weekly"],
        message: "Consider the shorter adverb `weekly`.",
    },
    PhraseRule {
        source: "on a monthly basis",
        replacements: &["monthly"],
        message: "Consider the shorter adverb `monthly`.",
    },
    PhraseRule {
        source: "on a yearly basis",
        replacements: &["yearly", "annually"],
        message: "Consider the shorter adverb `yearly` or `annually`.",
    },
    PhraseRule {
        source: "final outcome",
        replacements: &["outcome"],
        message: "`Outcome` already refers to the result, so `final` is usually redundant.",
    },
    PhraseRule {
        source: "advance planning",
        replacements: &["planning"],
        message: "Planning happens in advance, so `advance` is usually redundant.",
    },
    PhraseRule {
        source: "advance warning",
        replacements: &["warning"],
        message: "A warning is given in advance, so `advance` is usually redundant.",
    },
    PhraseRule {
        source: "basic fundamentals",
        replacements: &["fundamentals"],
        message: "Fundamentals are basic by definition.",
    },
    PhraseRule {
        source: "free gift",
        replacements: &["gift"],
        message: "A gift is free by definition.",
    },
    PhraseRule {
        source: "completely finished",
        replacements: &["finished"],
        message: "`Finished` already means completely done.",
    },
    PhraseRule {
        source: "absolutely essential",
        replacements: &["essential"],
        message: "`Essential` already expresses necessity.",
    },
    PhraseRule {
        source: "completely eliminate",
        replacements: &["eliminate"],
        message: "`Eliminate` already means remove completely.",
    },
    PhraseRule {
        source: "totally unique",
        replacements: &["unique"],
        message: "`Unique` is absolute; `totally` is redundant.",
    },
    PhraseRule {
        source: "past experience",
        replacements: &["experience"],
        message: "Experience refers to events that already happened, so `past` is usually redundant.",
    },
    PhraseRule {
        source: "personal opinion",
        replacements: &["opinion"],
        message: "An opinion is personal by definition.",
    },
];

const POSSESSIVES: &[&str] = &["my", "your", "his", "her", "its", "our", "their", "one's"];
const INFINITIVES_AFTER_EMAIL_TO: &[&str] = &[
    "appear",
    "ask",
    "be",
    "become",
    "check",
    "confirm",
    "consider",
    "create",
    "determine",
    "do",
    "ensure",
    "find",
    "get",
    "give",
    "help",
    "keep",
    "know",
    "learn",
    "locate",
    "make",
    "meet",
    "prepare",
    "provide",
    "read",
    "review",
    "run",
    "say",
    "see",
    "show",
    "start",
    "talk",
    "understand",
    "use",
    "verify",
    "write",
];
const FOLLOWERS_ALLOWING_FREE_OF_CHARGE: &[&str] =
    &["and", "but", "for", "or", "otherwise", "then", "yet"];

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();

    for rule in RULES {
        let pattern: Vec<_> = rule.source.split_whitespace().collect();
        for start in 0..tokens.len() {
            let end = start + pattern.len().saturating_sub(1);
            if end >= tokens.len()
                || !tokens_match(&tokens, &spans, text, start, &pattern)
                || (rule.source == "whole entire"
                    && start > 0
                    && tokens.get(start - 1).map(String::as_str) == Some("a"))
                || (rule.source == "all of the"
                    && tokens.get(end + 1).map(String::as_str) == Some("sudden"))
                || (rule.source == "send an email to"
                    && tokens
                        .get(end + 1)
                        .is_some_and(|word| INFINITIVES_AFTER_EMAIL_TO.contains(&word.as_str())))
                || (rule.source == "for free of charge"
                    && tokens.get(end + 1).is_some_and(|word| {
                        !FOLLOWERS_ALLOWING_FREE_OF_CHARGE.contains(&word.as_str())
                            && text.get(spans[end].1..).is_some_and(|tail| {
                                !tail
                                    .trim_start()
                                    .chars()
                                    .next()
                                    .is_some_and(|character| ",.!?;:".contains(character))
                            })
                    }))
            {
                continue;
            }
            let (Some((byte_start, _)), Some((_, byte_end))) = (spans.get(start), spans.get(end))
            else {
                continue;
            };
            let Some(sample) = text.get(*byte_start..*byte_end) else {
                continue;
            };

            issues.push(Issue {
                start: *byte_start,
                end: *byte_end,
                kind: IssueKind::Redundancy,
                message: rule.message.into(),
                suggestions: if matches!(rule.source, "if iirc" | "iirc correctly") {
                    vec![
                        text.get(spans[end].0..spans[end].1)
                            .unwrap_or("iirc")
                            .to_owned(),
                    ]
                } else {
                    rule.replacements
                        .iter()
                        .map(|replacement| case_like(replacement, sample))
                        .collect()
                },
            });
        }
    }

    for possessive in POSSESSIVES {
        let source = ["true", "to", *possessive, "words"];
        for start in 0..tokens.len().saturating_sub(3) {
            if !tokens_match(&tokens, &spans, text, start, &source) {
                continue;
            }
            let end = start + source.len() - 1;
            let (Some((byte_start, _)), Some((_, byte_end))) = (spans.get(start), spans.get(end))
            else {
                continue;
            };
            let Some(sample) = text.get(*byte_start..*byte_end) else {
                continue;
            };
            let replacement = format!("true to {} word", possessive);
            issues.push(Issue {
                start: *byte_start,
                end: *byte_end,
                kind: IssueKind::Redundancy,
                message: "Use the idiomatic singular phrase `true to one's word`.".into(),
                suggestions: vec![case_like(&replacement, sample)],
            });
        }
    }

    issues
}

fn tokens_match(
    tokens: &[String],
    spans: &[(usize, usize)],
    text: &str,
    start: usize,
    pattern: &[&str],
) -> bool {
    pattern.iter().enumerate().all(|(offset, expected)| {
        let index = start + offset;
        tokens.get(index).is_some_and(|actual| actual == expected)
            && (offset == 0 || token_gap_is_whitespace(text, spans, index - 1, index))
    })
}
