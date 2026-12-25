//! Offline North American pronunciation lookups from the bundled CMUdict indexes.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

type Groups = HashMap<&'static str, Vec<&'static str>>;

fn decode(bytes: &'static [u8]) -> &'static str {
    miniz_oxide::inflate::decompress_to_vec_zlib(bytes)
        .ok()
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .unwrap_or_default()
        .leak()
}

fn group_index(text: &'static str) -> Groups {
    let mut index = Groups::new();
    for group in text.lines() {
        for word in group.split('\t') {
            index.entry(word).or_default().push(group);
        }
    }
    index
}

fn keyed_group_index(text: &'static str) -> Groups {
    let mut index = Groups::new();
    for row in text.lines() {
        let Some((_, group)) = row.split_once('\t') else {
            continue;
        };
        for word in group.split('\t') {
            index.entry(word).or_default().push(group);
        }
    }
    index
}

fn cmu_rhyme_index() -> &'static Groups {
    static INDEX: OnceLock<Groups> = OnceLock::new();
    INDEX.get_or_init(|| group_index(decode(include_bytes!("../assets/cmudict/rhymes.zlib"))))
}

fn wiktionary_rhyme_index() -> &'static Groups {
    static INDEX: OnceLock<Groups> = OnceLock::new();
    INDEX.get_or_init(|| group_index(decode(include_bytes!("../assets/wiktionary/rhymes.zlib"))))
}

fn homophone_index() -> &'static Groups {
    static INDEX: OnceLock<Groups> = OnceLock::new();
    INDEX.get_or_init(|| group_index(decode(include_bytes!("../assets/cmudict/homophones.zlib"))))
}

fn alliteration_index() -> &'static Groups {
    static INDEX: OnceLock<Groups> = OnceLock::new();
    INDEX.get_or_init(|| {
        keyed_group_index(decode(include_bytes!(
            "../assets/cmudict/alliteration.zlib"
        )))
    })
}

fn near_rhyme_index() -> &'static Groups {
    static INDEX: OnceLock<Groups> = OnceLock::new();
    INDEX.get_or_init(|| {
        keyed_group_index(decode(include_bytes!("../assets/cmudict/near-rhymes.zlib")))
    })
}

fn syllable_index() -> &'static HashMap<&'static str, Vec<u8>> {
    static INDEX: OnceLock<HashMap<&'static str, Vec<u8>>> = OnceLock::new();
    INDEX.get_or_init(|| {
        let text = decode(include_bytes!("../assets/cmudict/syllables.zlib"));
        let mut syllables = HashMap::new();
        for row in text.lines() {
            let Some((word, counts)) = row.split_once('\t') else {
                continue;
            };
            let counts = counts
                .split(',')
                .filter_map(|count| count.parse().ok())
                .collect::<Vec<_>>();
            if !counts.is_empty() {
                syllables.insert(word, counts);
            }
        }
        syllables
    })
}

fn indexed_words<'a>(index: &'a Groups, word: &str) -> impl Iterator<Item = &'static str> + 'a {
    index
        .get(word)
        .into_iter()
        .flatten()
        .flat_map(|group| group.split('\t'))
}

/// Return common and alternate perfect rhymes, ranked by agreement and familiarity.
pub fn rhymes(word: &str, max: usize) -> (Vec<&'static str>, &'static str) {
    rhymes_with_syllables(word, max, None)
}

