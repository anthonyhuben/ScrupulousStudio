//! Scrupulous spell and grammar checking.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo
)]

pub mod cmudict;
pub mod dict;
mod dictionary_shard;
pub mod fallows;
pub mod grammar;
pub mod ordway;
pub mod roget;
pub mod thesaurus;
pub mod webster;
pub mod webster1828;
pub mod wiktionary;
pub mod wordnet;

pub use dict::format_completion_word;
pub use fallows::FallowsEntry;
pub use grammar::{NovelContext, ProofingContext, ScreenplayContext};
pub use ordway::OrdwayEntry;
pub use roget::RogetConcept;
pub use webster::WebsterEntry;
pub use webster1828::Webster1828Entry;
pub use wiktionary::WiktionaryEntry;
pub use wordnet::{CharacterNameInfo, LookupResult, PartOfSpeech, SynsetEntry, WordNet};

use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

/// Configuration options for proofing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Options {
    /// Words in capitals (NASA, EXT) are accepted.
    pub ignore_uppercase: bool,
    /// Words containing digits (B2B, 3D) are accepted.
    pub ignore_numbers: bool,
    /// URLs, email addresses, and file paths are skipped.
    pub ignore_internet: bool,
    /// Whether the text block is a parenthetical element.
    pub is_parenthetical: bool,
    /// Whether adjacent repeated words should be flagged.
    pub check_repeated_words: bool,
    /// Whether punctuation and spacing rules should run.
    pub check_punctuation: bool,
    /// Whether capitalization and screenplay-format rules should run.
    pub check_formatting: bool,
    /// Whether grammar and agreement rules should run.
    pub check_grammar_rules: bool,
    /// Whether word-choice and usage rules should run.
    pub check_word_choice: bool,
    /// Whether contractions should be flagged in screenplay Action elements.
    pub avoid_contractions_in_action: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            ignore_uppercase: true,
            ignore_numbers: true,
            ignore_internet: true,
            is_parenthetical: false,
            check_repeated_words: true,
            check_punctuation: true,
            check_formatting: true,
            check_grammar_rules: true,
            check_word_choice: true,
            avoid_contractions_in_action: false,
        }
    }
}

impl Options {
    pub fn with_parenthetical(mut self, is_parenthetical: bool) -> Self {
        self.is_parenthetical = is_parenthetical;
        self
    }
}

/// A proofing problem found in text.
#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub start: usize,
    pub end: usize,
    pub kind: IssueKind,
    pub message: String,
    pub suggestions: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IssueKind {
    Spelling,
    Grammar,
    Redundancy,
    Style,
    Formatting,
}

fn user_words() -> &'static RwLock<HashSet<String>> {
    static U: OnceLock<RwLock<HashSet<String>>> = OnceLock::new();
    U.get_or_init(|| RwLock::new(HashSet::new()))
}

fn ignored_words() -> &'static RwLock<HashSet<String>> {
    static I: OnceLock<RwLock<HashSet<String>>> = OnceLock::new();
    I.get_or_init(|| RwLock::new(HashSet::new()))
}

static DICTIONARY_GENERATION: AtomicU64 = AtomicU64::new(0);

/// Add a word to the user dictionary ("Add to Dictionary").
pub fn add_word(w: &str) {
    if let Ok(mut set) = user_words().write()
        && set.insert(w.to_lowercase())
    {
        DICTIONARY_GENERATION.fetch_add(1, Ordering::Relaxed);
    }
}

/// Remove a word from the user dictionary.
pub fn remove_word(w: &str) -> bool {
    if let Ok(mut set) = user_words().write() {
        let removed = set.remove(&w.to_lowercase());
        if removed {
            DICTIONARY_GENERATION.fetch_add(1, Ordering::Relaxed);
        }
        removed
    } else {
        false
    }
}

/// Ignore a word everywhere until the app closes ("Ignore All").
pub fn ignore_word(w: &str) {
    if let Ok(mut set) = ignored_words().write()
        && set.insert(w.to_lowercase())
    {
        DICTIONARY_GENERATION.fetch_add(1, Ordering::Relaxed);
    }
}

/// Check if a word is currently ignored.
pub fn is_ignored(w: &str) -> bool {
    ignored_words()
        .read()
        .map(|s| s.contains(&w.to_lowercase()))
        .unwrap_or(false)
}

/// Current dictionary generation count, changed when words are added/removed.
pub fn dictionary_generation() -> u64 {
    DICTIONARY_GENERATION.load(Ordering::Relaxed)
}

/// List of all words in the user dictionary.
pub fn user_dictionary() -> Vec<String> {
    if let Ok(set) = user_words().read() {
        let mut v: Vec<String> = set.iter().cloned().collect();
        v.sort();
        v
    } else {
        Vec::new()
    }
}

