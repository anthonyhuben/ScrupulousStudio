//! Inline dictionary views. Keep the default lookup short and make the
//! source of each line explicit when an answer spans multiple works.
use super::{Answer, choices, concise, name_answer, sounds};
use crate::dictionary;
use scrupulous_suggest::{
    LookupResult, RogetConcept, SynsetEntry, WiktionaryEntry, WordNet, dict, fallows, ordway,
    roget, thesaurus, webster, webster1828, wiktionary,
};
use std::collections::HashSet;

const WEBSTER: &str = "Webster’s 1913";
const EARLY: &str = "Webster’s 1828";
const FALLOWS: &str = "Samuel Fallows (1898)";
const ORDWAY: &str = "Edith B. Ordway (1913)";
const ROGET: &str = "Roget’s Thesaurus (1911)";

fn attributed(lines: Vec<String>, source: &'static str) -> Option<Answer> {
    (!lines.is_empty()).then(|| (lines.join("\n"), Some(source)))
}

fn list(terms: impl IntoIterator<Item = impl AsRef<str>>, limit: usize) -> String {
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    for term in terms {
        let term = term.as_ref().trim();
        if !term.is_empty() && seen.insert(thesaurus::term_key(term)) {
            if items.len() == limit {
                items.push("…".to_owned());
                break;
            }
            items.push(term.to_owned());
        }
    }
    items.join(", ")
}

fn add(lines: &mut Vec<String>, label: &str, text: &str) {
    if !text.is_empty() {
        lines.push(format!("{label} · {text}"));
    }
}

pub(super) fn browse(prefix: &str) -> Option<Answer> {
    let wn = WordNet::get();
    let mut lines = Vec::new();
    for (source, words) in [
        ("WordNet", wn.suggest_lemmas(prefix, 8)),
        ("Wiktionary", wiktionary::suggest(prefix, 8)),
        (WEBSTER, webster::suggest(prefix, 8)),
        (EARLY, webster1828::suggest(prefix, 8)),
        (FALLOWS, fallows::suggest(prefix, 8)),
        (ORDWAY, ordway::suggest(prefix, 8)),
        (ROGET, roget::suggest(prefix, 8)),
        ("Names", wn.suggest_names(prefix, 8)),
        ("Moby word list", dict::moby_suggest(prefix, 8)),
    ] {
        add(&mut lines, source, &list(words, 8));
    }
    (!lines.is_empty()).then(|| (lines.join("\n"), None))
}

pub(super) fn spell(term: &str) -> Option<Answer> {
    if !term.chars().all(char::is_alphabetic) || term.chars().count() > 40 {
        return Some(("Try /spell with one word of up to 40 letters.".into(), None));
    }
    let key = term.to_lowercase();
    if dict::moby_contains(&key) || dict::extra_words().contains(key.as_str()) {
        return Some((
            format!("“{term}” is listed."),
            Some("Moby · Scrupulous spelling lists"),
        ));
    }
    let mut suggestions = scrupulous_suggest::suggest(term, 8);
    // Prefer a recognizable dictionary headword among close spellings.
    let wn = WordNet::get();
    suggestions.sort_by_cached_key(|word| {
        !wn.suggest_lemmas(word, 1)
            .first()
            .is_some_and(|s| s.eq_ignore_ascii_case(word))
    });
    choices(suggestions, "Moby · Scrupulous spelling lists")
}

