use super::word_choice_support::{is_likely_verb, is_subject_pronoun};
use crate::{Options, is_within_parenthetical};

pub(super) fn likely_full_sentence(
    text: &str,
    spans: &[(usize, usize)],
    start_index: usize,
    opts: &Options,
) -> bool {
    let mut sentence_words = Vec::new();
    for (start, end) in spans.iter().skip(start_index).copied() {
        if !opts.is_parenthetical && is_within_parenthetical(text, start) {
            continue;
        }
        let Some(word) = text.get(start..end) else {
            continue;
        };
        sentence_words.push(word.to_lowercase());
        if ends_sentence_at(text, end, word) {
            break;
        }
    }

    if sentence_words.len() >= 3 {
        return true;
    }
    if sentence_words.len() == 2 {
        let first = sentence_words[0].as_str();
        let second = sentence_words[1].as_str();
        if is_imperative(first) {
            return true;
        }
        return is_subject_pronoun(first) && is_likely_verb(second);
    }
    false
}

pub(super) fn ends_sentence_at(text: &str, word_end: usize, word: &str) -> bool {
    let Some(tail) = text.get(word_end..) else {
        return false;
    };
    let tail = tail.trim_start();
    let Some(first) = tail.chars().next() else {
        return false;
    };
    if first == '?' || first == '!' || first == '…' {
        return punctuation_is_terminal(&tail[first.len_utf8()..]);
    }
    if first != '.' {
        return false;
    }

    let dots = tail.chars().take_while(|c| *c == '.').count();
    if dots >= 3 {
        let rest = tail.get(dots..).unwrap_or("");
        return punctuation_is_terminal(rest);
    }
    if dots != 1 || is_abbreviation(word) || word.chars().count() == 1 {
        return false;
    }
    let rest = tail.get(1..).unwrap_or("");
    punctuation_is_terminal(rest)
}

pub(super) fn ends_with_ellipsis_at(text: &str, word_end: usize) -> bool {
    text.get(word_end..).is_some_and(|tail| {
        let tail = tail.trim_start();
        tail.starts_with("...") || tail.starts_with('…')
    })
}

pub(super) fn punctuation_is_terminal(rest: &str) -> bool {
    let rest = rest.trim_start_matches(['"', '”', '\'', '’', ')', ']', '}']);
    rest.is_empty() || rest.chars().next().is_some_and(char::is_whitespace)
}

pub(super) fn is_abbreviation(word: &str) -> bool {
    matches!(
        word.to_lowercase().as_str(),
        "mr" | "mrs" | "ms" | "dr" | "st" | "jr" | "sr" | "vs" | "etc" | "e.g" | "i.e"
    )
}

pub(super) fn is_imperative(word: &str) -> bool {
    matches!(
        word,
        "come"
            | "go"
            | "get"
            | "give"
            | "look"
            | "listen"
            | "run"
            | "say"
            | "see"
            | "stop"
            | "wait"
            | "watch"
    )
}
