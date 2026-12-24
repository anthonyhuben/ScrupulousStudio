//! Offline synonym and antonym lists from Edith B. Ordway’s 1913 dictionary.

use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct OrdwaySense {
    pub part_of_speech: Option<String>,
    /// Semicolon separated groups in the original entry.
    pub synonyms: Vec<Vec<String>>,
    pub antonyms: Vec<Vec<String>>,
    pub references: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct OrdwayEntry {
    pub word: String,
    pub senses: Vec<OrdwaySense>,
}

type Index = BTreeMap<String, OrdwayEntry>;

fn index(key: &str) -> Option<&'static Index> {
    macro_rules! shards {
        ($($letter:ident),* $(,)?) => { [$(include_bytes!(concat!("../assets/ordway1913/index/", stringify!($letter), ".zlib")) as &[u8]),*] };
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

fn raw_lookup(key: &str) -> Option<&'static OrdwayEntry> {
    index(key)?.get(key)
}

/// Look up a headword and follow explicit spelling references once.
pub fn lookup(query: &str) -> Option<OrdwayEntry> {
    let mut entry = raw_lookup(&normalize(query))?.clone();
    for sense in &mut entry.senses {
        if !sense.synonyms.is_empty() || !sense.antonyms.is_empty() {
            continue;
        }
        for reference in &sense.references {
            if let Some(target) = raw_lookup(reference) {
                for target_sense in &target.senses {
                    sense.synonyms.extend(target_sense.synonyms.clone());
                    sense.antonyms.extend(target_sense.antonyms.clone());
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

impl OrdwayEntry {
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
            .flatten()
            .filter(|term| *term != &self.word && seen.insert((*term).clone()))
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
