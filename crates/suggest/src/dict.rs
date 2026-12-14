//! Bundled word lists and prefix-compressed dictionary support.

use miniz_oxide::inflate::decompress_to_vec_zlib;
use std::borrow::Cow;
use std::collections::HashSet;
use std::collections::VecDeque;
use std::ops::Range;
use std::sync::{Arc, Mutex, OnceLock};

/// Sorted word list with break bitmasks.
#[derive(Clone, Debug, Default)]
pub struct Dictionary {
    words: String,
    offs: Vec<u32>,
    masks: Vec<u64>,
}

const MAGIC: &[u8] = b"DCHYPH1\n";

macro_rules! spelling_word_shards {
    ($category:literal) => {
        spelling_word_shards!($category, [A, B, C, D, E, F, G, H, I, J, K, L, M, N, O, P, Q, R, S, T, U, V, W, X, Y, Z, Other])
    };
    ($category:literal, [$($initial:ident),* $(,)?]) => {
        [$(SpellingShard::new(include_bytes!(concat!(
            env!("OUT_DIR"),
            "/",
            $category,
            "/",
            $category,
            "_",
            stringify!($initial),
            ".zlib"
        )))),*]
    };
}

const MOBY_SHARD_COUNT: usize = 27;
const MOBY_PLACES_CATEGORY: usize = 2;
const MOBY_NAMES_CATEGORY: usize = 3;
const MOBY_ACRONYMS_CATEGORY: usize = 4;
static STANDARD_WORD_SHARDS: [SpellingShard; MOBY_SHARD_COUNT] =
    spelling_word_shards!("ScrupulousWordsStandard");
static UNCENSORED_WORD_SHARDS: [SpellingShard; MOBY_SHARD_COUNT] =
    spelling_word_shards!("ScrupulousWordsUncensored");
static WIKTIONARY_WORD_SHARDS: [SpellingShard; MOBY_SHARD_COUNT] =
    spelling_word_shards!("WiktionaryWords");
static MOBY_SHARDS: [[SpellingShard; MOBY_SHARD_COUNT]; 5] = [
    spelling_word_shards!("MobyWordsSingle"),
    spelling_word_shards!("MobyWordsCompound"),
    spelling_word_shards!("MobyWordsPlaces"),
    spelling_word_shards!("MobyWordsNames"),
    spelling_word_shards!("MobyWordsAcronyms"),
];
const MAX_WORD_SHARD_CACHE_BYTES: usize = 24 * 1024 * 1024;
type WordShardCacheEntry = ((usize, usize), Arc<WordShard>, usize);

struct SpellingShard {
    compressed: &'static [u8],
    text: OnceLock<String>,
}

impl SpellingShard {
    const fn new(compressed: &'static [u8]) -> Self {
        Self {
            compressed,
            text: OnceLock::new(),
        }
    }

    fn decode(&self) -> String {
        decompress_to_vec_zlib(self.compressed)
            .ok()
            .and_then(|bytes| decode_prefixes(&bytes))
            .unwrap_or_default()
    }