pub(super) fn answer(command: &str, term: &str) -> Option<Answer> {
    let (number, term) = if command == "sense" {
        let Some((n, word)) = term
            .split_once(' ')
            .and_then(|(n, word)| Some((n.parse::<usize>().ok()?, word)))
        else {
            return Some((
                "Choose a numbered meaning, as in /sense 2 bank.".into(),
                None,
            ));
        };
        (Some(n), word)
    } else {
        (None, term)
    };
    if command == "all" {
        return overview(term, WordNet::get().lookup(term).as_ref());
    }
    let entry = WordNet::get().lookup(term)?;
    let mut lines = Vec::new();
    match command {
        "compare" => {
            for (text, source) in definitions(&entry) {
                add(&mut lines, source, &text);
            }
            (!lines.is_empty()).then(|| (lines.join("\n"), None))
        }
        "wordnet" | "sense" | "noun" | "verb" | "adjective" | "adverb" => {
            senses(&entry, command, number)
        }
        "example" => {
            for (index, pos, example) in examples(&entry).into_iter().take(6) {
                lines.push(format!("{index} · {pos} · “{}”", concise(example, 180)));
            }
            attributed(lines, "WordNet")
        }
        "consensus" => {
            let relations = thesaurus::Thesaurus::from_lookup(&entry, false);
            for (label, group, other) in [
                ("Synonym", &relations.synonyms, &relations.antonyms),
                ("Antonym", &relations.antonyms, &relations.synonyms),
            ] {
                for term in group
                    .terms
                    .iter()
                    .filter(|word| {
                        group.sources_for(word).len() >= 2 && other.sources_for(word).is_empty()
                    })
                    .take(10)
                {
                    lines.push(format!(
                        "{label} · {term} — {}",
                        group.sources_for(term).join(", ")
                    ));
                }
            }
            (!lines.is_empty()).then(|| (lines.join("\n"), None))
        }
        "forms" => {
            let mut wiki = entry.wiktionary;
            if entry.is_inflection && wiki.as_ref().is_none_or(|e| e.forms.is_empty()) {
                wiki = wiktionary::lookup_preferred(&entry.lemma);
            }
            let wiki = wiki?;
            let (forms, source) = choices(
                wiki.forms
                    .iter()
                    .filter(|word| !word.eq_ignore_ascii_case(&wiki.word)),
                "Wiktionary",
            )?;
            Some((format!("{} · {forms}", wiki.word), source))
        }
        "hypernyms" => choices(entry.senses.iter().flat_map(|s| &s.hypernyms), "WordNet"),
        "related" => related(&entry),
        "wiktionary" => {
            let wiki = entry.wiktionary?;
            lines.push(wiki_title(&wiki));
            lines.extend(wiki.definitions.iter().take(6).map(|s| concise(s, 200)));
            add(&mut lines, "Forms", &list(&wiki.forms, 12));
            add(&mut lines, "Synonyms", &list(&wiki.synonyms, 12));
            add(&mut lines, "Antonyms", &list(&wiki.antonyms, 12));
            attributed(lines, "Wiktionary")
        }
        "webster" | "webster1828" => {
            let (word, source, texts) = if command == "webster" {
                let record = entry.webster.as_ref()?;
                (&record.word, WEBSTER, webster_texts(&record.entries))
            } else {
                let record = entry.webster1828.as_ref()?;
                (&record.word, EARLY, early_texts(&record.entries))
            };
            for (i, text) in texts.into_iter().enumerate() {
                lines.push(format!("{word} · {}. {text}", i + 1));
            }
            attributed(lines, source)
        }
        "fallows" => {
            let record = entry.fallows?;
            for sense in record.senses {
                let label = heading(&record.word, sense.part_of_speech.as_deref());
                add(
                    &mut lines,
                    &format!("{label} · Synonyms"),
                    &list(sense.synonyms, 24),
                );
                add(
                    &mut lines,
                    &format!("{label} · Antonyms"),
                    &list(sense.antonyms, 24),
                );
                add(&mut lines, "See", &list(sense.references, 8));
            }
            attributed(lines, FALLOWS)
        }
        "ordway" => {
            let record = entry.ordway?;
            for sense in record.senses {
                let label = heading(&record.word, sense.part_of_speech.as_deref());
                for (relation, groups) in
                    [("Synonyms", sense.synonyms), ("Antonyms", sense.antonyms)]
                {
                    let groups = groups
                        .into_iter()
                        .map(|group| list(group, 12))
                        .collect::<Vec<_>>();
                    add(
                        &mut lines,
                        &format!("{label} · {relation}"),
                        &groups.join(" / "),
                    );
                }
                add(&mut lines, "See", &list(sense.references, 8));
            }
            attributed(lines, ORDWAY)
        }
        "roget" => {
            for concept in &entry.roget {
                lines.push(concept_line(concept, &entry, 12));
            }
            attributed(lines, ROGET)
        }
        _ => definitions(&entry)
            .into_iter()
            .next()
            .map(|(text, source)| (text, Some(source)))
            .or_else(|| entry.name_info.map(name_answer)),
    }
}

