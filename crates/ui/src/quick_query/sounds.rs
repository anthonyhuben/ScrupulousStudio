use super::{Answer, MAX_CHOICES, choices};
use scrupulous_suggest::{cmudict, wiktionary};

pub(super) fn answer(command: &str, term: &str) -> Option<Answer> {
    match command {
        "pronounce" => {
            let entry = wiktionary::lookup_preferred(term)?;
            Some((
                format!("{} · {}", entry.word, entry.pronunciation?),
                Some("Wiktionary"),
            ))
        }
        "syllables" => syllables(term).map(|text| (text, Some("CMUdict"))),
        "rhyme" => {
            let (count, word) = match term.split_once(' ') {
                Some((number, word)) if number.chars().all(|c| c.is_ascii_digit()) => {
                    let Some(count) = number.parse::<u8>().ok().filter(|n| *n > 0) else {
                        return Some((
                            "Enter a positive syllable count, as in /rhyme 2 design.".into(),
                            None,
                        ));
                    };
                    (Some(count), word)
                }
                _ => (None, term),
            };
            let (words, source) = cmudict::rhymes_with_syllables(word, MAX_CHOICES, count);
            let (words, credit) = choices(words, source)?;
            if let Some(count) = count {
                return Some((
                    format!("{count}-syllable rhymes for {word} · {words}"),
                    Some(if source == "Wiktionary" {
                        "CMUdict · Wiktionary"
                    } else {
                        source
                    }),
                ));
            }
            Some((words, credit))
        }
        "near-rhyme" => choices(cmudict::near_rhymes(term, MAX_CHOICES), "CMUdict"),
        "homophones" => choices(cmudict::homophones(term, MAX_CHOICES), "CMUdict"),
        "alliterate" => choices(cmudict::alliterative(term, MAX_CHOICES), "CMUdict"),
        "sound" => {
            let mut lines = Vec::new();
            if let Some((ipa, _)) = answer("pronounce", term) {
                lines.push(format!("{ipa} — Wiktionary"));
            }
            if let Some(counts) = syllables(term) {
                lines.push(format!("{counts} — CMUdict"));
            }
            let (rhymes, credit) = cmudict::rhymes(term, 10);
            for (label, words, source) in [
                ("Rhymes", rhymes, credit),
                ("Near rhymes", cmudict::near_rhymes(term, 10), "CMUdict"),
                ("Homophones", cmudict::homophones(term, 10), "CMUdict"),
                ("Alliteration", cmudict::alliterative(term, 10), "CMUdict"),
            ] {
                if !words.is_empty() {
                    lines.push(format!("{label} · {} — {source}", words.join(", ")));
                }
            }
            (!lines.is_empty()).then(|| (lines.join("\n"), None))
        }
        _ => None,
    }
}

fn count_label(min: usize, max: usize) -> String {
    match (min, max) {
        (1, 1) => "1 syllable".into(),
        _ if min == max => format!("{min} syllables"),
        _ => format!("{min}–{max} syllables (varies by pronunciation)"),
    }
}

pub(super) fn syllables(term: &str) -> Option<String> {
    let mut min = 0;
    let mut max = 0;
    let mut breakdown = Vec::new();
    let mut missing = Vec::new();
    for word in term
        .split([' ', '-', '—', '–', ',', '.', ':', ';', '!', '?'])
        .map(|s| s.trim_matches(['"', '\'', '“', '”', '‘', '’', '(', ')']))
        .filter(|s| !s.is_empty())
    {
        if let Some(counts) = cmudict::syllable_counts(word) {
            let low = usize::from(*counts.first()?);
            let high = usize::from(*counts.last()?);
            min += low;
            max += high;
            breakdown.push(if low == high {
                format!("{word} {low}")
            } else {
                format!("{word} {low}–{high}")
            });
        } else {
            missing.push(word);
        }
    }
    if breakdown.is_empty() {
        return None;
    }
    // A subtotal would be misleading when a name or contraction was missing.
    if !missing.is_empty() {
        return Some(format!(
            "No count for “{}”. Known words · {}",
            missing.join("”, “"),
            breakdown.join(" · ")
        ));
    }
    let label = count_label(min, max);
    Some(if breakdown.len() == 1 {
        format!("{term} · {label}")
    } else {
        format!("{label} · {}", breakdown.join(" · "))
    })
}