    fn text(&'static self) -> &'static str {
        self.text.get_or_init(|| self.decode())
    }

    fn words(&'static self) -> Arc<WordShard> {
        // Only callers that need to borrow the full text keep it permanently.
        let text = match self.text.get() {
            Some(text) => Cow::Borrowed(text.as_str()),
            None => Cow::Owned(self.decode()),
        };
        Arc::new(WordShard::new(text))
    }
}

// Reconstruct the original bytes before validating UTF-8. A shared prefix can
// end partway through a multibyte character.
fn decode_prefixes(mut packed: &[u8]) -> Option<String> {
    let mut text = Vec::new();
    let mut previous_start = 0usize;
    while !packed.is_empty() {
        let prefix = read_length(&mut packed)?;
        let suffix_len = read_length(&mut packed)?;
        let (suffix, rest) = packed.split_at_checked(suffix_len)?;
        packed = rest;
        let prefix_end = previous_start.checked_add(prefix)?;
        if prefix_end > text.len() {
            return None;
        }
        let start = text.len();
        text.extend_from_within(previous_start..prefix_end);
        text.extend_from_slice(suffix);
        previous_start = start;
    }
    String::from_utf8(text).ok()
}

fn read_length(input: &mut &[u8]) -> Option<usize> {
    let mut length = 0u32;
    for shift in [0, 7, 14, 21, 28] {
        let (&byte, rest) = input.split_first()?;
        *input = rest;
        if shift == 28 && byte > 0x0f {
            return None;
        }
        length |= u32::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Some(length as usize);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{WordShard, decode_prefixes};
    use std::borrow::Cow;

    #[test]
    fn prefix_decoding_handles_shared_utf8_bytes_and_original_line_endings() {
        // "café\r\ncafê\ncat", with the second prefix ending inside é.
        let packed = b"\x00\x07caf\xc3\xa9\r\n\x04\x02\xaa\n\x02\x01t";
        let text = decode_prefixes(packed).unwrap_or_default();
        assert_eq!(text, "café\r\ncafê\ncat");
        let words = WordShard::new(Cow::Owned(text));
        assert_eq!(words.prefix_bounds("caf"), 0..2);
        assert_eq!(words.get(1), Some("cafê"));
        assert!(words.contains("cat"));
        assert_eq!(words.get(3), None);
    }
}

#[derive(Default)]
pub(crate) struct WordShard {
    text: Cow<'static, str>,
    offsets: Box<[u32]>,
}

impl WordShard {
    fn new(text: Cow<'static, str>) -> Self {
        let offsets = text
            .split_inclusive('\n')
            .scan(0, |start, line| {
                let offset = u32::try_from(*start).ok()?;
                *start += line.len();
                Some(offset)
            })
            .collect();
        Self { text, offsets }
    }

    fn word_at(&self, offset: u32) -> &str {
        self.text[offset as usize..].lines().next().unwrap_or("")
    }

    pub(crate) fn get(&self, index: usize) -> Option<&str> {
        Some(self.word_at(*self.offsets.get(index)?))
    }

    pub(crate) fn prefix_bounds(&self, prefix: &str) -> Range<usize> {
        let start = self
            .offsets
            .partition_point(|&offset| self.word_at(offset) < prefix);
        let end = start
            + self.offsets[start..]
                .partition_point(|&offset| self.word_at(offset).starts_with(prefix));
        start..end
    }

    fn contains(&self, word: &str) -> bool {
        self.offsets
            .binary_search_by(|&offset| self.word_at(offset).cmp(word))
            .is_ok()
    }

    fn size(&self) -> usize {
        let owned_text_bytes = match &self.text {
            Cow::Owned(text) => text.capacity(),
            Cow::Borrowed(_) => 0,
        };
        owned_text_bytes + std::mem::size_of_val(self.offsets.as_ref())
    }
}

#[derive(Default)]
struct WordShardCache {
    entries: VecDeque<WordShardCacheEntry>,
    bytes: usize,
}

fn word_shard_cache() -> &'static Mutex<WordShardCache> {
    static CACHE: OnceLock<Mutex<WordShardCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(WordShardCache::default()))
}

fn cached_word_shard(source: usize, shard: usize, data: &'static SpellingShard) -> Arc<WordShard> {
    let key = (source, shard);
    let Ok(mut cache) = word_shard_cache().lock() else {
        return data.words();
    };
    if let Some(position) = cache
        .entries
        .iter()
        .position(|(cached, _, _)| *cached == key)
        && let Some(entry) = cache.entries.remove(position)
    {
        let words = Arc::clone(&entry.1);
        cache.entries.push_back(entry);
        return words;
    }

    let words = data.words();
    let bytes = words.size();
    if bytes <= MAX_WORD_SHARD_CACHE_BYTES {
        while cache.bytes.saturating_add(bytes) > MAX_WORD_SHARD_CACHE_BYTES {
            let Some((_, _, oldest_bytes)) = cache.entries.pop_front() else {
                break;
            };
            cache.bytes = cache.bytes.saturating_sub(oldest_bytes);
        }
        cache.bytes = cache.bytes.saturating_add(bytes);
        cache.entries.push_back((key, Arc::clone(&words), bytes));
    }
    words
}

impl Dictionary {
    pub fn len(&self) -> usize {
        self.masks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.masks.is_empty()
    }

    fn word(&self, i: usize) -> &str {
        let start = self.offs.get(i).copied().unwrap_or(0) as usize;
        let end = self.offs.get(i + 1).copied().unwrap_or(0) as usize;
        self.words.get(start..end).unwrap_or("")
    }