// A WordNet example belongs to the whole synset. Prefer examples that
// use the requested spelling or lemma over examples of a different member.
fn examples(entry: &LookupResult) -> Vec<(usize, &'static str, &str)> {
    let mut seen = HashSet::new();
    let mut examples = Vec::new();
    for (i, sense) in entry.senses.iter().enumerate() {
        for example in &sense.examples {
            if !example.is_empty() && seen.insert(example) {
                examples.push((i + 1, sense.pos.as_str(), example.as_str()));
            }
        }
    }
    let query = entry.query.to_lowercase();
    examples.sort_by_cached_key(|(_, _, example)| {
        let lower = example.to_lowercase();
        !lower
            .split(|c: char| !c.is_alphabetic())
            .any(|word| word == query || word == entry.lemma)
    });
    examples
}

fn heading(word: &str, pos: Option<&str>) -> String {
    pos.map_or_else(|| word.to_owned(), |pos| format!("{word} ({pos})"))
}

fn wiki_title(wiki: &WiktionaryEntry) -> String {
    let mut title = wiki.word.clone();
    if !wiki.parts_of_speech.is_empty() {
        title.push_str(&format!(" ({})", wiki.parts_of_speech.join(", ")));
    }
    if let Some(ipa) = &wiki.pronunciation {
        title.push_str(&format!(" · {ipa}"));
    }
    title
}

fn webster_texts(entries: &[String]) -> Vec<String> {
    entries
        .iter()
        .flat_map(|e| dictionary::webster_definitions(e))
        .take(5)
        .map(|text| concise(text, 260))
        .collect()
}

fn early_texts(entries: &[String]) -> Vec<String> {
    // In 1828 a headword and its pronunciation often occupy the entire
    // first paragraph. Keep standalone unnumbered glosses as well.
    let mut texts = Vec::new();
    for entry in entries {
        let mut paragraphs = entry.split("\n\n").map(str::trim).filter(|p| !p.is_empty());
        let Some(first) = paragraphs.next() else {
            continue;
        };
        let body = first.rsplit_once(']').map_or("", |(_, body)| body.trim());
        if !body.is_empty() {
            texts.push(concise(body, 260));
        }
        for (i, paragraph) in paragraphs.enumerate() {
            if let Some((n, definition)) = paragraph.split_once(". ")
                && n.parse::<usize>().is_ok()
            {
                texts.push(concise(definition, 260));
            } else if i == 0 && body.is_empty() {
                texts.push(concise(paragraph, 260));
            }
            if texts.len() >= 5 {
                return texts;
            }
        }
        if texts.is_empty() {
            texts.push(concise(first, 260));
        }
    }
    texts
}

fn definitions(entry: &LookupResult) -> Vec<(String, &'static str)> {
    let mut rows = Vec::new();
    if let Some(sense) = entry.senses.iter().find(|s| !s.definition.is_empty()) {
        rows.push((
            format!(
                "{} · {} · {}",
                entry.lemma,
                sense.pos.as_str(),
                concise(&sense.definition, 260)
            ),
            "WordNet",
        ));
    }
    if let Some(wiki) = &entry.wiktionary
        && let Some(text) = wiki.definitions.first()
    {
        rows.push((
            format!("{} · {}", wiki_title(wiki), concise(text, 260)),
            "Wiktionary",
        ));
    }
    if let Some(record) = &entry.webster
        && let Some(text) = webster_texts(&record.entries).first()
    {
        rows.push((format!("{} · {text}", record.word), WEBSTER));
    }
    if let Some(record) = &entry.webster1828
        && let Some(text) = early_texts(&record.entries).first()
    {
        rows.push((format!("{} · {text}", record.word), EARLY));
    }
    rows
}

fn senses(entry: &LookupResult, command: &str, number: Option<usize>) -> Option<Answer> {
    let mut lines = Vec::new();
    let mut matched = 0;
    for (index, sense) in entry.senses.iter().enumerate() {
        if number.is_some_and(|n| n != index + 1)
            || (!matches!(command, "wordnet" | "sense")
                && !sense.pos.as_str().eq_ignore_ascii_case(command))
        {
            continue;
        }
        matched += 1;
        if matched > 8 {
            continue;
        }
        lines.push(format!(
            "{}. {} · {} · {}",
            index + 1,
            entry.lemma,
            sense.pos.as_str(),
            concise(&sense.definition, 240)
        ));
        if number.is_some() {
            sense_details(&mut lines, entry, sense);
        }
    }
    if matched > 8 {
        lines.push(format!(
            "Showing 8 of {matched}. Use /sense followed by a number and {} for details.",
            entry.query
        ));
    }
    if matched == 0 && number.is_some() && !entry.senses.is_empty() {
        lines.push(format!(
            "Choose a sense from 1 to {} for “{}”.",
            entry.senses.len(),
            entry.lemma
        ));
    }
    attributed(lines, "WordNet")
}

