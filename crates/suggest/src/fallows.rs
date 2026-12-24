//! Offline synonym and antonym lists from Samuel Fallows’ 1898 dictionary.

use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct FallowsSense {
    pub part_of_speech: Option<String>,
    pub synonyms: Vec<String>,
    pub antonyms: Vec<String>,
    pub references: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct FallowsEntry {
    pub word: String,
    pub senses: Vec<FallowsSense>,
}

type Index = BTreeMap<String, FallowsEntry>;

fn index(key: &str) -> Option<&'static Index> {
    macro_rules! shards {
        ($($letter:ident),* $(,)?) => { [$(include_bytes!(concat!("../assets/fallows1898/index/", stringify!($letter), ".zlib")) as &[u8]),*] };
    }
    const SHARDS: [&[u8]; 27] = shards!(
        a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p, q, r, s, t, u, v, w, x, y, z, other
    );
    static CACHE: [OnceLock<Option<Index>>; 27] = [const { OnceLock::new() }; 27];
    let bucket = match key.bytes().next()? {
        letter @ b'a'..=b'z' => usize::from(letter - b'a'),
        _ => 26,
    };
    CACHE[bucket]
        .get_or_init(|| {
            let bytes = miniz_oxide::inflate::decompress_to_vec_zlib(SHARDS[bucket]).ok()?;
            serde_json::from_slice(&bytes).ok()
        })
        .as_ref()
}

fn normalize(word: &str) -> String {
    word.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
        .replace('’', "'")
}

fn raw_lookup(key: &str) -> Option<&'static FallowsEntry> {
    index(key)?.get(key)
}

/// Look up a headword, resolving references when the target explicitly lists it.
pub fn lookup(query: &str) -> Option<FallowsEntry> {
    let key = normalize(query);
    let mut entry = raw_lookup(&key)?.clone();
    for sense in &mut entry.senses {
        if !sense.synonyms.is_empty() || !sense.antonyms.is_empty() {
            continue;
        }
        for reference in &sense.references {
            let Some(target) = raw_lookup(reference) else {
                continue;
            };
            for target_sense in &target.senses {
                let (synonyms, antonyms) = if target_sense.synonyms.contains(&key) {
                    (&target_sense.synonyms, &target_sense.antonyms)
                } else if target_sense.antonyms.contains(&key) {
                    (&target_sense.antonyms, &target_sense.synonyms)
                } else {
                    continue;
                };
                let related = if target_sense.synonyms.contains(&key) {
                    &mut sense.synonyms
                } else {
                    &mut sense.antonyms
                };
                if !related.contains(reference) {
                    related.push(reference.clone());
                }
                for (source, destination) in [
                    (synonyms, &mut sense.synonyms),
                    (antonyms, &mut sense.antonyms),
                ] {
                    for term in source {
                        if term != &key && !destination.contains(term) {
                            destination.push(term.clone());
                        }
                    }
                }
            }
        }
    }
    Some(entry)
}

/// Return alphabetized completions from the matching letter list.
pub fn suggest(prefix: &str, limit: usize) -> Vec<String> {
    let key = normalize(prefix);
    if key.is_empty() || limit == 0 {
        return Vec::new();
    }
    let Some(index) = index(&key) else {
        return Vec::new();
    };
    index
        .range(key.clone()..)
        .map(|(word, _)| word)
        .take_while(|word| word.starts_with(&key))
        .take(limit)
        .cloned()
        .collect()
}

impl FallowsEntry {
    fn terms(&self, antonyms: bool) -> Vec<String> {
        let mut seen = HashSet::new();
        self.senses
            .iter()
            .flat_map(|sense| {
                if antonyms {
                    &sense.antonyms
                } else {
                    &sense.synonyms
                }
            })
            .filter(|term| seen.insert((*term).clone()))
            .cloned()
            .collect()
    }

    pub fn synonyms(&self) -> Vec<String> {
        self.terms(false)
    }

    pub fn antonyms(&self) -> Vec<String> {
        self.terms(true)
    }
}
