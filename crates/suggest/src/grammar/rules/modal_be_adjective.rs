//! Adapts Harper's `modal_be_adjective.rs` using unambiguous adjectives.
use super::word_choice_support::RuleTokens;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let t = RuleTokens::new(text);
    let mut issues = Vec::new();
    for i in 1..t.spans.len() {
        if !matches!(
            t.word(i),
            "would" | "could" | "should" | "might" | "must" | "will" | "shall" | "can"
        ) {
            continue;
        }
        if !t.connected(i - 1, i)
            || matches!(
                t.previous(i),
                "if" | "whether"
                    | "when"
                    | "how"
                    | "why"
                    | "where"
                    | "what"
                    | "who"
                    | "and"
                    | "or"
                    | "but"
            )
        {
            continue;
        }
        let adjective = if t.word(i + 1) == "not" { i + 2 } else { i + 1 };
        if t.connected(i, adjective)
            && matches!(
                t.word(adjective),
                "able"
                    | "afraid"
                    | "alive"
                    | "alone"
                    | "angry"
                    | "available"
                    | "aware"
                    | "beautiful"
                    | "careful"
                    | "certain"
                    | "dangerous"
                    | "dead"
                    | "different"
                    | "difficult"
                    | "easy"
                    | "good"
                    | "great"
                    | "happy"
                    | "impossible"
                    | "late"
                    | "necessary"
                    | "nice"
                    | "obvious"
                    | "possible"
                    | "responsible"
                    | "safe"
                    | "sorry"
                    | "sure"
            )
        {
            // “Would happy people agree?” is an inversion, not a missing “be.”
            if t.connected(adjective, adjective + 1)
                && super::screenplay_nouns::is_common_plural_noun(t.word(adjective + 1))
            {
                continue;
            }
            let (_, end) = t.spans[i];
            let (start, _) = t.spans[adjective];
            let mut issue = t.issue(
                adjective,
                adjective,
                &["be"],
                "A modal needs “be” before this adjective.",
            );
            issue.start = start;
            issue.end = start;
            issue.suggestions = vec![if text[t.spans[i].0..end]
                .chars()
                .filter(char::is_ascii_alphabetic)
                .all(|c| c.is_uppercase())
            {
                "BE ".into()
            } else {
                "be ".into()
            }];
            issues.push(issue);
        }
    }
    issues
}