fn sorted_user_dictionary() -> Arc<Vec<String>> {
    static CACHE: OnceLock<RwLock<(u64, Arc<Vec<String>>)>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| RwLock::new((u64::MAX, Arc::new(Vec::new()))));

    loop {
        let generation = dictionary_generation();
        if let Ok(cached) = cache.read()
            && cached.0 == generation
        {
            return Arc::clone(&cached.1);
        }

        let mut words = user_dictionary();
        words.dedup();
        let after_read = dictionary_generation();
        if generation != after_read {
            continue;
        }

        let words = Arc::new(words);
        if let Ok(mut cached) = cache.write() {
            if cached.0 == after_read {
                return Arc::clone(&cached.1);
            }
            *cached = (after_read, Arc::clone(&words));
        }
        return words;
    }
}

pub const MAX_CUSTOM_WORD_CHARS: usize = 64;
const MAX_CUSTOM_WORDS: usize = 100_000;
const MAX_CUSTOM_FILE_BYTES: u64 = 1_000_000;

pub fn custom_word(w: &str) -> Option<String> {
    let w = w.trim();
    if w.is_empty()
        || w.chars().count() > MAX_CUSTOM_WORD_CHARS
        || !w.chars().any(char::is_alphanumeric)
        || w.chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == char::REPLACEMENT_CHARACTER)
    {
        return None;
    }
    Some(w.to_lowercase())
}

fn read_dictionary_file(path: &std::path::Path) -> Vec<String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    let Ok(file) = std::fs::File::open(path) else {
        return Vec::new();
    };
    if file
        .take(MAX_CUSTOM_FILE_BYTES)
        .read_to_end(&mut bytes)
        .is_err()
    {
        return Vec::new();
    }
    String::from_utf8_lossy(&bytes)
        .lines()
        .filter_map(custom_word)
        .take(MAX_CUSTOM_WORDS)
        .collect()
}

pub fn load_user_dictionary(path: &std::path::Path) -> Vec<String> {
    let words = read_dictionary_file(path);
    let Ok(mut set) = user_words().write() else {
        return Vec::new();
    };
    let mut added = Vec::new();
    for w in words {
        if set.len() >= MAX_CUSTOM_WORDS {
            break;
        }
        if set.insert(w.clone()) {
            added.push(w);
        }
    }
    if !added.is_empty() {
        DICTIONARY_GENERATION.fetch_add(1, Ordering::Relaxed);
    }
    added
}

pub fn save_user_dictionary(path: &std::path::Path, removed: &[String]) -> std::io::Result<()> {
    let removed_set: HashSet<String> = removed.iter().map(|w| w.to_lowercase()).collect();
    let on_disk = read_dictionary_file(path);
    if let Ok(mut set) = user_words().write() {
        let mut changed = false;
        for w in on_disk {
            if set.len() >= MAX_CUSTOM_WORDS {
                break;
            }
            if !removed_set.contains(&w) && set.insert(w) {
                changed = true;
            }
        }
        for w in &removed_set {
            changed |= set.remove(w);
        }
        if changed {
            DICTIONARY_GENERATION.fetch_add(1, Ordering::Relaxed);
        }
    }
    let mut out = String::new();
    for w in user_dictionary() {
        out.push_str(&w);
        out.push('\n');
    }
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "custom-dictionary.txt".into());
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    let written = std::fs::write(&tmp, out).and_then(|()| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

fn base_known(w: &str) -> bool {
    // This is a stray typo in the bundled Moby compound-word list.
    if w == "scence" {
        return false;
    }
    dict::moby_contains(w)
        || dict::extra_words().contains(w)
        || dict::screenplay_terms().contains(w)
}

fn completion_supplemental() -> &'static [String] {
    static WORDS: OnceLock<Vec<String>> = OnceLock::new();
    WORDS.get_or_init(|| {
        let mut words: Vec<String> = dict::extra_words()
            .iter()
            .map(|word| word.to_lowercase())
            .chain(
                dict::screenplay_terms()
                    .iter()
                    .map(|word| word.to_lowercase()),
            )
            .collect();
        words.sort_unstable();
        words.dedup();
        words
    })
}

fn prefix_bounds(words: &[String], prefix: &str) -> std::ops::Range<usize> {
    let start = words.partition_point(|word| word.as_str() < prefix);
    let end = start + words[start..].partition_point(|word| word.starts_with(prefix));
    start..end
}

enum CompletionSource<'a> {
    List(&'a [String]),
    Shard(&'a dict::WordShard),
}

impl CompletionSource<'_> {
    fn get(&self, index: usize) -> Option<&str> {
        match self {
            Self::List(words) => words.get(index).map(String::as_str),
            Self::Shard(words) => words.get(index),
        }
    }

    fn prefix_bounds(&self, prefix: &str) -> std::ops::Range<usize> {
        match self {
            Self::List(words) => prefix_bounds(words, prefix),
            Self::Shard(words) => words.prefix_bounds(prefix),
        }
    }
}

