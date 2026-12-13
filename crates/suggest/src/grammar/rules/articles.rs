//! Adapted from Harper harper-core/src/linting/an_a.rs to Scrupulous’s text spans and screenplay blocks.

use crate::{Issue, IssueKind, words};

fn check_articles(text: &str, issues: &mut Vec<Issue>) {
    let spans = words(text);
    for pair in spans.windows(2) {
        let [(article_start, article_end), (word_start, word_end)] = pair else {
            continue;
        };
        let (Some(article), Some(next_word), Some(gap)) = (
            text.get(*article_start..*article_end),
            text.get(*word_start..*word_end),
            text.get(*article_end..*word_start),
        ) else {
            continue;
        };
        if gap != " " {
            continue;
        }
        if next_word.eq_ignore_ascii_case("a") || next_word.eq_ignore_ascii_case("an") {
            continue;
        }

        let article_kind = if article.eq_ignore_ascii_case("a") {
            Some("a")
        } else if article.eq_ignore_ascii_case("an") {
            Some("an")
        } else {
            None
        };
        let Some(article_kind) = article_kind else {
            continue;
        };

        let vowel_sound = starts_with_vowel_sound(next_word);
        let replacement = match (article_kind, vowel_sound) {
            ("a", true) => Some("an"),
            ("an", false) => Some("a"),
            _ => None,
        };
        if let Some(replacement) = replacement {
            let replacement = if article.chars().next().is_some_and(char::is_uppercase) {
                let mut chars = replacement.chars();
                chars
                    .next()
                    .map(|first| first.to_uppercase().chain(chars).collect())
                    .unwrap_or_default()
            } else {
                replacement.to_string()
            };
            let message = if replacement.eq_ignore_ascii_case("an") {
                "Use \"an\" before a vowel sound"
            } else {
                "Use \"a\" before a consonant sound"
            };
            issues.push(Issue {
                start: *article_start,
                end: *article_end,
                kind: IssueKind::Grammar,
                message: message.into(),
                suggestions: vec![replacement],
            });
        }
    }
}

fn starts_with_vowel_sound(word: &str) -> bool {
    let letters: Vec<char> = word.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.is_empty() {
        return false;
    }

    // Account for common initialisms pronounced by letter name, while leaving
    // word-like acronyms such as NASA to their spoken word sound. All-caps
    // ordinary words (for example, emphasis like `ARGUMENT`) should still use
    // their first letter's sound.
    if letters.iter().all(|c| c.is_uppercase()) {
        if letters.len() == 1 {
            return matches!(
                letters[0].to_ascii_uppercase(),
                'A' | 'E' | 'F' | 'H' | 'I' | 'L' | 'M' | 'N' | 'O' | 'R' | 'S' | 'X'
            );
        }
        if matches!(
            word,
            "FBI"
                | "FDA"
                | "HMO"
                | "LSD"
                | "MBA"
                | "MD"
                | "MVP"
                | "MRI"
                | "NAACP"
                | "NHL"
                | "NSA"
                | "NSFW"
                | "RBI"
                | "SNL"
                | "SOS"
        ) {
            return true;
        }
        if matches!(
            word,
            "NASA" | "NATO" | "RADAR" | "SCUBA" | "UNESCO" | "UNICEF"
        ) {
            return false;
        }
        let lowercase = letters.iter().collect::<String>().to_lowercase();
        if crate::dict::moby_contains(&lowercase) {
            return matches!(letters[0].to_ascii_lowercase(), 'a' | 'e' | 'i' | 'o' | 'u');
        }
        return false;
    }

    let lower = word.to_lowercase();
    if ["hour", "honest", "honor", "heir", "herb"]
        .iter()
        .any(|p| lower.starts_with(p))
    {
        return true;
    }
    if [
        "uni", "use", "usu", "util", "utens", "euro", "ewe", "one", "once", "ubiq", "ufo",
    ]
    .iter()
    .any(|p| lower.starts_with(p))
    {
        return false;
    }

    matches!(letters[0].to_ascii_lowercase(), 'a' | 'e' | 'i' | 'o' | 'u')
}

pub fn check(text: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    check_articles(text, &mut issues);
    issues
}
