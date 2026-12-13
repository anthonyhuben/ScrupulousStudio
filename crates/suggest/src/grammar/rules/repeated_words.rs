//! Adapted from Harper harper-core/src/linting/repeated_words.rs; screenplay stutters and common function-word false positives are handled locally.

use crate::grammar::ScreenplayContext;
use crate::{Issue, IssueKind, words};

fn check_repeated_words(text: &str, context: ScreenplayContext, issues: &mut Vec<Issue>) {
    let spans = words(text);
    for (index, pair) in spans.windows(2).enumerate() {
        let [(start_a, end_a), (start_b, end_b)] = pair else {
            continue;
        };
        let (Some(first), Some(second), Some(gap)) = (
            text.get(*start_a..*end_a),
            text.get(*start_b..*end_b),
            text.get(*end_a..*start_b),
        ) else {
            continue;
        };
        let word = first.to_lowercase();
        if gap.chars().all(char::is_whitespace)
            && first.eq_ignore_ascii_case(second)
            && first.chars().all(char::is_alphabetic)
            && is_likely_repeated_typo(&word, context)
            && !is_dialogue_stutter(&word, context, &spans, index, text)
        {
            issues.push(Issue {
                start: *start_a,
                end: *end_b,
                kind: IssueKind::Grammar,
                message: format!("Repeated word: \"{second}\""),
                suggestions: vec![first.to_string()],
            });
        }
    }
}

fn is_dialogue_stutter(
    word: &str,
    context: ScreenplayContext,
    spans: &[(usize, usize)],
    pair_index: usize,
    text: &str,
) -> bool {
    if context != ScreenplayContext::Dialogue || !matches!(word, "i" | "we" | "you") {
        return false;
    }
    let same_adjacent_words = |left_index: usize, right_index: usize| {
        let Some((left_start, left_end)) = spans.get(left_index) else {
            return false;
        };
        let Some((right_start, right_end)) = spans.get(right_index) else {
            return false;
        };
        let (Some(left), Some(right), Some(gap)) = (
            text.get(*left_start..*left_end),
            text.get(*right_start..*right_end),
            text.get(*left_end..*right_start),
        ) else {
            return false;
        };
        left.eq_ignore_ascii_case(right) && gap.chars().all(char::is_whitespace)
    };

    let mut first = pair_index;
    while first > 0 && same_adjacent_words(first - 1, first) {
        first -= 1;
    }
    let mut last = pair_index + 1;
    while last + 1 < spans.len() && same_adjacent_words(last, last + 1) {
        last += 1;
    }
    last - first + 1 >= 3
}

// Harper uses token/POS information to avoid repeated homographs. Without a
// full parser, keep this screenplay rule focused on common function-word typos.

fn is_likely_repeated_typo(word: &str, context: ScreenplayContext) -> bool {
    if matches!(word, "ha" | "hah" | "haha" | "heh" | "lol") {
        return false;
    }
    // Harper uses Brill tags to keep homographs such as "address address"
    // from being flagged. This list covers common valid adjacent-word uses.
    if matches!(
        word,
        "as" | "bye"
            | "close"
            | "had"
            | "lead"
            | "live"
            | "object"
            | "present"
            | "record"
            | "refuse"
            | "so"
            | "that"
            | "wind"
    ) {
        return false;
    }
    // Repeated interjections and filler are often deliberate in dialogue.
    if context == ScreenplayContext::Dialogue
        && matches!(word, "hey" | "like" | "no" | "oh" | "yeah" | "yes")
    {
        return false;
    }
    true
}

pub fn check(text: &str, context: ScreenplayContext) -> Vec<Issue> {
    let mut issues = Vec::new();
    check_repeated_words(text, context, &mut issues);
    issues
}