/// Return dictionary words beginning with a prefix for typing completion.
/// User-added words are checked before the bundled spelling lists.
pub fn completion_words(prefix: &str, max: usize) -> Vec<String> {
    completion_words_with_uncensored(prefix, max, true)
}

/// Return completion candidates with optional uncensored supplemental vocabulary.
/// Filtering is applied before the result limit, including to user-added words.
pub fn completion_words_with_uncensored(
    prefix: &str,
    max: usize,
    include_uncensored: bool,
) -> Vec<String> {
    completion_words_with_options(
        prefix,
        max,
        CompletionOptions {
            uncensored: include_uncensored,
            ..Default::default()
        },
    )
}

/// Categories enabled for word completion, independent of spellchecking.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompletionOptions {
    pub names: bool,
    pub places: bool,
    pub acronyms: bool,
    pub modern_language: bool,
    pub uncensored: bool,
    /// Include the experimental English Wiktionary word list.
    pub wiktionary_words: bool,
}

impl Default for CompletionOptions {
    fn default() -> Self {
        Self {
            names: true,
            places: true,
            acronyms: true,
            modern_language: true,
            uncensored: false,
            wiktionary_words: false,
        }
    }
}

impl CompletionOptions {
    /// Whether a single word is eligible for completion. Disabled categories
    /// exclude matches from every suggestion source,
    /// including spellings shared by multiple Moby lists.
    pub fn allows(self, word: &str) -> bool {
        self.allows_lowercase(&word.to_lowercase())
    }

    fn allows_lowercase(self, word: &str) -> bool {
        !word.contains(|ch: char| ch.is_whitespace() || ch.is_control())
            && (self.uncensored || !dict::uncensored_words().contains(word))
            && (self.modern_language || !dict::standard_words().contains(word))
            && dict::moby_completion_allowed(word, self.names, self.places, self.acronyms)
    }
}

/// Return completion candidates filtered before applying the result limit.
pub fn completion_words_with_options(
    prefix: &str,
    max: usize,
    options: CompletionOptions,
) -> Vec<String> {
    if prefix.is_empty() || max == 0 {
        return Vec::new();
    }
    let prefix = prefix.to_lowercase();
    let user = sorted_user_dictionary();
    let user_range = prefix_bounds(&user, &prefix);
    let allowed = |word: &str| options.allows_lowercase(word);
    let mut words: Vec<String> = user[user_range]
        .iter()
        .filter(|word| allowed(word))
        .take(max)
        .cloned()
        .collect();
    if words.len() == max {
        return words;
    }

    let first = prefix.chars().next().unwrap_or('_');
    let moby_shards = dict::moby_word_shards_for_initial(first);
    let supplemental = completion_supplemental();
    let wiktionary_words = if options.wiktionary_words {
        Some(dict::wiktionary_word_shard_for_initial(first))
    } else {
        None
    };
    let sources = [
        CompletionSource::Shard(&moby_shards[0]),
        CompletionSource::Shard(&moby_shards[1]),
        CompletionSource::Shard(&moby_shards[2]),
        CompletionSource::Shard(&moby_shards[3]),
        CompletionSource::Shard(&moby_shards[4]),
        CompletionSource::List(supplemental),
        wiktionary_words
            .as_deref()
            .map_or(CompletionSource::List(&[]), CompletionSource::Shard),
    ];
    let ranges: [std::ops::Range<usize>; 7] =
        std::array::from_fn(|index| sources[index].prefix_bounds(&prefix));
    let mut indexes: [usize; 7] = std::array::from_fn(|index| ranges[index].start);

    while words.len() < max {
        let mut candidate: Option<&str> = None;
        for source in 0..sources.len() {
            if let Some(word) = sources[source].get(indexes[source])
                && indexes[source] < ranges[source].end
                && candidate.is_none_or(|current| word < current)
            {
                candidate = Some(word);
            }
        }
        let Some(candidate) = candidate else {
            break;
        };

        for source in 0..sources.len() {
            if sources[source].get(indexes[source]) == Some(candidate) {
                indexes[source] += 1;
            }
        }
        if allowed(candidate)
            && user
                .binary_search_by(|word| word.as_str().cmp(candidate))
                .is_err()
            && !words.iter().any(|word| word == candidate)
        {
            words.push(candidate.to_owned());
        }
    }
    words
}

/// Whether a spelling belongs to the uncensored supplemental word list.
pub fn is_uncensored_word(word: &str) -> bool {
    dict::uncensored_words().contains(word.to_lowercase().as_str())
}

/// Whether a word appears in a bundled or user-added spelling dictionary.
pub fn is_completion_word(word: &str) -> bool {
    let word = word.to_lowercase();
    dict::moby_contains(&word)
        || dict::extra_words().contains(word.as_str())
        || dict::screenplay_terms().contains(word.as_str())
        || user_words().read().is_ok_and(|words| words.contains(&word))
}

