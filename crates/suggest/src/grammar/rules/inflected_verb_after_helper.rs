use super::action_verb_data::{ACTION_VERB_FORMS, IRREGULAR_ACTION_PAST};
use super::word_choice_support::{token_gap_is_whitespace, word_choice_issue};
use crate::{Issue, words};

fn check_inflected_verb_after_helper(text: &str, issues: &mut Vec<Issue>) {
    let spans = words(text);
    let tokens: Vec<String> = spans
        .iter()
        .filter_map(|(start, end)| text.get(*start..*end).map(str::to_lowercase))
        .collect();
    // Harper's simple-past-to-past-participle rule covers these high-frequency
    // irregular forms. Keep forms that are unchanged in the table as valid.
    const PAST_TO_PARTICIPLE: &[(&str, &str)] = &[
        ("ate", "eaten"),
        ("became", "become"),
        ("began", "begun"),
        ("bit", "bitten"),
        ("blew", "blown"),
        ("broke", "broken"),
        ("brought", "brought"),
        ("built", "built"),
        ("bought", "bought"),
        ("caught", "caught"),
        ("chose", "chosen"),
        ("came", "come"),
        ("did", "done"),
        ("drew", "drawn"),
        ("drank", "drunk"),
        ("drove", "driven"),
        ("fell", "fallen"),
        ("fed", "fed"),
        ("felt", "felt"),
        ("flew", "flown"),
        ("forgot", "forgotten"),
        ("forgave", "forgiven"),
        ("froze", "frozen"),
        ("gave", "given"),
        ("got", "gotten"),
        ("grew", "grown"),
        ("had", "had"),
        ("heard", "heard"),
        ("held", "held"),
        ("hid", "hidden"),
        ("hit", "hit"),
        ("kept", "kept"),
        ("knew", "known"),
        ("laid", "laid"),
        ("led", "led"),
        ("left", "left"),
        ("lent", "lent"),
        ("let", "let"),
        ("lit", "lit"),
        ("lost", "lost"),
        ("made", "made"),
        ("meant", "meant"),
        ("met", "met"),
        ("overcame", "overcome"),
        ("paid", "paid"),
        ("ran", "run"),
        ("rang", "rung"),
        ("rose", "risen"),
        ("said", "said"),
        ("saw", "seen"),
        ("sent", "sent"),
        ("shook", "shaken"),
        ("shot", "shot"),
        ("sat", "sat"),
        ("sang", "sung"),
        ("sank", "sunk"),
        ("slid", "slid"),
        ("slept", "slept"),
        ("spent", "spent"),
        ("stuck", "stuck"),
        ("stung", "stung"),
        ("spoke", "spoken"),
        ("stood", "stood"),
        ("stole", "stolen"),
        ("struck", "struck"),
        ("swept", "swept"),
        ("swam", "swum"),
        ("swung", "swung"),
        ("taught", "taught"),
        ("tore", "torn"),
        ("thought", "thought"),
        ("threw", "thrown"),
        ("took", "taken"),
        ("told", "told"),
        ("went", "gone"),
        ("wore", "worn"),
        ("wept", "wept"),
        ("withdrew", "withdrawn"),
        ("wove", "woven"),
        ("woke", "woken"),
        ("won", "won"),
        ("wrote", "written"),
    ];

    for index in 1..spans.len() {
        if !token_gap_is_whitespace(text, &spans, index - 1, index) {
            continue;
        }
        let helper = tokens.get(index - 1).map(String::as_str).unwrap_or("");
        let verb = tokens.get(index).map(String::as_str).unwrap_or("");
        let Some((start, end)) = spans.get(index).copied() else {
            continue;
        };
        let Some(sample) = text.get(start..end) else {
            continue;
        };
        if matches!(helper, "do" | "does" | "did") {
            if let Some((base, _)) = ACTION_VERB_FORMS
                .iter()
                .copied()
                .find(|(_, third_person)| *third_person == verb)
            {
                issues.push(word_choice_issue(
                    start,
                    end,
                    sample,
                    base,
                    "Use the base verb after \"do\"",
                ));
                continue;
            }
            if matches!(helper, "do" | "does" | "did")
                && let Some((_, base)) = IRREGULAR_ACTION_PAST
                    .iter()
                    .copied()
                    .find(|(past, _)| *past == verb)
            {
                issues.push(word_choice_issue(
                    start,
                    end,
                    sample,
                    base,
                    "Use the base verb after \"do\"",
                ));
                continue;
            }
        }
        if matches!(helper, "have" | "has" | "had")
            && let Some((_, participle)) = PAST_TO_PARTICIPLE
                .iter()
                .copied()
                .find(|(past, _)| *past == verb)
            && participle != verb
        {
            issues.push(word_choice_issue(
                start,
                end,
                sample,
                participle,
                "Use the past participle after an auxiliary verb",
            ));
        }
    }
}

pub fn check(text: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    check_inflected_verb_after_helper(text, &mut issues);
    issues
}
