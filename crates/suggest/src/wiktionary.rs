//! Offline lookups over the compact English Wiktionary dataset.

use crate::dictionary_shard::{Dictionary, dictionary_shards};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

const DICTIONARY: Dictionary = dictionary_shards!("wiktionary/english");

/// Definitions and lexical metadata for a Wiktionary headword.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct WiktionaryEntry {
    #[serde(rename = "")]
    pub word: String,
    #[serde(default, rename = "p")]
    pub parts_of_speech: Vec<String>,
    #[serde(default, rename = "d")]
    pub definitions: Vec<String>,
    #[serde(default, rename = "f")]
    pub forms: Vec<String>,
    #[serde(default, rename = "s")]
    pub synonyms: Vec<String>,
    #[serde(default, rename = "n")]
    pub antonyms: Vec<String>,
    #[serde(default, rename = "i")]
    pub pronunciation: Option<String>,
}

fn extend_unique(target: &mut Vec<String>, source: Vec<String>) {
    let mut seen: std::collections::HashSet<String> =
        target.iter().map(|value| value.to_lowercase()).collect();
    for value in source {
        if seen.insert(value.to_lowercase()) {
            target.push(value);
        }
    }
}

fn merge_entry(target: &mut WiktionaryEntry, source: WiktionaryEntry) {
    extend_unique(&mut target.parts_of_speech, source.parts_of_speech);
    extend_unique(&mut target.definitions, source.definitions);
    extend_unique(&mut target.forms, source.forms);
    extend_unique(&mut target.synonyms, source.synonyms);
    extend_unique(&mut target.antonyms, source.antonyms);
    if target.pronunciation.is_none() {
        target.pronunciation = source.pronunciation;
    }
}

/// Query an exact word from the compact dictionary. Case variants are combined.
pub fn lookup(query: &str) -> Option<WiktionaryEntry> {
    lookup_ordered(query, false)
}

/// Prefer the requested capitalization for definitions and pronunciation,
/// keeping the remaining case variants as additional senses.
pub fn lookup_preferred(query: &str) -> Option<WiktionaryEntry> {
    lookup_ordered(query, true)
}

fn lookup_ordered(query: &str, prefer_case: bool) -> Option<WiktionaryEntry> {
    let query = query.trim();
    if query.is_empty() || query.chars().any(char::is_whitespace) {
        return None;
    }
    let mut entries: Vec<WiktionaryEntry> = DICTIONARY.lookup(query, usize::MAX)?;
    if prefer_case {
        let lower = query.to_lowercase();
        entries.sort_by_key(|entry| (entry.word != query, entry.word != lower));
    }
    let mut entries = entries.into_iter();
    let mut result = entries.next()?;
    for entry in entries {
        merge_entry(&mut result, entry);
    }
    Some(result)
}

/// Return matching headwords from a sorted first-letter shard.
pub fn suggest(prefix: &str, max: usize) -> Vec<String> {
    let prefix = prefix.trim();
    if prefix.is_empty() || max == 0 || prefix.chars().any(char::is_whitespace) {
        return Vec::new();
    }
    DICTIONARY.suggest(prefix, max)
}

/// Words whose recorded pronunciation shares a stressed ending with the query.
pub fn rhymes(word: &str, max: usize) -> Vec<&'static str> {
    if max == 0 || word.is_empty() || !word.chars().all(char::is_alphabetic) {
        return Vec::new();
    }
    static INDEX: OnceLock<HashMap<&'static str, Vec<&'static str>>> = OnceLock::new();
    let index = INDEX.get_or_init(|| {
        let bytes = include_bytes!("../assets/wiktionary/rhymes.zlib");
        let text = miniz_oxide::inflate::decompress_to_vec_zlib(bytes)
            .ok()
            .and_then(|bytes| String::from_utf8(bytes).ok())
            .unwrap_or_default();
        let mut index = HashMap::<_, Vec<_>>::new();
        for group in text.leak().lines() {
            for member in group.split('\t') {
                index.entry(member).or_default().push(group);
            }
        }
        index
    });
    let word = word.to_lowercase();
    let mut seen = HashSet::new();
    index
        .get(word.as_str())
        .into_iter()
        .flatten()
        .flat_map(|group| group.split('\t'))
        .filter(|candidate| *candidate != word && seen.insert(*candidate))
        .take(max)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{lookup, suggest};

    #[test]
    fn prefix_and_exact_lookups_cross_definition_block_boundaries() {
        assert_eq!(
            suggest(" ABSURD ", 4),
            ["absurd", "absurda", "absurder", "absurdest"]
        );
        for word in ["absurd", "absurda", "A\"H"] {
            assert_eq!(lookup(word).map(|entry| entry.word), Some(word.to_owned()));
        }
    }

    #[test]
    fn case_variants_share_an_exact_lookup_and_one_completion() {
        let upper = lookup("A");
        assert!(
            upper
                .as_ref()
                .is_some_and(|entry| entry.definitions.len() > 1)
        );
        assert_eq!(upper, lookup("a"));
        assert_eq!(suggest("a", 2), ["A", "A\"H"]);
        assert!(lookup("two words").is_none());
        assert!(suggest("a", 0).is_empty());
    }
}
