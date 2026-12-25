//! Offline concept lookup for the 1911 Roget thesaurus.
//!
//! Concepts collect related words and phrases across senses and parts of speech.
//! They should not be treated as interchangeable synonyms.

use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

/// A numbered concept and its associated words and phrases.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct RogetConcept {
    pub number: usize,
    pub title: String,
    pub terms: Vec<String>,
}

type WordIndex = HashMap<String, Vec<usize>>;

fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Option<T> {
    let decoded = miniz_oxide::inflate::decompress_to_vec_zlib(bytes).ok()?;
    serde_json::from_slice(&decoded).ok()
}

fn concepts() -> Option<&'static Vec<RogetConcept>> {
    static CONCEPTS: OnceLock<Option<Vec<RogetConcept>>> = OnceLock::new();
    CONCEPTS
        .get_or_init(|| decode(include_bytes!("../assets/roget1911/concepts.zlib")))
        .as_ref()
}

/// Look up a numbered concept in the 1911 edition.
pub fn concept(number: usize) -> Option<RogetConcept> {
    concepts()?
        .iter()
        .find(|concept| concept.number == number)
        .cloned()
}

fn word_index(key: &str) -> Option<&'static WordIndex> {
    macro_rules! shards {
        ($($letter:ident),* $(,)?) => { [$(include_bytes!(concat!("../assets/roget1911/index/", stringify!($letter), ".zlib")) as &[u8]),*] };
    }
    const SHARDS: [&[u8]; 27] = shards!(
        a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p, q, r, s, t, u, v, w, x, y, z, other
    );
    static CACHE: [OnceLock<Option<WordIndex>>; 27] = [const { OnceLock::new() }; 27];
    let bucket = match key.bytes().next()? {
        letter @ b'a'..=b'z' => usize::from(letter - b'a'),
        _ => 26,
    };
    CACHE[bucket]
        .get_or_init(|| decode(SHARDS[bucket]))
        .as_ref()
}

/// Find concepts containing an exact word or phrase, prioritizing title matches.
pub fn lookup(query: &str, limit: usize) -> Vec<RogetConcept> {
    let key = query
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .replace('’', "'");
    if key.is_empty() || limit == 0 {
        return Vec::new();
    }
    let Some(index) = word_index(&key) else {
        return Vec::new();
    };
    let Some(ids) = index.get(&key) else {
        return Vec::new();
    };
    let Some(records) = concepts() else {
        return Vec::new();
    };
    let mut concepts: Vec<_> = ids.iter().filter_map(|&id| records.get(id)).collect();
    concepts.sort_by_key(|concept| {
        let title_match = concept.title.eq_ignore_ascii_case(&key);
        let position = concept
            .terms
            .iter()
            .position(|term| term.eq_ignore_ascii_case(&key))
            .unwrap_or(usize::MAX);
        (!title_match, concept.number, position)
    });
    concepts.into_iter().take(limit).cloned().collect()
}

/// Return alphabetized completions from the prefix's word-list shard.
pub fn suggest(prefix: &str, limit: usize) -> Vec<String> {
    let prefix = prefix.trim().to_lowercase().replace('’', "'");
    if prefix.is_empty() || limit == 0 {
        return Vec::new();
    }
    let Some(index) = word_index(&prefix) else {
        return Vec::new();
    };
    let mut words: Vec<_> = index
        .keys()
        .filter(|word| word.starts_with(&prefix))
        .cloned()
        .collect();
    words.sort();
    words.truncate(limit);
    words
}

impl RogetConcept {
    /// Show nearby entries first while keeping the concept's original ordering.
    pub fn related_terms(&self, query: &str, limit: usize) -> Vec<&str> {
        let query = query.trim().to_lowercase().replace('’', "'");
        let position = self
            .terms
            .iter()
            .position(|term| term.to_lowercase() == query);
        let mut terms: Vec<_> = self
            .terms
            .iter()
            .enumerate()
            .filter(|(_, term)| term.to_lowercase() != query)
            .collect();
        if let Some(position) = position {
            terms.sort_by_key(|(index, _)| index.abs_diff(position));
        }
        terms
            .into_iter()
            .take(limit)
            .map(|(_, term)| term.as_str())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concept_lookup_is_case_insensitive_and_bounded() {
        let concepts = lookup("  BEAUTIFUL ", 3);
        assert!(concepts.iter().any(|c| c.title == "Beauty"));
        assert!(
            concepts[0]
                .related_terms("beautiful", 5)
                .iter()
                .all(|t| !t.eq_ignore_ascii_case("beautiful"))
        );
        assert!(lookup("not-a-real-roget-word-123", 5).is_empty());
        assert!(lookup("love", 0).is_empty());
        assert_eq!(lookup("existence", 1)[0].number, 1);
        assert!(suggest("beauti", 5).iter().any(|word| word == "beautiful"));
    }

    #[test]
    fn bundled_index_references_valid_concepts() {
        let Some(records) = concepts() else {
            assert!(false, "invalid bundled concepts");
            return;
        };
        assert_eq!(records.len(), 1000);
        for letter in 'a'..='z' {
            let Some(index) = word_index(&letter.to_string()) else {
                assert!(false, "invalid word shard");
                return;
            };
            assert!(index.values().flatten().all(|&id| id < records.len()));
        }
    }
}