fn known_core(w: &str) -> bool {
    if base_known(w) {
        return true;
    }
    if let Ok(u) = user_words().read()
        && u.contains(w)
    {
        return true;
    }
    if let Ok(i) = ignored_words().read()
        && i.contains(w)
    {
        return true;
    }

    // Common English inflections
    let stems: [(&str, &[&str]); 12] = [
        ("'s", &[""]),
        ("s", &[""]),
        ("es", &["", "e"]),
        ("ies", &["y"]),
        ("ed", &["", "e"]),
        ("ied", &["y"]),
        ("ing", &["", "e"]),
        ("ly", &["", "le"]),
        ("ily", &["y"]),
        ("er", &["", "e"]),
        ("est", &["", "e"]),
        ("ness", &[""]),
    ];

    for (suf, adds) in stems {
        if let Some(stem) = w.strip_suffix(suf)
            && stem.len() >= 2
        {
            for a in adds {
                let s = format!("{stem}{a}");
                if base_known(&s) {
                    return true;
                }
            }
            // Doubled consonant: running -> run, stopped -> stop
            let b = stem.as_bytes();
            if (suf == "ing" || suf == "ed" || suf == "er" || suf == "est")
                && b.len() >= 3
                && b.last() == b.get(b.len() - 2)
                && let Some(s) = stem.get(..stem.len() - 1)
                && base_known(s)
            {
                return true;
            }
        }
    }

    // Prefixes
    for pre in ["un", "re", "non", "pre", "over", "under", "co", "mis"] {
        if let Some(rest) = w.strip_prefix(pre)
            && rest.len() >= 3
            && base_known(rest)
        {
            return true;
        }
    }

    false
}

fn accepted_by_options(word: &str, opts: &Options) -> bool {
    let w = word
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
        .trim_matches('\'');
    w.chars().count() <= 1
        || !w.chars().any(char::is_alphabetic)
        || (opts.ignore_numbers && w.chars().any(|c| c.is_ascii_digit()))
        || (opts.ignore_uppercase && w.chars().all(|c| !c.is_lowercase()))
}

/// Check if a word is spelled correctly under default options.
pub fn is_correct(word: &str) -> bool {
    is_correct_with(word, &Options::default())
}

/// Check if a word is spelled correctly under given options.
pub fn is_correct_with(word: &str, opts: &Options) -> bool {
    let w = word.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'');
    let w = w.trim_matches('\'');
    if accepted_by_options(w, opts) {
        return true;
    }
    if !w.is_ascii() && !w.chars().any(|c| c.is_ascii_alphabetic()) {
        return true;
    }
    let lower = w.to_lowercase().replace('’', "'");
    if known_core(&lower) {
        return true;
    }
    if lower.contains('-') {
        return lower.split('-').all(|p| p.is_empty() || known_core(p));
    }
    false
}

/// Ranked spelling suggestions for a misspelled word (edit distance <= 2).
pub fn suggest(word: &str, max: usize) -> Vec<String> {
    let lower = word.to_lowercase();
    let n = lower.chars().count();
    if n == 0 || n > 40 {
        return Vec::new();
    }
    let mut scored: Vec<(usize, i64, String)> = Vec::new();
    let target: Vec<char> = lower.chars().collect();

    let word_candidates = dict::moby_word_shard_texts()
        .flat_map(str::lines)
        .chain(dict::extra_words().iter().copied());
    for w in word_candidates {
        let wn = w.chars().count();
        if wn + 2 < n || wn > n + 2 {
            continue;
        }
        let dist = damerau(&target, w);
        if dist <= 2 {
            let same_first = w.chars().next() == target.first().copied();
            scored.push((dist, if same_first { 0 } else { 1 }, w.to_string()));
        }
    }

    scored.sort_by(|a, b| {
        (a.0, a.1, a.2.len().abs_diff(n))
            .cmp(&(b.0, b.1, b.2.len().abs_diff(n)))
            .then(a.2.cmp(&b.2))
    });
    scored.dedup_by(|a, b| a.2 == b.2);

    let cap = word.chars().next().is_some_and(char::is_uppercase);
    let upper = word.chars().all(|c| !c.is_lowercase());

    scored
        .into_iter()
        .take(max)
        .map(|(_, _, w)| {
            if upper && n > 1 {
                w.to_uppercase()
            } else if cap {
                let mut c = w.chars();
                c.next()
                    .map(|f| f.to_uppercase().chain(c).collect())
                    .unwrap_or(w)
            } else {
                w
            }
        })
        .collect()
}

