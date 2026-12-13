//! Flags acronyms followed by a word already represented by their final letter.

use super::super::word_choice_support::token_gap_is_whitespace;
use super::super::word_choice_support::{case_like, tokenize};
use crate::{Issue, IssueKind};

struct Acronym {
    short: &'static str,
    expansions: &'static [&'static str],
    final_word: &'static str,
    pluralize_short: bool,
    uppercase_only: bool,
}

const ACRONYMS: &[Acronym] = &[
    Acronym {
        short: "atm",
        expansions: &["automated teller", "automatic teller"],
        final_word: "machine",
        pluralize_short: true,
        uppercase_only: false,
    },
    Acronym {
        short: "bwt",
        expansions: &["burrows-wheeler"],
        final_word: "transform",
        pluralize_short: true,
        uppercase_only: false,
    },
    Acronym {
        short: "fft",
        expansions: &["fast fourier"],
        final_word: "transform",
        pluralize_short: true,
        uppercase_only: false,
    },
    Acronym {
        short: "gop",
        expansions: &["grand old"],
        final_word: "party",
        pluralize_short: true,
        uppercase_only: false,
    },
    Acronym {
        short: "gui",
        expansions: &["graphical user"],
        final_word: "interface",
        pluralize_short: true,
        uppercase_only: false,
    },
    Acronym {
        short: "lcd",
        expansions: &["liquid crystal"],
        final_word: "display",
        pluralize_short: true,
        uppercase_only: false,
    },
    Acronym {
        short: "llm",
        expansions: &["large language"],
        final_word: "model",
        pluralize_short: true,
        uppercase_only: false,
    },
    Acronym {
        short: "pcb",
        expansions: &["printed circuit"],
        final_word: "board",
        pluralize_short: true,
        uppercase_only: false,
    },
    Acronym {
        short: "pin",
        expansions: &["personal identification"],
        final_word: "number",
        pluralize_short: true,
        uppercase_only: true,
    },
    Acronym {
        short: "tui",
        expansions: &["text-based user", "terminal user"],
        final_word: "interface",
        pluralize_short: true,
        uppercase_only: false,
    },
    Acronym {
        short: "ui",
        expansions: &["user"],
        final_word: "interface",
        pluralize_short: true,
        uppercase_only: false,
    },
    Acronym {
        short: "usd",
        expansions: &["us"],
        final_word: "dollar",
        pluralize_short: false,
        uppercase_only: false,
    },
    Acronym {
        short: "vin",
        expansions: &["vehicle identification"],
        final_word: "number",
        pluralize_short: true,
        uppercase_only: false,
    },
];

pub fn check(text: &str) -> Vec<Issue> {
    let (spans, tokens) = tokenize(text);
    let mut issues = Vec::new();

    for index in 0..tokens.len().saturating_sub(1) {
        let acronym_token = &tokens[index];
        let final_token = &tokens[index + 1];
        if !token_gap_is_whitespace(text, &spans, index, index + 1) {
            continue;
        }
        let Some(rule) = ACRONYMS.iter().find(|rule| {
            acronym_token == rule.short
                && (final_token == rule.final_word
                    || final_token == &format!("{}s", rule.final_word))
        }) else {
            continue;
        };
        if rule.uppercase_only
            && text
                .get(spans[index].0..spans[index].1)
                .is_none_or(|word| !word.chars().all(|c| c.is_ascii_uppercase()))
        {
            continue;
        }

        let plural = final_token.ends_with('s') && final_token != rule.final_word;
        let (Some((start, _)), Some((_, end))) = (spans.get(index), spans.get(index + 1)) else {
            continue;
        };
        let Some(sample) = text.get(*start..*end) else {
            continue;
        };
        let mut replacements = vec![if plural && rule.pluralize_short {
            format!("{}s", rule.short)
        } else {
            rule.short.to_owned()
        }];
        replacements.extend(rule.expansions.iter().map(|prefix| {
            format!(
                "{prefix} {}{}",
                rule.final_word,
                if plural { "s" } else { "" }
            )
        }));

        issues.push(Issue {
            start: *start,
            end: *end,
            kind: IssueKind::Redundancy,
            message: "The acronym already includes the following word. Use the acronym or the full phrase.".into(),
            suggestions: replacements
                .iter()
                .map(|replacement| case_like(replacement, sample))
                .collect(),
        });
    }
    issues
}
