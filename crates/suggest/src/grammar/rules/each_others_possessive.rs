//! Adapts Harper's `weir_rules/EachOthersPossessive.weir` for noun modifiers.
use super::{screenplay_nouns, word_choice_support::RuleTokens};
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let t = RuleTokens::new(text);
    let mut issues = Vec::new();
    for i in 0..t.spans.len() {
        if t.word(i) != "each"
            || t.word(i + 1) != "others"
            || !t.connected(i, i + 1)
            || i + 2 >= t.spans.len()
        {
            continue;
        }
        let gap = &text[t.spans[i + 1].1..t.spans[i + 2].0];
        let whitespace = gap.trim_start_matches(['\'', '’']);
        if whitespace.is_empty() || !whitespace.chars().all(char::is_whitespace) {
            continue;
        }
        let noun = t.word(i + 2);
        if screenplay_nouns::is_singular_noun(noun)
            || screenplay_nouns::is_common_plural_noun(noun)
            || matches!(
                noun,
                "arms"
                    | "backs"
                    | "belongings"
                    | "clothes"
                    | "code"
                    | "company"
                    | "lives"
                    | "names"
                    | "notes"
                    | "opinions"
                    | "secrets"
                    | "voices"
                    | "wrists"
            )
        {
            let mut issue = t.issue(
                i + 1,
                i + 1,
                &["other's"],
                "Use “each other's” when describing mutual possession.",
            );
            // The tokenizer excludes a trailing apostrophe from its word span.
            if let Some(apostrophe) = gap.chars().next().filter(|c| matches!(c, '\'' | '’')) {
                issue.end += apostrophe.len_utf8();
                if apostrophe == '’' {
                    issue.suggestions = issue
                        .suggestions
                        .iter()
                        .map(|s| s.replace('\'', "’"))
                        .collect();
                }
            }
            issues.push(issue);
        }
    }
    issues
}