fn sense_details(lines: &mut Vec<String>, entry: &LookupResult, sense: &SynsetEntry) {
    for example in sense.examples.iter().take(3) {
        lines.push(format!("“{}”", concise(example, 180)));
    }
    let words = sense
        .words
        .iter()
        .filter(|w| !w.eq_ignore_ascii_case(&entry.lemma));
    add(lines, "Synonyms", &list(words, 12));
    add(lines, "Similar", &list(&sense.similar, 12));
    add(lines, "Antonyms", &list(&sense.antonyms, 12));
    add(lines, "Categories", &list(&sense.hypernyms, 12));
}

fn concept_line(concept: &RogetConcept, entry: &LookupResult, limit: usize) -> String {
    let key = if concept
        .terms
        .iter()
        .any(|s| s.eq_ignore_ascii_case(&entry.query))
    {
        &entry.query
    } else {
        &entry.lemma
    };
    let terms = concept.related_terms(key, limit);
    format!(
        "{}. {} · {}",
        concept.number,
        concept.title,
        terms.join(", ")
    )
}

fn related(entry: &LookupResult) -> Option<Answer> {
    let mut lines = Vec::new();
    add(
        &mut lines,
        "WordNet categories",
        &list(entry.senses.iter().flat_map(|s| &s.hypernyms), 16),
    );
    add(
        &mut lines,
        "WordNet similar words",
        &list(entry.senses.iter().flat_map(|s| &s.similar), 12),
    );
    for concept in entry.roget.iter().take(4) {
        add(&mut lines, ROGET, &concept_line(concept, entry, 8));
    }
    if let Some(record) = &entry.webster1828 {
        let glosses = thesaurus::short_glosses(&record.entries);
        add(&mut lines, "Webster’s 1828 glosses", &list(glosses, 12));
    }
    (!lines.is_empty()).then(|| (lines.join("\n"), None))
}

fn overview(term: &str, entry: Option<&LookupResult>) -> Option<Answer> {
    let mut lines = Vec::new();
    if let Some(entry) = entry {
        for (text, source) in definitions(entry) {
            add(&mut lines, source, &concise(&text, 180));
        }
        if let Some((_, _, example)) = examples(entry).first() {
            add(
                &mut lines,
                "WordNet example",
                &format!("“{}”", concise(example, 150)),
            );
        }
        if let Some(wiki) = &entry.wiktionary {
            add(&mut lines, "Wiktionary forms", &list(&wiki.forms, 8));
        }
        let relations = thesaurus::Thesaurus::from_lookup(entry, false);
        for (label, group, other) in [
            ("Synonyms", &relations.synonyms, &relations.antonyms),
            ("Antonyms", &relations.antonyms, &relations.synonyms),
        ] {
            let terms: Vec<_> = group
                .terms
                .iter()
                .filter(|word| other.sources_for(word).is_empty())
                .take(10)
                .collect();
            if !terms.is_empty() {
                let sources = group
                    .sources
                    .iter()
                    .filter(|s| terms.iter().any(|t| group.sources_for(t).contains(s)));
                lines.push(format!(
                    "{label} · {} — {}",
                    list(&terms, 10),
                    list(sources, 8)
                ));
            }
        }
        if let Some(concept) = entry.roget.first() {
            add(&mut lines, ROGET, &concept_line(concept, entry, 8));
        }
        if let Some(name) = &entry.name_info {
            add(&mut lines, "Names", &name_answer(name.clone()).0);
        }
    }
    if let Some(counts) = sounds::syllables(term) {
        add(&mut lines, "CMUdict", &counts);
    }
    let (rhymes, credit) = scrupulous_suggest::cmudict::rhymes(term, 6);
    if !rhymes.is_empty() {
        lines.push(format!("Rhymes · {} — {credit}", rhymes.join(", ")));
    }
    if dict::moby_contains(&term.to_lowercase()) {
        add(&mut lines, "Moby word list", term);
    }
    (!lines.is_empty()).then(|| (lines.join("\n"), None))
}
