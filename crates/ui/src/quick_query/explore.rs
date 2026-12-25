//! Cross-reference views for the bundled lexical sources.
use super::{Answer, concise, name_answer};
use scrupulous_suggest::{LookupResult, WordNet, cmudict, dict, roget, thesaurus};
use std::collections::HashSet;

pub(super) fn answer(command: &str, term: &str) -> Option<Answer> {
    match command {
        "relate" => {
            let Some((left, right)) = term.split_once('|') else {
                return Some((
                    "Use /relate quiet | silent to compare two words.".into(),
                    None,
                ));
            };
            let (left, right) = (left.trim(), right.trim());
            if left.is_empty() || right.is_empty() {
                return Some((
                    "Use /relate quiet | silent to compare two words.".into(),
                    None,
                ));
            }
            Some((relate(left, right), None))
        }
        "concept" => {
            let Some(number) = term.parse::<usize>().ok().filter(|n| *n > 0) else {
                return Some((
                    "Enter a Roget concept number, as in /concept 1.".into(),
                    None,
                ));
            };
            let Some(concept) = roget::concept(number) else {
                return Some((format!("No Roget concept numbered {number}."), None));
            };
            let mut lines = vec![format!("{}. {}", concept.number, concept.title)];
            lines.extend(concept.terms.chunks(16).map(|terms| terms.join(" · ")));
            Some((lines.join("\n"), Some("Roget’s Thesaurus (1911)")))
        }
        "concepts" => {
            let concepts = roget::lookup(term, 12);
            if concepts.is_empty() {
                return None;
            }
            let lines = concepts
                .iter()
                .map(|c| {
                    let words = c.related_terms(term, 8).join(", ");
                    format!("{}. {} · {words}", c.number, c.title)
                })
                .collect::<Vec<_>>();
            Some((lines.join("\n"), Some("Roget’s Thesaurus (1911)")))
        }
        "sources" | "explore" | "evidence" => {
            let entry = WordNet::get().lookup(term);
            if command == "evidence" {
                return entry.as_ref().and_then(evidence);
            }
            let lines = coverage(term, entry.as_ref());
            if command == "explore" {
                let mut output = lines;
                if let Some(entry) = &entry {
                    if entry.is_inflection {
                        output.insert(0, format!("{term} · base form {}", entry.lemma));
                    }
                    if let Some(sense) = entry.senses.first() {
                        output.push(format!(
                            "WordNet · {} · {}",
                            sense.pos.as_str(),
                            concise(&sense.definition, 180)
                        ));
                    }
                    if let Some(name) = &entry.name_info {
                        output.push(format!("Names · {}", name_answer(name.clone()).0));
                    }
                }
                if let Some(counts) = cmudict::syllable_counts(term) {
                    output.push(format!(
                        "CMUdict syllables · {}",
                        counts
                            .iter()
                            .map(u8::to_string)
                            .collect::<Vec<_>>()
                            .join(" / ")
                    ));
                }
                output.push(format!(
                    "Explore further · /evidence {term} · /concepts {term} · /sound {term}"
                ));
                Some((output.join("\n"), None))
            } else {
                Some((lines.join("\n"), None))
            }
        }
        _ => None,
    }
}

