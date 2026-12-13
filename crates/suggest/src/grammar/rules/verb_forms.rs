//! Curated morphology for Harper-inspired checks, without a POS engine.
//! Only known screenplay verbs are inflected; ambiguous noun forms are excluded
//! by the callers' grammatical contexts.
use super::action_verb_data::{ACTION_VERB_FORMS, IRREGULAR_ACTION_PAST};
use std::{collections::HashMap, sync::OnceLock};

fn doubles_consonant(base: &str) -> bool {
    if matches!(
        base,
        "begin" | "forget" | "control" | "patrol" | "quit" | "squat"
    ) {
        return true;
    }
    let bytes = base.as_bytes();
    if bytes.len() < 3 {
        return false;
    }
    let vowel = |b: u8| b"aeiou".contains(&b);
    let tail = &bytes[bytes.len() - 3..];
    let cvc = !vowel(tail[0]) && vowel(tail[1]) && !vowel(tail[2]) && !b"wxy".contains(&tail[2]);
    let vowel_groups = bytes
        .iter()
        .enumerate()
        .filter(|&(i, b)| vowel(*b) && (i == 0 || !vowel(bytes[i - 1])))
        .count();
    cvc && vowel_groups == 1
}

fn regular_past(base: &str) -> String {
    if base.ends_with('e') {
        format!("{base}d")
    } else if let Some(stem) = base.strip_suffix('y')
        && stem.chars().last().is_some_and(|c| !"aeiou".contains(c))
    {
        format!("{stem}ied")
    } else if doubles_consonant(base) {
        format!("{base}{}ed", base.chars().last().unwrap_or(' '))
    } else {
        format!("{base}ed")
    }
}

fn progressive(base: &str) -> String {
    if let Some(stem) = base.strip_suffix("ie") {
        format!("{stem}ying")
    } else if base.ends_with('e') && !base.ends_with("ee") {
        format!("{}ing", &base[..base.len() - 1])
    } else if doubles_consonant(base) {
        format!("{base}{}ing", base.chars().last().unwrap_or(' '))
    } else {
        format!("{base}ing")
    }
}

pub(super) fn base_form(word: &str) -> Option<&'static str> {
    // These past forms are also ordinary base verbs with another meaning.
    if matches!(
        word,
        "saw" | "found" | "fell" | "bore" | "bound" | "lay" | "rose"
    ) {
        return None;
    }
    static FORMS: OnceLock<HashMap<String, &'static str>> = OnceLock::new();
    let forms = FORMS.get_or_init(|| {
        let mut forms = HashMap::new();
        for &(base, third) in ACTION_VERB_FORMS {
            forms.insert(third.to_owned(), base);
            forms.insert(progressive(base), base);
            if !IRREGULAR_ACTION_PAST
                .iter()
                .any(|(_, lemma)| *lemma == base)
            {
                forms.insert(regular_past(base), base);
            }
        }
        for &(past, base) in IRREGULAR_ACTION_PAST {
            if past != base {
                forms.insert(past.to_owned(), base);
            }
        }
        // A word that is also a base verb is ambiguous (“will saw the wood”).
        for &(base, _) in ACTION_VERB_FORMS {
            forms.remove(base);
        }
        forms
    });
    forms.get(word).copied()
}

pub(super) fn is_progressive(word: &str) -> bool {
    word.ends_with("ing") && base_form(word).is_some()
}

pub(super) fn infinitive_controller(word: &str) -> bool {
    matches!(
        word,
        "want"
            | "wants"
            | "wanted"
            | "need"
            | "needs"
            | "needed"
            | "try"
            | "tries"
            | "tried"
            | "trying"
            | "able"
            | "unable"
            | "ready"
            | "eager"
            | "hope"
            | "hopes"
            | "hoped"
            | "hoping"
            | "decide"
            | "decides"
            | "decided"
            | "manage"
            | "manages"
            | "managed"
            | "fail"
            | "fails"
            | "failed"
            | "refuse"
            | "refuses"
            | "refused"
    )
}
