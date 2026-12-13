//! Adapts Harper's `plural_decades` rules, avoiding singular-year possessives.
use super::word_choice_support::RuleTokens;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let t = RuleTokens::new(text);
    let mut issues = Vec::new();
    for i in 0..t.spans.len() {
        let word = t.word(i);
        let Some(digits) = word.strip_suffix("'s") else {
            continue;
        };
        if !digits.bytes().all(|b| b.is_ascii_digit()) || !matches!(digits.len(), 2 | 4) {
            continue;
        }
        // “in her 20's,” “the 80's,” “the 1980's.” A year such as “1980's
        // election” can be possessive, so a decade needs a contextual cue.
        let previous = t.previous(i);
        let short_decade = digits.len() == 2 && digits.ends_with('0');
        let long_decade = digits.len() == 4 && digits.ends_with('0');
        let age = digits.len() == 2
            && matches!(previous, "his" | "her" | "their" | "my" | "your" | "our");
        let decade_context = matches!(previous, "the" | "early" | "late" | "mid" | "roaring")
            || t.connected(i, i + 1)
                && matches!(t.word(i + 1), "era" | "style" | "fashion" | "music");
        if (age || (short_decade || long_decade) && decade_context)
            && (i == 0 || t.connected(i - 1, i))
        {
            let replacement = format!("{digits}s");
            issues.push(t.issue(
                i,
                i,
                &[&replacement],
                "Plural decades and ages do not need an apostrophe.",
            ));
        }
    }
    issues
}
