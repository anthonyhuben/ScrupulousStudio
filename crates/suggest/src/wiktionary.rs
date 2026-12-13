//! Offline lookups over the compact English Wiktionary dataset.

use crate::dictionary_shard::{Dictionary, dictionary_shards};
use serde::Deserialize;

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
    let query = query.trim();
    if query.is_empty() || query.chars().any(char::is_whitespace) {
        return None;
    }
    let mut entries = DICTIONARY.lookup(query, usize::MAX)?.into_iter();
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
