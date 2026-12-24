//! Offline lookups over Webster's 1828 American Dictionary of the English Language.

use crate::dictionary_shard::{Dictionary, dictionary_shards};
use serde::Deserialize;

const DICTIONARY: Dictionary = dictionary_shards!("webster1828");

/// The definitions associated with a Webster 1828 headword.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Webster1828Entry {
    pub word: String,
    #[serde(default)]
    pub entries: Vec<String>,
}

/// Look up an exact headword, ignoring case.
pub fn lookup(query: &str) -> Option<Webster1828Entry> {
    let query = query.trim();
    if query.is_empty() {
        return None;
    }
    DICTIONARY.lookup(query, 1)?.into_iter().next()
}

/// Return alphabetized completions from the corresponding letter list.
pub fn suggest(prefix: &str, max: usize) -> Vec<String> {
    let prefix = prefix.trim();
    if prefix.is_empty() || max == 0 {
        return Vec::new();
    }
    DICTIONARY.suggest(prefix, max)
}
