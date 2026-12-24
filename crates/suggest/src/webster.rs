//! Offline lookups over Webster's Revised Unabridged Dictionary (1913).

use crate::dictionary_shard::{Dictionary, dictionary_shards};
use serde::Deserialize;

const DICTIONARY: Dictionary = dictionary_shards!("webster1913");

/// One or more Webster 1913 text entries for a headword.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct WebsterEntry {
    pub word: String,
    #[serde(default)]
    pub entries: Vec<String>,
}

/// Look up an exact headword in the bundled 1913 dictionary.
pub fn lookup(query: &str) -> Option<WebsterEntry> {
    let query = query.trim();
    if query.is_empty() {
        return None;
    }
    DICTIONARY.lookup(query, 1)?.into_iter().next()
}

/// Return matching headwords from a sorted first-letter shard.
pub fn suggest(prefix: &str, max: usize) -> Vec<String> {
    let prefix = prefix.trim();
    if prefix.is_empty() || max == 0 {
        return Vec::new();
    }
    DICTIONARY.suggest(prefix, max)
}

#[cfg(test)]
mod tests {
    use super::{lookup, suggest};

    #[test]
    fn lookup_and_completion_preserve_multiword_headwords() {
        let entry = lookup(" ABIES MAGNIFICA ");
        assert!(
            entry.is_some_and(|entry| {
                entry.word == "Abies magnifica" && !entry.entries.is_empty()
            })
        );
        assert_eq!(suggest("abies m", 2), ["Abies magnifica"]);
    }
}
