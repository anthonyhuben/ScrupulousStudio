//! Adapts a conservative subset of Harper's `mass_nouns` rules.
//! Count senses such as “two coffees,” “three experiences,” and “works” remain valid.
use super::word_choice_support::RuleTokens;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let t = RuleTokens::new(text);
    let mut issues = Vec::new();
    for i in 0..t.spans.len() {
        let singular = match t.word(i) {
            "advices" => Some("advice"),
            "informations" => Some("information"),
            "equipments" => Some("equipment"),
            "furnitures" => Some("furniture"),
            "homeworks" => Some("homework"),
            "luggages" => Some("luggage"),
            _ => None,
        };
        if let Some(singular) = singular {
            // A quantified phrase needs a count unit as well as a singular noun.
            if i > 0
                && t.connected(i - 1, i)
                && (matches!(
                    t.previous(i),
                    "a" | "an" | "one" | "two" | "three" | "many" | "several" | "few"
                ) || t.previous(i).parse::<u64>().is_ok())
            {
                let count = match t.previous(i) {
                    "a" | "an" | "one" | "1" => "piece",
                    _ => "pieces",
                };
                let determiner = if t.previous(i) == "an" {
                    "a"
                } else {
                    t.previous(i)
                };
                let replacement = format!("{determiner} {count} of {singular}");
                issues.push(t.issue(
                    i - 1,
                    i,
                    &[&replacement],
                    "Use a count unit with this mass noun.",
                ));
            } else {
                issues.push(t.issue(
                    i,
                    i,
                    &[singular],
                    "This mass noun normally has no plural form.",
                ));
            }
        } else if i > 0
            && t.connected(i - 1, i)
            && matches!(t.previous(i), "a" | "an")
            && matches!(
                t.word(i),
                "advice" | "information" | "equipment" | "furniture" | "luggage"
            )
        {
            let replacement = format!("a piece of {}", t.word(i));
            issues.push(t.issue(
                i - 1,
                i,
                &[&replacement],
                "Use a count unit with this mass noun.",
            ));
        }
    }
    issues
}