/// Damerau-Levenshtein optimal string alignment distance, early exit > 2.
fn damerau(a: &[char], b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let (n, m) = (a.len(), b.len());
    let mut prev2 = vec![0usize; m + 1];
    let mut prev: Vec<usize> = (0..=m).collect();
    let mut cur = vec![0usize; m + 1];

    for i in 1..=n {
        if let Some(c) = cur.get_mut(0) {
            *c = i;
        }
        let mut row_min = i;
        for j in 1..=m {
            let (ai, bj) = (a.get(i - 1), b.get(j - 1));
            let cost = usize::from(ai != bj);
            let mut v = (prev.get(j).copied().unwrap_or(9) + 1)
                .min(cur.get(j - 1).copied().unwrap_or(9) + 1)
                .min(prev.get(j - 1).copied().unwrap_or(9) + cost);
            if i > 1 && j > 1 && a.get(i - 1) == b.get(j - 2) && a.get(i - 2) == b.get(j - 1) {
                v = v.min(prev2.get(j - 2).copied().unwrap_or(9) + 1);
            }
            if let Some(c) = cur.get_mut(j) {
                *c = v;
            }
            row_min = row_min.min(v);
        }
        if row_min > 2 {
            return 3;
        }
        std::mem::swap(&mut prev2, &mut prev);
        std::mem::swap(&mut prev, &mut cur);
    }
    prev.get(m).copied().unwrap_or(9)
}

