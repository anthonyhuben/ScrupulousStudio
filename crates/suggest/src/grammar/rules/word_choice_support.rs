use super::action_verb_data::ACTION_VERB_FORMS;
use crate::{Issue, IssueKind, words};

pub(super) fn tokenize(text: &str) -> (Vec<(usize, usize)>, Vec<String>) {
    let spans = words(text);
    let tokens = spans
        .iter()
        .filter_map(|(start, end)| text.get(*start..*end).map(str::to_lowercase))
        .collect();
    (spans, tokens)
}

pub(super) fn token_gap_is_whitespace(
    text: &str,
    spans: &[(usize, usize)],
    left_index: usize,
    right_index: usize,
) -> bool {
    if right_index != left_index + 1 {
        return false;
    }
    let (Some((_, left_end)), Some((right_start, _))) =
        (spans.get(left_index), spans.get(right_index))
    else {
        return false;
    };
    text.get(*left_end..*right_start)
        .is_some_and(|gap| !gap.is_empty() && gap.chars().all(char::is_whitespace))
}

pub(super) fn is_base_verb(word: &str) -> bool {
    matches!(
        word,
        "be" | "begin"
            | "break"
            | "bring"
            | "call"
            | "come"
            | "do"
            | "drive"
            | "eat"
            | "feel"
            | "find"
            | "get"
            | "give"
            | "go"
            | "have"
            | "hear"
            | "hold"
            | "keep"
            | "know"
            | "leave"
            | "let"
            | "look"
            | "make"
            | "move"
            | "open"
            | "pick"
            | "put"
            | "run"
            | "say"
            | "see"
            | "sit"
            | "speak"
            | "start"
            | "stop"
            | "take"
            | "tell"
            | "think"
            | "turn"
            | "wait"
            | "walk"
            | "watch"
            | "write"
    ) || ACTION_VERB_FORMS.iter().any(|(base, _)| *base == word)
}

pub(super) fn is_subject_pronoun(word: &str) -> bool {
    matches!(word, "i" | "you" | "he" | "she" | "it" | "we" | "they")
}

pub(super) fn is_likely_verb(word: &str) -> bool {
    matches!(
        word,
        "am" | "is"
            | "are"
            | "was"
            | "were"
            | "be"
            | "been"
            | "being"
            | "have"
            | "has"
            | "had"
            | "do"
            | "does"
            | "did"
            | "can"
            | "could"
            | "will"
            | "would"
            | "should"
            | "might"
            | "must"
            | "know"
            | "see"
            | "say"
            | "go"
            | "run"
            | "wait"
            | "look"
            | "watch"
            | "walk"
            | "leave"
            | "come"
            | "stop"
    ) || word.ends_with("ed")
        || word.ends_with('s')
}

pub(super) fn word_choice_issue(
    start: usize,
    end: usize,
    sample: &str,
    replacement: &str,
    message: &str,
) -> Issue {
    Issue {
        start,
        end,
        kind: IssueKind::Grammar,
        message: message.into(),
        suggestions: vec![case_like(replacement, sample)],
    }
}

pub(super) fn case_like(replacement: &str, sample: &str) -> String {
    if sample.chars().all(|c| !c.is_lowercase()) {
        return replacement.to_uppercase();
    }
    if sample.chars().next().is_some_and(char::is_uppercase) {
        let mut chars = replacement.chars();
        return chars
            .next()
            .map(|first| first.to_uppercase().chain(chars).collect())
            .unwrap_or_default();
    }
    replacement.to_owned()
}

/// Token view for the Harper adaptations. Comparisons normalize apostrophes,
/// but spans always refer to the original UTF-8 text.
pub(super) struct RuleTokens<'a> {
    pub text: &'a str,
    pub spans: Vec<(usize, usize)>,
    tokens: Vec<String>,
}

impl<'a> RuleTokens<'a> {
    pub fn new(text: &'a str) -> Self {
        let (spans, tokens) = tokenize(text);
        Self {
            text,
            spans,
            tokens: tokens
                .into_iter()
                .map(|word| word.replace('’', "'"))
                .collect(),
        }
    }

    pub fn word(&self, index: usize) -> &str {
        self.tokens.get(index).map(String::as_str).unwrap_or("")
    }

    pub fn previous(&self, index: usize) -> &str {
        index.checked_sub(1).map(|i| self.word(i)).unwrap_or("")
    }

    pub fn connected(&self, start: usize, end: usize) -> bool {
        start <= end
            && end < self.spans.len()
            && (start..end).all(|i| token_gap_is_whitespace(self.text, &self.spans, i, i + 1))
    }

    pub fn issue(&self, start: usize, end: usize, replacements: &[&str], message: &str) -> Issue {
        let (byte_start, _) = self.spans[start];
        let (_, byte_end) = self.spans[end];
        let sample = &self.text[byte_start..byte_end];
        Issue {
            start: byte_start,
            end: byte_end,
            kind: IssueKind::Grammar,
            message: message.into(),
            suggestions: replacements
                .iter()
                .map(|replacement| {
                    let replacement = if sample.contains('’') {
                        replacement.replace('\'', "’")
                    } else {
                        (*replacement).to_owned()
                    };
                    case_like(&replacement, sample)
                })
                .collect(),
        }
    }
}

/// Match fixed phrases at word boundaries, without crossing punctuation.
/// Only replace the differing words, preserving surrounding case and spacing.
pub(super) fn check_phrases(text: &str, corrections: &[(&str, &str)], message: &str) -> Vec<Issue> {
    let tokens = RuleTokens::new(text);
    let mut issues = Vec::new();
    for &(source, replacement) in corrections {
        let source: Vec<_> = source.split_whitespace().collect();
        let replacement: Vec<_> = replacement.split_whitespace().collect();
        if source.is_empty() || replacement.is_empty() {
            continue;
        }
        for index in 0..tokens.spans.len() {
            let end = index + source.len() - 1;
            if !tokens.connected(index, end)
                || !source
                    .iter()
                    .enumerate()
                    .all(|(offset, word)| tokens.word(index + offset) == *word)
            {
                continue;
            }
            let prefix = source
                .iter()
                .zip(&replacement)
                .take_while(|(a, b)| a == b)
                .count();
            let suffix = source[prefix..]
                .iter()
                .rev()
                .zip(replacement[prefix..].iter().rev())
                .take_while(|(a, b)| a == b)
                .count();
            if prefix == source.len() || prefix == replacement.len() {
                continue;
            }
            let changed = replacement[prefix..replacement.len() - suffix].join(" ");
            issues.push(tokens.issue(index + prefix, end - suffix, &[&changed], message));
        }
    }
    issues.sort_by_key(|issue| (issue.start, issue.end));
    issues.dedup_by(|a, b| a.start == b.start && a.end == b.end && a.suggestions == b.suggestions);
    issues
}