    /// Check if an exact lowercase word exists in the dictionary.
    pub fn get(&self, word: &str) -> Option<u64> {
        let (mut lo, mut hi) = (0usize, self.len());
        while lo < hi {
            let mid = (lo + hi) / 2;
            match self.word(mid).as_bytes().cmp(word.as_bytes()) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => return self.masks.get(mid).copied(),
            }
        }
        None
    }

    /// Iterate `(word, mask)`.
    pub fn iter(&self) -> impl Iterator<Item = (&str, u64)> + '_ {
        (0..self.len()).map(|i| (self.word(i), self.masks.get(i).copied().unwrap_or(0)))
    }

    /// Deserialize dictionary from deflate-compressed bytes.
    pub fn from_bytes(data: &[u8]) -> Result<Dictionary, String> {
        let raw = miniz_oxide::inflate::decompress_to_vec(data)
            .map_err(|e| format!("spelling dictionary: inflate failed: {e:?}"))?;
        let body = raw
            .strip_prefix(MAGIC)
            .ok_or_else(|| "spelling dictionary: bad header".to_string())?;
        let mut d = Dictionary {
            words: String::with_capacity(body.len()),
            offs: vec![0],
            masks: Vec::new(),
        };
        let mut cur: Vec<u8> = Vec::new();
        let mut i = 0;
        while i < body.len() {
            let Some(&prefix_len_byte) = body.get(i) else {
                break;
            };
            let p = prefix_len_byte as usize;
            let end = body
                .get(i + 1..)
                .and_then(|slice| slice.iter().position(|&b| b == b'\n'))
                .map(|e| i + 1 + e)
                .ok_or_else(|| "spelling dictionary: truncated".to_string())?;
            if p > cur.len() {
                return Err("spelling dictionary: bad prefix".to_string());
            }
            cur.truncate(p);
            if let Some(rest) = body.get(i + 1..end) {
                cur.extend_from_slice(rest);
            }
            i = end + 1;
            let s = std::str::from_utf8(&cur)
                .map_err(|_| "spelling dictionary: bad utf-8".to_string())?;
            let (w, m) = parse_hyphenated(s);
            d.words.push_str(&w);
            d.offs.push(d.words.len() as u32);
            d.masks.push(m);
        }
        Ok(d)
    }
}

pub fn parse_hyphenated(s: &str) -> (String, u64) {
    let mut w = String::with_capacity(s.len());
    let mut m = 0u64;
    let mut n = 0;
    for c in s.chars() {
        if c == '-' {
            if n > 0 && n < 64 {
                m |= 1 << n;
            }
        } else {
            w.push(c);
            n += 1;
        }
    }
    (w, m)
}

/// Extra words loaded from both first-character ScrupulousWords shard sets.
pub fn extra_words() -> &'static HashSet<&'static str> {
    static E: OnceLock<HashSet<&'static str>> = OnceLock::new();
    E.get_or_init(|| {
        STANDARD_WORD_SHARDS
            .iter()
            .chain(UNCENSORED_WORD_SHARDS.iter())
            .flat_map(|shard| shard.text().lines())
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .collect()
    })
}

/// Spellings in ScrupulousWordsStandard, used by Modern Language completions.
pub(crate) fn standard_words() -> &'static HashSet<&'static str> {
    static WORDS: OnceLock<HashSet<&'static str>> = OnceLock::new();
    WORDS.get_or_init(|| {
        STANDARD_WORD_SHARDS
            .iter()
            .flat_map(|shard| shard.text().lines())
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect()
    })
}

/// Spellings classified in the uncensored supplemental word list.
pub fn uncensored_words() -> &'static HashSet<&'static str> {
    static WORDS: OnceLock<HashSet<&'static str>> = OnceLock::new();
    WORDS.get_or_init(|| {
        UNCENSORED_WORD_SHARDS
            .iter()
            .flat_map(|shard| shard.text().lines())
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .collect()
    })
}

fn moby_shard_index(initial: char) -> usize {
    let initial = initial.to_ascii_lowercase();
    if initial.is_ascii_lowercase() {
        (initial as usize) - ('a' as usize)
    } else {
        26
    }
}

fn moby_shard(category: usize, shard: usize) -> Arc<WordShard> {
    MOBY_SHARDS
        .get(category)
        .and_then(|shards| shards.get(shard))
        .map_or_else(Arc::default, |data| {
            cached_word_shard(category, shard, data)
        })
}

pub(crate) fn moby_word_shards_for_initial(initial: char) -> [Arc<WordShard>; 5] {
    let shard = moby_shard_index(initial);
    std::array::from_fn(|category| moby_shard(category, shard))
}

/// Return matching words from the bundled Moby lists without loading unrelated
/// first-letter shards.
pub fn moby_suggest(prefix: &str, max: usize) -> Vec<String> {
    let prefix = prefix.trim().to_lowercase();
    let Some(initial) = prefix.chars().next() else {
        return Vec::new();
    };
    let max = max.min(128);
    if max == 0 {
        return Vec::new();
    }

    let mut seen = HashSet::new();
    let mut words = Vec::new();
    for shard in moby_word_shards_for_initial(initial) {
        for index in shard.prefix_bounds(&prefix) {
            let Some(word) = shard.get(index) else {
                continue;
            };
            if seen.insert(word.to_owned()) {
                words.push(word.to_owned());
            }
        }
    }
    words.sort_unstable();
    words.truncate(max);
    words
}

