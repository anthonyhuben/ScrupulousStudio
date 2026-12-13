//! Adapts Harper's `regular_irregulars.rs` with curated noun and verb forms.
//! Auxiliary contexts retain past participles; regional variants are not rewritten.
use super::word_choice_support::RuleTokens;
use crate::Issue;

pub fn check(text: &str) -> Vec<Issue> {
    let t = RuleTokens::new(text);
    let mut issues = Vec::new();
    for i in 0..t.spans.len() {
        let (past, participle, base) = match t.word(i) {
            "eated" => ("ate", "eaten", "eat"),
            "drinked" => ("drank", "drunk", "drink"),
            "runned" => ("ran", "run", "run"),
            "writed" => ("wrote", "written", "write"),
            "readed" => ("read", "read", "read"),
            "sleeped" => ("slept", "slept", "sleep"),
            "buyed" => ("bought", "bought", "buy"),
            "bringed" => ("brought", "brought", "bring"),
            "teached" => ("taught", "taught", "teach"),
            "catched" => ("caught", "caught", "catch"),
            "breaked" => ("broke", "broken", "break"),
            "choosed" => ("chose", "chosen", "choose"),
            "speaked" => ("spoke", "spoken", "speak"),
            "taked" => ("took", "taken", "take"),
            "throwed" => ("threw", "thrown", "throw"),
            "falled" => ("fell", "fallen", "fall"),
            "childs" => ("children", "children", "children"),
            "womans" => ("women", "women", "women"),
            "tooths" => ("teeth", "teeth", "teeth"),
            _ => continue,
        };
        let mut helper = i;
        while helper > 0
            && i - helper < 3
            && t.connected(helper - 1, helper)
            && matches!(
                t.word(helper - 1),
                "not" | "never" | "already" | "just" | "ever" | "always" | "still"
            )
        {
            helper -= 1;
        }
        let previous = if helper > 0 && t.connected(helper - 1, i) {
            t.word(helper - 1)
        } else {
            ""
        };
        let replacement = if matches!(
            previous,
            "have"
                | "has"
                | "had"
                | "haven't"
                | "hasn't"
                | "hadn't"
                | "i've"
                | "we've"
                | "you've"
                | "they've"
                | "he's"
                | "she's"
                | "it's"
                | "was"
                | "were"
                | "is"
                | "are"
                | "be"
                | "been"
                | "wasn't"
                | "weren't"
                | "isn't"
                | "aren't"
        ) {
            participle
        } else if matches!(
            previous,
            "to" | "do"
                | "does"
                | "did"
                | "can"
                | "could"
                | "will"
                | "would"
                | "shall"
                | "should"
                | "must"
                | "might"
                | "don't"
                | "doesn't"
                | "didn't"
                | "can't"
                | "cannot"
                | "couldn't"
                | "won't"
                | "wouldn't"
                | "shouldn't"
                | "mustn't"
        ) {
            base
        } else {
            past
        };
        // “Childs” may be a character's surname. Do not normalize names.
        if past == participle
            && participle == base
            && text[t.spans[i].0..t.spans[i].1]
                .chars()
                .next()
                .is_some_and(char::is_uppercase)
        {
            continue;
        }
        issues.push(t.issue(i, i, &[replacement], "Use the irregular form of this word."));
    }
    issues
}
