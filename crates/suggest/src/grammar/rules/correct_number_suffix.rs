//! Adapts Harper's `correct_number_suffix.rs`; leaves suffix casing to authors.
use super::word_choice_support::RuleTokens;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let t = RuleTokens::new(text);
    let mut issues = Vec::new();
    for i in 0..t.spans.len() {
        let word = t.word(i);
        let digits_end = word.bytes().take_while(u8::is_ascii_digit).count();
        if digits_end == 0 {
            continue;
        }
        let (digits, suffix) = word.split_at(digits_end);
        if !matches!(suffix, "st" | "nd" | "rd" | "th") {
            continue;
        }
        let tail = &digits[digits.len().saturating_sub(2)..];
        let correct = if matches!(tail, "11" | "12" | "13") {
            "th"
        } else if digits.ends_with('1') {
            "st"
        } else if digits.ends_with('2') {
            "nd"
        } else if digits.ends_with('3') {
            "rd"
        } else {
            "th"
        };
        if suffix != correct {
            let replacement = format!("{digits}{correct}");
            issues.push(t.issue(
                i,
                i,
                &[&replacement],
                "The ordinal suffix must match the number.",
            ));
        }
    }
    issues
}