/// Sorted Wiktionary spellings for a first-character shard. Each shard is
/// parsed only when the experimental Wiktionary completion list needs it.
pub(crate) fn wiktionary_word_shard_for_initial(initial: char) -> Arc<WordShard> {
    let shard = moby_shard_index(initial);
    WIKTIONARY_WORD_SHARDS
        .get(shard)
        .map_or_else(Arc::default, |data| {
            cached_word_shard(MOBY_SHARDS.len(), shard, data)
        })
}

/// Exclude disabled categories even when a spelling is shared with other lists.
pub(crate) fn moby_completion_allowed(
    lowercase: &str,
    names: bool,
    places: bool,
    acronyms: bool,
) -> bool {
    if names && places && acronyms {
        return true;
    }
    let Some(initial) = lowercase.chars().next() else {
        return true;
    };
    let shard = moby_shard_index(initial);
    let contains = |category| moby_shard(category, shard).contains(lowercase);
    (names || !contains(MOBY_NAMES_CATEGORY))
        && (places || !contains(MOBY_PLACES_CATEGORY))
        && (acronyms || !contains(MOBY_ACRONYMS_CATEGORY))
}

/// Casing for display and insertion of a word completion. Acronyms take
/// precedence over names/places when a spelling belongs to multiple lists.
/// Other spellings retain the supplied casing.
pub fn format_completion_word(word: &str) -> String {
    let lowercase = word.to_lowercase();
    let mut chars = lowercase.chars();
    let Some(initial) = chars.next() else {
        return word.to_owned();
    };
    let shard = moby_shard_index(initial);
    let contains = |category| moby_shard(category, shard).contains(&lowercase);
    if contains(MOBY_ACRONYMS_CATEGORY) {
        lowercase.to_uppercase()
    } else if contains(MOBY_NAMES_CATEGORY) || contains(MOBY_PLACES_CATEGORY) {
        initial.to_uppercase().chain(chars).collect()
    } else {
        word.to_owned()
    }
}

pub(crate) fn moby_word_shard_texts() -> impl Iterator<Item = &'static str> {
    MOBY_SHARDS.iter().flatten().map(SpellingShard::text)
}

/// Sorted lowercase entries from the five Moby Word II lists. Each letter
/// shard is loaded only when a lookup needs it.
pub fn moby_words() -> &'static [String] {
    static W: OnceLock<Vec<String>> = OnceLock::new();
    W.get_or_init(|| {
        let words: HashSet<String> = moby_word_shard_texts()
            .flat_map(str::lines)
            .map(str::to_owned)
            .collect();
        let mut words: Vec<_> = words.into_iter().collect();
        words.sort_unstable();
        words
    })
}

/// Check the appropriate sorted Moby shard without loading the other shards.
pub fn moby_contains(word: &str) -> bool {
    let Some(initial) = word.chars().next() else {
        return false;
    };
    moby_word_shards_for_initial(initial)
        .iter()
        .any(|words| words.contains(word))
}

/// Standard screenplay terms, sluglines, camera directions, and transitions.
pub fn screenplay_terms() -> &'static HashSet<&'static str> {
    static S: OnceLock<HashSet<&'static str>> = OnceLock::new();
    S.get_or_init(|| {
        [
            "ext",
            "int",
            "pov",
            "vo",
            "os",
            "oc",
            "cu",
            "ecu",
            "mcu",
            "ws",
            "pan",
            "tilt",
            "zoom",
            "track",
            "dolly",
            "steadicam",
            "intercut",
            "montage",
            "super",
            "chyron",
            "insert",
            "transition",
            "smash",
            "match",
            "dissolve",
            "wipe",
            "iris",
            "fade",
            "beat",
            "continued",
            "omitted",
            "cont'd",
            "flashback",
            "dream",
            "sequence",
            "establishing",
            "slugline",
            "parenthetical",
            "slug",
            "action",
            "dialogue",
            "scene",
            "scrupulous",
            "fountain",
            "screenplay",
            "teleplay",
            "v.o.",
            "o.s.",
            "o.c.",
            "cont.",
            "int.",
            "ext.",
            "i/e",
            "i/e.",
            "bg",
            "fg",
            "fx",
            "vfx",
            "sfx",
            "sot",
            "mos",
            "sync",
            "sync.",
            "cutaway",
            "close-up",
            "two-shot",
            "three-shot",
            "angle",
            "reverse",
            "aerial",
            "freeze",
            "voiceover",
            "subtitled",
            "title",
            "card",
            "act",
            "prologue",
            "epilogue",
            "credits",
            "logline",
            "synopsis",
            "treatment",
            "outline",
            "pitch",
            "showrunner",
            "script",
        ]
        .iter()
        .copied()
        .collect()
    })
}