/// Byte ranges of words in `text`.
pub fn words(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let is_w = |c: char| c.is_alphanumeric() || c == '\'' || c == '’' || c == '-';

    for (i, c) in text.char_indices() {
        match (start, is_w(c)) {
            (None, true) => start = Some(i),
            (Some(s), false) => {
                out.push((s, i));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push((s, text.len()));
    }

    out.into_iter()
        .filter_map(|(a, b)| {
            let w = text.get(a..b)?;
            let lead = w.len() - w.trim_start_matches(['\'', '’', '-']).len();
            let trail = w.len() - w.trim_end_matches(['\'', '’', '-']).len();
            (a + lead < b - trail).then_some((a + lead, b - trail))
        })
        .collect()
}

/// Spelling issues in a block of text.
pub fn check_spelling(text: &str) -> Vec<Issue> {
    check_spelling_with(text, &Options::default())
}

/// Spelling issues with custom options.
pub fn check_spelling_with(text: &str, opts: &Options) -> Vec<Issue> {
    words(text)
        .into_iter()
        .filter_map(|(a, b)| spelling_issue(text, a, b, opts))
        .collect()
}

fn spelling_issue(text: &str, a: usize, b: usize, opts: &Options) -> Option<Issue> {
    let w = text.get(a..b)?;
    let ts = text
        .get(..a)
        .and_then(|t| t.rfind(char::is_whitespace))
        .map(|i| i + 1)
        .unwrap_or(0);
    let te = text
        .get(b..)
        .and_then(|t| t.find(char::is_whitespace))
        .map(|i| b + i)
        .unwrap_or(text.len());
    let token = text.get(ts..te).unwrap_or("");
    let internet = token.contains("://") || token.contains('@') || token.starts_with("www.");
    if (opts.ignore_internet && internet) || is_correct_with(w, opts) {
        return None;
    }
    Some(Issue {
        start: a,
        end: b,
        kind: IssueKind::Spelling,
        message: "Possible spelling mistake".to_string(),
        suggestions: Vec::new(),
    })
}

/// Helper to determine if a character position in `text` is within a parenthetical `(...)` or `[...]`.
pub fn is_within_parenthetical(text: &str, byte_pos: usize) -> bool {
    let mut depth: i32 = 0;
    for (i, c) in text.char_indices() {
        if i >= byte_pos {
            break;
        }
        if c == '(' || c == '[' {
            depth += 1;
        } else if (c == ')' || c == ']') && depth > 0 {
            depth -= 1;
        }
    }
    depth > 0
}

/// Grammar issues in a block of English text under default options.
pub fn check_grammar(text: &str) -> Vec<Issue> {
    check_grammar_with(text, &Options::default())
}

/// Grammar issues in a block of English text under custom options.
pub fn check_grammar_with(text: &str, opts: &Options) -> Vec<Issue> {
    let context = if opts.is_parenthetical {
        ScreenplayContext::Parenthetical
    } else {
        ScreenplayContext::Action
    };
    grammar::check(text, opts, context)
}

/// Grammar issues in novel prose under default options.
pub fn check_novel_grammar(text: &str) -> Vec<Issue> {
    check_novel_grammar_with(text, &Options::default(), NovelContext::Prose)
}

/// Grammar issues in novel text under the selected manuscript context.
pub fn check_novel_grammar_with(text: &str, opts: &Options, context: NovelContext) -> Vec<Issue> {
    grammar::check_novel(text, opts, context)
}

/// Grammar issues using the selected writing-mode context.
pub fn check_grammar_in_context(
    text: &str,
    opts: &Options,
    context: ProofingContext,
) -> Vec<Issue> {
    match context {
        ProofingContext::Screenplay(context) => grammar::check(text, opts, context),
        ProofingContext::Novel(context) => grammar::check_novel(text, opts, context),
    }
}

/// Check both spelling and grammar.
pub fn check_text(text: &str) -> Vec<Issue> {
    check_text_with(text, &Options::default(), true)
}

/// Check text with custom options and grammar toggle.
pub fn check_text_with(text: &str, opts: &Options, grammar: bool) -> Vec<Issue> {
    check_screenplay_text_with(text, opts, grammar, ScreenplayContext::Action)
}

/// Check spelling and screenplay-aware grammar for a single screenplay block.
pub fn check_screenplay_text_with(
    text: &str,
    opts: &Options,
    check_grammar: bool,
    context: ScreenplayContext,
) -> Vec<Issue> {
    check_text_in_context_with(
        text,
        opts,
        check_grammar,
        ProofingContext::Screenplay(context),
    )
}

/// Check spelling and novel-aware grammar for a manuscript block.
pub fn check_novel_text_with(
    text: &str,
    opts: &Options,
    check_grammar: bool,
    context: NovelContext,
) -> Vec<Issue> {
    check_text_in_context_with(text, opts, check_grammar, ProofingContext::Novel(context))
}

/// Check spelling and grammar using the selected writing-mode context.
pub fn check_text_in_context_with(
    text: &str,
    opts: &Options,
    check_grammar: bool,
    context: ProofingContext,
) -> Vec<Issue> {
    check_text_in_context_with_custom_words(text, opts, check_grammar, context, &[], &[])
}

/// Check spelling and grammar using document-specific dictionary and ignore words.
pub fn check_text_in_context_with_custom_words(
    text: &str,
    opts: &Options,
    check_grammar: bool,
    context: ProofingContext,
    personal_dictionary: &[String],
    ignored_words: &[String],
) -> Vec<Issue> {
    let mut issues = check_spelling_with(text, opts);
    issues.retain(|issue| {
        if issue.kind != IssueKind::Spelling {
            return true;
        }
        let Some(word) = text.get(issue.start..issue.end) else {
            return true;
        };
        !matches_custom_word(word, personal_dictionary) && !matches_custom_word(word, ignored_words)
    });
    if check_grammar {
        issues.extend(check_grammar_in_context(text, opts, context));
    } else if opts.check_repeated_words {
        issues.extend(grammar::check_repeated_words(text, context));
    }
    issues.sort_by_key(|i| (i.start, i.end));
    issues
}

fn matches_custom_word(word: &str, custom_words: &[String]) -> bool {
    let word = word
        .trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')
        .trim_matches('\'')
        .to_lowercase()
        .replace('’', "'");
    if word.is_empty() {
        return false;
    }
    let matches = |candidate: &str| {
        custom_words
            .iter()
            .any(|custom| custom.to_lowercase().replace('’', "'") == candidate)
    };
    if matches(&word) {
        return true;
    }

    let stems = [("'s", None), ("ies", Some("y")), ("es", None), ("s", None)];
    stems.into_iter().any(|(suffix, replacement)| {
        word.strip_suffix(suffix).is_some_and(|stem| {
            if stem.chars().count() < 2 {
                return false;
            }
            let stem = replacement.map_or_else(|| stem.to_string(), |tail| format!("{stem}{tail}"));
            matches(&stem)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spelling_recognized() {
        for word in [
            "hello",
            "screenplay",
            "running",
            "exterior",
            "dialogue",
            "fade",
            "EXT.",
            "INT.",
            "POV",
            "VO",
            "character",
            "scene",
            "scrupulous",
            "desktop",
            "email",
        ] {
            assert!(is_correct(word), "Word '{word}' should be correct");
        }
    }

    #[test]
    fn spelling_flags_misspelling() {
        assert!(!is_correct("charcter"));
        assert!(!is_correct("dramtic"));
        assert!(!is_correct("scence"));
    }

    #[test]
    fn spelling_suggestions() {
        let s = suggest("charcter", 5);
        assert!(s.contains(&"character".to_string()));

        let s2 = suggest("dramtic", 5);
        assert!(s2.contains(&"dramatic".to_string()));
    }

    #[test]
    fn completion_word_casing_uses_moby_categories_and_acronym_precedence() {
        for (input, expected) in [
            ("abigail", "Abigail"),
            ("ABIGAIL", "Abigail"),
            ("abbeville", "Abbeville"),
            ("ascii", "ASCII"),
            ("AsCiI", "ASCII"),
            ("ab", "AB"),
            ("hello", "hello"),
            ("Hello", "Hello"),
            ("", ""),
        ] {
            assert_eq!(format_completion_word(input), expected);
        }
    }

    #[test]
    fn completion_categories_exclude_overlapping_entries_before_the_limit() {
        let defaults = CompletionOptions::default();
        assert!(defaults.names && defaults.places && defaults.acronyms);
        assert!(defaults.modern_language);
        for (options, prefix, excluded, retained) in [
            (
                CompletionOptions {
                    names: false,
                    ..defaults
                },
                "abig",
                "abigail",
                "abbeville",
            ),
            (
                CompletionOptions {
                    places: false,
                    ..defaults
                },
                "abbev",
                "abbeville",
                "radar",
            ),
            (
                CompletionOptions {
                    acronyms: false,
                    ..defaults
                },
                "rada",
                "radar",
                "abigail",
            ),
            (
                CompletionOptions {
                    modern_language: false,
                    ..defaults
                },
                "data",
                "datacenter",
                "hello",
            ),
        ] {
            assert!(!options.allows(excluded));
            assert!(options.allows(retained));
            let expected: Vec<_> = completion_words(prefix, usize::MAX)
                .into_iter()
                .filter(|word| options.allows(word))
                .collect();
            for max in [1, 5, 24] {
                assert_eq!(
                    completion_words_with_options(prefix, max, options),
                    expected.iter().take(max).cloned().collect::<Vec<_>>()
                );
            }
        }
        assert!(
            !CompletionOptions {
                names: false,
                ..defaults
            }
            .allows("AB")
        );
        assert!(
            !CompletionOptions {
                acronyms: false,
                ..defaults
            }
            .allows("ab")
        );
        assert!(is_correct("abigail"));
        assert!(is_correct("abbeville"));
        assert!(is_correct("radar"));
        assert!(is_correct("datacenter"));
        assert!(
            CompletionOptions {
                modern_language: false,
                uncensored: true,
                ..defaults
            }
            .allows("cockwomble")
        );
    }

    #[test]
    fn completion_uncensored_filter_fills_the_requested_limit() {
        for prefix in ["arse", "cockw", "fuck", "wank", "shit"] {
            let allowed: Vec<_> = completion_words(prefix, usize::MAX)
                .into_iter()
                .filter(|word| !is_uncensored_word(word))
                .collect();
            for limit in [1, 5, 24] {
                assert_eq!(
                    completion_words_with_uncensored(prefix, limit, false),
                    allowed.iter().take(limit).cloned().collect::<Vec<_>>()
                );
            }
        }
        assert!(is_uncensored_word("COCKWOMBLE"));
        assert!(completion_words_with_uncensored("cockwom", 8, false).is_empty());
        assert!(
            completion_words_with_uncensored("cockwom", 8, true).contains(&"cockwomble".to_owned())
        );
        assert!(is_correct("cockwomble"));
    }

    #[test]
    fn grammar_checks() {
        let issues = check_grammar("He saw the the dog.");
        assert!(issues.iter().any(|i| i.message.contains("Repeated word")));

        let a_an = check_grammar("This is a apple and an car.");
        assert!(
            a_an.iter()
                .any(|i| i.message.contains("Use \"an\" before a vowel"))
        );
        assert!(
            a_an.iter()
                .any(|i| i.message.contains("Use \"a\" before a consonant"))
        );

        let punc = check_grammar("Hello , world .");
        assert!(punc.iter().any(|i| {
            i.message
                .contains("Remove the space before the punctuation")
        }));

        let double_space = check_grammar("Hello  world.");
        assert!(
            double_space
                .iter()
                .any(|i| i.message.contains("Extra space"))
        );

        let capital = check_grammar("Hello. world.");
        assert!(
            capital
                .iter()
                .any(|i| i.message.contains("Capitalize the first word"))
        );
    }

    #[test]
    fn parentheticals_skip_capitalization_check() {
        // 1. Single-word parentheticals: (whispering), (beat)
        assert!(check_grammar("(whispering)").is_empty());
        assert!(check_grammar("(beat)").is_empty());
        assert!(check_grammar("(softly)").is_empty());

        // 2. Multi-word parentheticals: (sotto voce, smiling)
        assert!(check_grammar("(sotto voce, smiling)").is_empty());
        assert!(check_grammar("(to himself)").is_empty());

        // 3. Parenthetical before sentence in dialogue
        let g1 = check_grammar("(to himself) Watch out.");
        assert!(g1.is_empty(), "Expected no issues, got: {g1:?}");

        let g2 = check_grammar("(to himself) watch out.");
        assert_eq!(g2.len(), 1);
        assert!(g2[0].message.contains("Capitalize the first word"));
        assert_eq!(&g2[0].suggestions, &["Watch"]);

        // 4. Inline parentheticals in sentences
        let g3 = check_grammar("Hello. (whispering) How are you?");
        assert!(g3.is_empty(), "Expected no issues, got: {g3:?}");

        let g4 = check_grammar("Hello. (whispering) how are you?");
        assert_eq!(g4.len(), 1);
        assert!(g4[0].message.contains("Capitalize the first word"));
        assert_eq!(&g4[0].suggestions, &["How"]);

        let g5 = check_grammar("He said (whispering) that he was leaving.");
        assert!(g5.is_empty(), "Expected no issues, got: {g5:?}");

        // 5. Parenthetical element option with unparenthesized text
        let opts = Options::default().with_parenthetical(true);
        let g6 = check_grammar_with("whispering", &opts);
        assert!(
            g6.is_empty(),
            "Parenthetical element should not check capitalization"
        );

        // 6. Spelling mistakes within parentheticals are still caught!
        let s1 = check_text("(whisppering)");
        assert_eq!(s1.len(), 1);
        assert_eq!(s1[0].kind, IssueKind::Spelling);
    }

    #[test]
    fn user_dictionary_works() {
        let initial_gen = dictionary_generation();
        assert!(!is_correct("xyzcustomword"));
        add_word("xyzcustomword");
        assert!(is_correct("xyzcustomword"));
        assert!(dictionary_generation() > initial_gen);
        remove_word("xyzcustomword");
        assert!(!is_correct("xyzcustomword"));
    }

    #[test]
    fn wordnet_lookup_common_words() {
        let wn = WordNet::get();
        let opt = wn.lookup("screenplay");
        assert!(opt.is_some(), "screenplay should be found");
        if let Some(res) = opt {
            assert_eq!(res.lemma, "screenplay");
            assert!(!res.is_inflection);
            assert!(!res.senses.is_empty());
            let s0 = &res.senses[0];
            assert_eq!(s0.pos, PartOfSpeech::Noun);
            assert!(s0.definition.contains("script"));
            assert!(s0.hypernyms.iter().any(|h| h.contains("script")));
        }
    }

    #[test]
    fn wordnet_thesaurus_synonyms_and_antonyms() {
        let wn = WordNet::get();
        let opt = wn.lookup("dark");
        assert!(opt.is_some(), "dark should be found");
        if let Some(res) = opt {
            let syns = res.all_synonyms();
            assert!(!syns.is_empty(), "dark should have synonyms");
            let ants = res.all_antonyms();
            assert!(
                ants.iter().any(|a| a.to_lowercase() == "light"),
                "antonyms of dark should include light"
            );
        }
    }

    #[test]
    fn wordnet_morphology_lemmatization() {
        let wn = WordNet::get();

        let pl_opt = wn.lookup("screenplays");
        assert!(pl_opt.is_some(), "plural screenplays should resolve");
        if let Some(pl) = pl_opt {
            assert_eq!(pl.lemma, "screenplay");
            assert!(pl.is_inflection);
        }

        let irr_opt = wn.lookup("wrote");
        assert!(irr_opt.is_some(), "irregular verb wrote should resolve");
        if let Some(irr) = irr_opt {
            assert_eq!(irr.lemma, "write");
            assert!(irr.is_inflection);
        }

        let ing_opt = wn.lookup("running");
        assert!(ing_opt.is_some(), "gerund running should resolve");
        if let Some(ing) = ing_opt {
            assert!(ing.lemma == "run" || ing.lemma == "running");
        }
    }

    #[test]
    fn wordnet_proper_nouns_and_character_names() {
        let wn = WordNet::get();

        // Shakespeare (Open English NameNet proper noun)
        let sh_opt = wn.lookup("Shakespeare");
        assert!(sh_opt.is_some(), "Shakespeare should be found");
        if let Some(sh) = sh_opt {
            assert!(
                sh.senses
                    .iter()
                    .any(|s| s.definition.contains("poet") || s.definition.contains("dramatist"))
            );
        }

        // Akala (Character name database from assets/names/names.txt)
        let ak_opt = wn.lookup("Akala");
        assert!(ak_opt.is_some(), "Akala should be found in character names");
        if let Some(ak) = ak_opt {
            assert!(
                ak.name_info.is_some(),
                "Akala must have character name info"
            );
            if let Some(info) = ak.name_info {
                assert_eq!(info.gender, "Female");
                assert!(info.cultures.iter().any(|c| c.contains("Aborigine")));
            }
        }

        // Arthur (Present in both WordNet and Character Names)
        let art_opt = wn.lookup("Arthur");
        assert!(art_opt.is_some(), "Arthur should be found");
        if let Some(art) = art_opt {
            assert!(!art.senses.is_empty(), "Arthur has WordNet senses");
            assert!(art.name_info.is_some(), "Arthur has character name info");
        }
    }

    #[test]
    fn wordnet_prefix_suggestions() {
        let wn = WordNet::get();
        let suggs = wn.suggest("screen", 10);
        assert!(!suggs.is_empty());
        assert!(suggs.iter().any(|s| s.starts_with("screen")));
    }
}