/// Apply a CMUdict syllable constraint before ranking and attribution, so
/// less common matches are not lost when the first page has a different meter.
pub fn rhymes_with_syllables(
    word: &str,
    max: usize,
    count: Option<u8>,
) -> (Vec<&'static str>, &'static str) {
    if max == 0 || word.is_empty() || !word.chars().all(char::is_alphabetic) {
        return (Vec::new(), "CMUdict · Wiktionary");
    }
    let word = word.to_lowercase();
    let mut candidates = HashMap::<&str, u8>::new();
    for candidate in indexed_words(cmu_rhyme_index(), &word) {
        if candidate != word {
            *candidates.entry(candidate).or_default() |= 1;
        }
    }
    for candidate in indexed_words(wiktionary_rhyme_index(), &word) {
        if candidate != word {
            *candidates.entry(candidate).or_default() |= 2;
        }
    }
    if let Some(count) = count {
        candidates.retain(|candidate, _| {
            syllable_counts(candidate).is_some_and(|counts| counts.contains(&count))
        });
    }
    let mut candidates = candidates.into_iter().collect::<Vec<_>>();
    candidates.sort_unstable_by_key(|(candidate, sources)| {
        (
            sources.count_ones() != 2,
            !crate::dict::moby_contains(candidate),
            candidate.chars().count(),
            *candidate,
        )
    });
    let candidates = candidates.into_iter().take(max).collect::<Vec<_>>();
    let source_bits = candidates
        .iter()
        .fold(0, |sources, (_, candidate_sources)| {
            sources | candidate_sources
        });
    let source = match source_bits {
        1 => "CMUdict",
        2 => "Wiktionary",
        _ => "CMUdict · Wiktionary",
    };
    (
        candidates
            .into_iter()
            .map(|(candidate, _)| candidate)
            .collect(),
        source,
    )
}

/// Return words with one or more identical North American pronunciations.
pub fn homophones(word: &str, max: usize) -> Vec<&'static str> {
    if max == 0 || word.is_empty() || !word.chars().all(char::is_alphabetic) {
        return Vec::new();
    }
    let word = word.to_lowercase();
    let mut seen = HashSet::new();
    indexed_words(homophone_index(), &word)
        .filter(|candidate| *candidate != word && seen.insert(*candidate))
        .take(max)
        .collect()
}

/// Return words that share the query's initial North American phoneme.
pub fn alliterative(word: &str, max: usize) -> Vec<&'static str> {
    if max == 0 || word.is_empty() || !word.chars().all(char::is_alphabetic) {
        return Vec::new();
    }
    let word = word.to_lowercase();
    let mut seen = HashSet::new();
    indexed_words(alliteration_index(), &word)
        .filter(|candidate| *candidate != word && seen.insert(*candidate))
        .take(max)
        .collect()
}

/// Return approximate rhymes with the same syllable count and final consonants.
pub fn near_rhymes(word: &str, max: usize) -> Vec<&'static str> {
    if max == 0 || word.is_empty() || !word.chars().all(char::is_alphabetic) {
        return Vec::new();
    }
    let word = word.to_lowercase();
    let exact: HashSet<_> = indexed_words(cmu_rhyme_index(), &word)
        .chain(indexed_words(wiktionary_rhyme_index(), &word))
        .collect();
    let mut candidates: Vec<_> = indexed_words(near_rhyme_index(), &word)
        .filter(|candidate| *candidate != word && !exact.contains(candidate))
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    candidates.sort_unstable_by_key(|candidate| {
        (
            !crate::dict::moby_contains(candidate),
            candidate.chars().count(),
            *candidate,
        )
    });
    candidates.truncate(max);
    candidates
}

/// Return syllable counts across alternate CMUdict pronunciations.
pub fn syllable_counts(word: &str) -> Option<&'static [u8]> {
    if word.is_empty() || !word.chars().all(char::is_alphabetic) {
        return None;
    }
    syllable_index()
        .get(word.to_lowercase().as_str())
        .map(Vec::as_slice)
}

/// Describe sound relationships between two words without ranking whole lists.
pub fn sound_links(left: &str, right: &str) -> Vec<&'static str> {
    let left = left.to_lowercase();
    let right = right.to_lowercase();
    if left == right
        || !left.chars().all(char::is_alphabetic)
        || !right.chars().all(char::is_alphabetic)
        || left.is_empty()
        || right.is_empty()
    {
        return Vec::new();
    }
    [
        ("Rhyme — CMUdict", cmu_rhyme_index()),
        ("Rhyme — Wiktionary", wiktionary_rhyme_index()),
        ("Near rhyme — CMUdict", near_rhyme_index()),
        ("Homophones — CMUdict", homophone_index()),
        ("Alliteration — CMUdict", alliteration_index()),
    ]
    .into_iter()
    .filter_map(|(label, index)| {
        indexed_words(index, &left)
            .any(|word| word == right)
            .then_some(label)
    })
    .collect()
}