fn coverage(term: &str, entry: Option<&LookupResult>) -> Vec<String> {
    let mut lines = vec![format!("Sources for {term}")];
    if let Some(entry) = entry {
        if !entry.senses.is_empty() {
            lines.push(format!("WordNet · {} senses · /senses", entry.senses.len()));
        }
        if let Some(wiki) = &entry.wiktionary {
            lines.push(format!(
                "Wiktionary · {} definitions · /wiktionary",
                wiki.definitions.len()
            ));
        }
        if entry.webster.is_some() {
            lines.push("Webster’s 1913 · /webster1913".into());
        }
        if entry.webster1828.is_some() {
            lines.push("Webster’s 1828 · /webster1828".into());
        }
        if entry.fallows.is_some() {
            lines.push("Fallows (1898) · /fallows".into());
        }
        if entry.ordway.is_some() {
            lines.push("Ordway (1913) · /ordway".into());
        }
        if !entry.roget.is_empty() {
            lines.push("Roget (1911) · /concepts".into());
        }
        if entry.name_info.is_some() {
            lines.push("Character names · /name".into());
        }
    }
    if cmudict::syllable_counts(term).is_some() {
        lines.push("CMUdict · /sound · /syllables".into());
    }
    if dict::moby_contains(&term.to_lowercase()) {
        lines.push("Moby word list · /words".into());
    }
    if dict::extra_words().contains(term.to_lowercase().as_str()) {
        lines.push("Scrupulous spelling lists · /spell".into());
    }
    if lines.len() == 1 {
        lines.push(format!(
            "No exact source coverage found. Try /spell {term} or /browse with a prefix."
        ));
    }
    lines
}

fn evidence(entry: &LookupResult) -> Option<Answer> {
    let relations = thesaurus::Thesaurus::from_lookup(entry, true);
    let mut lines = Vec::new();
    for (label, group, other) in [
        ("Synonym", &relations.synonyms, &relations.antonyms),
        ("Antonym", &relations.antonyms, &relations.synonyms),
        ("Related", &relations.related, &relations.synonyms),
    ] {
        for word in group.terms.iter().take(12) {
            let sources = group.sources_for(word).join(", ");
            let ambiguity = if other.sources_for(word).is_empty() {
                ""
            } else {
                " · also listed in another relation"
            };
            lines.push(format!("{label} · {word} — {sources}{ambiguity}"));
        }
    }
    (!lines.is_empty()).then(|| (lines.join("\n"), None))
}

fn relate(left: &str, right: &str) -> String {
    let mut lines = vec![format!("{left} · {right}")];
    let key = thesaurus::term_key;
    let a = WordNet::get().lookup(left);
    let b = WordNet::get().lookup(right);
    for (entry, target) in [(a.as_ref(), right), (b.as_ref(), left)] {
        let Some(entry) = entry else { continue };
        let relations = thesaurus::Thesaurus::from_lookup(entry, true);
        for (label, group) in [
            ("Synonym", &relations.synonyms),
            ("Antonym", &relations.antonyms),
            ("Related", &relations.related),
        ] {
            let sources = group.sources_for(target);
            if !sources.is_empty() {
                lines.push(format!(
                    "{label} · {} → {target} — {}",
                    entry.query,
                    sources.join(", ")
                ));
            }
        }
    }
    if let (Some(a), Some(b)) = (&a, &b) {
        let categories: HashSet<_> = a
            .senses
            .iter()
            .flat_map(|s| &s.hypernyms)
            .map(|s| key(s))
            .collect();
        let mut seen = HashSet::new();
        let common = b
            .senses
            .iter()
            .flat_map(|s| &s.hypernyms)
            .filter(|s| categories.contains(&key(s)) && seen.insert(key(s)))
            .take(10)
            .cloned()
            .collect::<Vec<_>>();
        if !common.is_empty() {
            lines.push(format!("Shared WordNet categories · {}", common.join(", ")));
        }
    }
    let concepts: HashSet<_> = roget::lookup(left, usize::MAX)
        .iter()
        .map(|c| c.number)
        .collect();
    let shared = roget::lookup(right, usize::MAX)
        .into_iter()
        .filter(|c| concepts.contains(&c.number))
        .take(8)
        .map(|c| format!("{} {}", c.number, c.title))
        .collect::<Vec<_>>();
    if !shared.is_empty() {
        lines.push(format!("Shared Roget concepts · {}", shared.join(", ")));
    }
    lines.extend(
        cmudict::sound_links(left, right)
            .into_iter()
            .map(str::to_owned),
    );
    if lines.len() == 1 {
        lines.push("No direct or shared links found in the bundled references.".into());
    }
    lines.join("\n")
}
