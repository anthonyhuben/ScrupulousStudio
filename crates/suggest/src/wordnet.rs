//! Built-in offline WordNet & NameNet dictionary and thesaurus engine.
//!
//! Provides comprehensive definitions, parts of speech, usage examples,
//! synonyms, antonyms, hypernyms (categories), and character name cultural
//! origins and genders using bundled Open English WordNet 2025 Plus and
//! the character names database.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

static ARCHIVE_BYTES: &[u8] = include_bytes!("../assets/wordnet/oewn_plus.dat");

/// Uncompressed character-name records for callers that need static access.
/// Use [`character_names_source`] for lazy access to the compressed copy.
pub static CHARACTER_NAMES_SOURCE: &str = include_str!("../assets/names/names.txt");

/// Bundled character-name records with their source categories and gender tags.
pub fn character_names_source() -> &'static str {
    static SOURCE: OnceLock<String> = OnceLock::new();
    SOURCE.get_or_init(|| {
        let bytes = include_bytes!(concat!(env!("OUT_DIR"), "/names.zlib"));
        miniz_oxide::inflate::decompress_to_vec_zlib(bytes)
            .ok()
            .and_then(|text| String::from_utf8(text).ok())
            .unwrap_or_default()
    })
}

#[cfg(test)]
mod names_tests {
    use super::{CHARACTER_NAMES_SOURCE, WordNet, character_names_source};

    #[test]
    fn compressed_names_preserve_the_source_and_build_the_index_on_demand() {
        assert_eq!(character_names_source(), CHARACTER_NAMES_SOURCE);
        let dictionary = WordNet::init();
        assert!(dictionary.names.get().is_none());
        assert_eq!(
            dictionary.lookup_name(" AKALA ").map(|name| name.name),
            Some("Akala".to_owned()),
        );
        assert!(dictionary.names.get().is_some());
    }
}

/// Parts of speech in WordNet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PartOfSpeech {
    Noun,
    Verb,
    Adjective,
    Adverb,
}

impl PartOfSpeech {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Noun => "Noun",
            Self::Verb => "Verb",
            Self::Adjective => "Adjective",
            Self::Adverb => "Adverb",
        }
    }

    pub fn short_code(self) -> &'static str {
        match self {
            Self::Noun => "n.",
            Self::Verb => "v.",
            Self::Adjective => "adj.",
            Self::Adverb => "adv.",
        }
    }
}

/// A single sense/synset definition in the dictionary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SynsetEntry {
    pub pos: PartOfSpeech,
    pub offset: u32,
    pub words: Vec<String>,
    pub definition: String,
    pub examples: Vec<String>,
    pub antonyms: Vec<String>,
    pub similar: Vec<String>,
    pub hypernyms: Vec<String>,
}

/// Character name information from the names database.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CharacterNameInfo {
    pub name: String,
    pub gender: &'static str,
    pub cultures: Vec<String>,
}

/// The complete lookup result for a word or name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LookupResult {
    pub query: String,
    pub lemma: String,
    pub is_inflection: bool,
    pub senses: Vec<SynsetEntry>,
    pub wiktionary: Option<super::wiktionary::WiktionaryEntry>,
    pub webster: Option<super::webster::WebsterEntry>,
    pub webster1828: Option<super::webster1828::Webster1828Entry>,
    pub fallows: Option<super::fallows::FallowsEntry>,
    pub ordway: Option<super::ordway::OrdwayEntry>,
    pub roget: Vec<super::roget::RogetConcept>,
    pub name_info: Option<CharacterNameInfo>,
}

impl LookupResult {
    /// Collect all unique synonyms across all senses, excluding the query lemma.
    pub fn all_synonyms(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        let q_lower = self.lemma.to_lowercase();
        let orig_lower = self.query.to_lowercase();

        for sense in &self.senses {
            for word in &sense.words {
                let w_lower = word.to_lowercase();
                if w_lower != q_lower && w_lower != orig_lower && seen.insert(w_lower) {
                    out.push(word.clone());
                }
            }
            for sim in &sense.similar {
                let s_lower = sim.to_lowercase();
                if s_lower != q_lower && s_lower != orig_lower && seen.insert(s_lower) {
                    out.push(sim.clone());
                }
            }
        }
        if let Some(entry) = &self.wiktionary {
            for word in &entry.synonyms {
                let normalized = word.to_lowercase();
                if normalized != q_lower && normalized != orig_lower && seen.insert(normalized) {
                    out.push(word.clone());
                }
            }
        }
        if let Some(entry) = &self.fallows {
            for word in entry.synonyms() {
                let normalized = word.to_lowercase();
                if normalized != q_lower && normalized != orig_lower && seen.insert(normalized) {
                    out.push(word);
                }
            }
        }
        if let Some(entry) = &self.ordway {
            for word in entry.synonyms() {
                let normalized = word.to_lowercase();
                if normalized != q_lower && normalized != orig_lower && seen.insert(normalized) {
                    out.push(word);
                }
            }
        }
        out
    }

    /// Collect all unique antonyms across all senses.
    pub fn all_antonyms(&self) -> Vec<String> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for sense in &self.senses {
            for ant in &sense.antonyms {
                let a_lower = ant.to_lowercase();
                if seen.insert(a_lower) {
                    out.push(ant.clone());
                }
            }
        }
        if let Some(entry) = &self.wiktionary {
            for word in &entry.antonyms {
                let normalized = word.to_lowercase();
                if seen.insert(normalized) {
                    out.push(word.clone());
                }
            }
        }
        if let Some(entry) = &self.fallows {
            for word in entry.antonyms() {
                if seen.insert(word.to_lowercase()) {
                    out.push(word);
                }
            }
        }
        if let Some(entry) = &self.ordway {
            for word in entry.antonyms() {
                if seen.insert(word.to_lowercase()) {
                    out.push(word);
                }
            }
        }
        out
    }
}

struct WordNetFiles {
    index_noun: Vec<u8>,
    comp_data_noun: &'static [u8],
    data_noun: OnceLock<Vec<u8>>,
    noun_exc: Vec<u8>,
    index_verb: Vec<u8>,
    comp_data_verb: &'static [u8],
    data_verb: OnceLock<Vec<u8>>,
    verb_exc: Vec<u8>,
    index_adj: Vec<u8>,
    comp_data_adj: &'static [u8],
    data_adj: OnceLock<Vec<u8>>,
    adj_exc: Vec<u8>,
    index_adv: Vec<u8>,
    comp_data_adv: &'static [u8],
    data_adv: OnceLock<Vec<u8>>,
    adv_exc: Vec<u8>,
}

impl WordNetFiles {
    fn data_noun(&self) -> &[u8] {
        self.data_noun.get_or_init(|| {
            miniz_oxide::inflate::decompress_to_vec_zlib(self.comp_data_noun).unwrap_or_default()
        })
    }
    fn data_verb(&self) -> &[u8] {
        self.data_verb.get_or_init(|| {
            miniz_oxide::inflate::decompress_to_vec_zlib(self.comp_data_verb).unwrap_or_default()
        })
    }
    fn data_adj(&self) -> &[u8] {
        self.data_adj.get_or_init(|| {
            miniz_oxide::inflate::decompress_to_vec_zlib(self.comp_data_adj).unwrap_or_default()
        })
    }
    fn data_adv(&self) -> &[u8] {
        self.data_adv.get_or_init(|| {
            miniz_oxide::inflate::decompress_to_vec_zlib(self.comp_data_adv).unwrap_or_default()
        })
    }
}

struct CompactNameInfo {
    name: &'static str,
    gender: &'static str,
    cultures: [u8; 2],
    cultures_len: u8,
}

struct NameIndex {
    entries: HashMap<&'static str, CompactNameInfo>,
    cultures: Vec<&'static str>,
}

/// The core offline WordNet & NameNet database.
pub struct WordNet {
    files: WordNetFiles,
    noun_lines: Vec<u32>,
    verb_lines: Vec<u32>,
    adj_lines: Vec<u32>,
    adv_lines: Vec<u32>,
    names: OnceLock<NameIndex>,
}

impl WordNet {
    /// Get the global lazy-initialized WordNet singleton.
    pub fn get() -> &'static WordNet {
        static INSTANCE: OnceLock<WordNet> = OnceLock::new();
        INSTANCE.get_or_init(Self::init)
    }

    fn init() -> Self {
        let files = unpack_archive(ARCHIVE_BYTES).unwrap_or_else(empty_files);
        let noun_lines = build_line_index(&files.index_noun);
        let verb_lines = build_line_index(&files.index_verb);
        let adj_lines = build_line_index(&files.index_adj);
        let adv_lines = build_line_index(&files.index_adv);
        WordNet {
            files,
            noun_lines,
            verb_lines,
            adj_lines,
            adv_lines,
            names: OnceLock::new(),
        }
    }

    fn names(&self) -> &NameIndex {
        self.names
            .get_or_init(|| parse_names_database(character_names_source()))
    }

    /// Look up a word or character name.
    pub fn lookup(&self, query: &str) -> Option<LookupResult> {
        let trimmed = query.trim();
        if trimmed.is_empty() {
            return None;
        }

        let q_norm = trimmed.replace(' ', "_").to_lowercase();
        let name_info = self.lookup_name(trimmed);
        let wiktionary_exact = super::wiktionary::lookup(trimmed);
        let webster_exact = super::webster::lookup(trimmed);
        let webster1828_exact = super::webster1828::lookup(trimmed);
        let fallows_exact = super::fallows::lookup(trimmed);
        let ordway_exact = super::ordway::lookup(trimmed);
        let roget_exact = super::roget::lookup(trimmed, 8);

        // First attempt: exact match in WordNet
        let senses = self.lookup_senses(&q_norm);
        if !senses.is_empty() {
            return Some(LookupResult {
                query: trimmed.to_string(),
                lemma: q_norm.replace('_', " "),
                is_inflection: false,
                senses,
                wiktionary: wiktionary_exact,
                webster: webster_exact,
                webster1828: webster1828_exact,
                fallows: fallows_exact,
                ordway: ordway_exact,
                roget: roget_exact,
                name_info,
            });
        }

        // Second attempt: lemmatization / morphology
        for candidate in self.morph_candidates(&q_norm) {
            let candidate_senses = self.lookup_senses(&candidate);
            let wiktionary = wiktionary_exact
                .clone()
                .or_else(|| super::wiktionary::lookup(&candidate.replace('_', " ")));
            let webster = webster_exact
                .clone()
                .or_else(|| super::webster::lookup(&candidate.replace('_', " ")));
            let webster1828 = webster1828_exact
                .clone()
                .or_else(|| super::webster1828::lookup(&candidate.replace('_', " ")));
            let fallows = fallows_exact
                .clone()
                .or_else(|| super::fallows::lookup(&candidate.replace('_', " ")));
            let ordway = ordway_exact
                .clone()
                .or_else(|| super::ordway::lookup(&candidate.replace('_', " ")));
            if !candidate_senses.is_empty()
                || wiktionary.is_some()
                || webster.is_some()
                || webster1828.is_some()
                || fallows.is_some()
                || ordway.is_some()
            {
                return Some(LookupResult {
                    query: trimmed.to_string(),
                    lemma: candidate.replace('_', " "),
                    is_inflection: true,
                    senses: candidate_senses,
                    wiktionary,
                    webster,
                    webster1828,
                    fallows,
                    ordway,
                    roget: if roget_exact.is_empty() {
                        super::roget::lookup(&candidate.replace('_', " "), 8)
                    } else {
                        roget_exact
                    },
                    name_info,
                });
            }
        }

        if wiktionary_exact.is_some() {
            return Some(LookupResult {
                query: trimmed.to_string(),
                lemma: trimmed.to_string(),
                is_inflection: false,
                senses: Vec::new(),
                wiktionary: wiktionary_exact,
                webster: webster_exact,
                webster1828: webster1828_exact,
                fallows: fallows_exact,
                ordway: ordway_exact,
                roget: roget_exact,
                name_info,
            });
        }

        // If not in WordNet senses, but found in character names:
        if let Some(info) = name_info.clone() {
            let lemma = webster_exact
                .as_ref()
                .map_or_else(|| trimmed.to_string(), |entry| entry.word.clone());
            return Some(LookupResult {
                query: trimmed.to_string(),
                lemma,
                is_inflection: false,
                senses: Vec::new(),
                wiktionary: None,
                webster: webster_exact.clone(),
                webster1828: webster1828_exact,
                fallows: fallows_exact,
                ordway: ordway_exact,
                roget: roget_exact,
                name_info: Some(info),
            });
        }

        if let Some(entry) = webster_exact {
            return Some(LookupResult {
                query: trimmed.to_string(),
                lemma: entry.word.clone(),
                is_inflection: false,
                senses: Vec::new(),
                wiktionary: None,
                webster: Some(entry),
                webster1828: webster1828_exact,
                fallows: fallows_exact,
                ordway: ordway_exact,
                roget: roget_exact,
                name_info: None,
            });
        }

        if let Some(entry) = webster1828_exact {
            return Some(LookupResult {
                query: trimmed.to_string(),
                lemma: entry.word.clone(),
                is_inflection: false,
                senses: Vec::new(),
                wiktionary: None,
                webster: None,
                webster1828: Some(entry),
                fallows: fallows_exact,
                ordway: ordway_exact,
                roget: roget_exact,
                name_info: None,
            });
        }

        if let Some(entry) = fallows_exact {
            return Some(LookupResult {
                query: trimmed.to_string(),
                lemma: entry.word.clone(),
                is_inflection: false,
                senses: Vec::new(),
                wiktionary: None,
                webster: None,
                webster1828: None,
                fallows: Some(entry),
                ordway: ordway_exact,
                roget: roget_exact,
                name_info: None,
            });
        }

        if let Some(entry) = ordway_exact {
            return Some(LookupResult {
                query: trimmed.to_string(),
                lemma: entry.word.clone(),
                is_inflection: false,
                senses: Vec::new(),
                wiktionary: None,
                webster: None,
                webster1828: None,
                fallows: None,
                ordway: Some(entry),
                roget: roget_exact,
                name_info: None,
            });
        }

        if !roget_exact.is_empty() {
            return Some(LookupResult {
                query: trimmed.to_string(),
                lemma: trimmed.to_string(),
                is_inflection: false,
                senses: Vec::new(),
                wiktionary: None,
                webster: None,
                webster1828: None,
                fallows: None,
                ordway: None,
                roget: roget_exact,
                name_info: None,
            });
        }
        None
    }

    /// Autocomplete / prefix word suggestions (fast binary search).
    pub fn suggest(&self, prefix: &str, max: usize) -> Vec<String> {
        let p_norm = prefix.trim().replace(' ', "_").to_lowercase();
        if p_norm.is_empty() || max == 0 {
            return Vec::new();
        }

        let mut results = Vec::new();
        let mut seen = HashSet::new();

        // 1. Collect from WordNet POS index files
        for (index_data, lines) in [
            (&self.files.index_noun, &self.noun_lines),
            (&self.files.index_verb, &self.verb_lines),
            (&self.files.index_adj, &self.adj_lines),
            (&self.files.index_adv, &self.adv_lines),
        ] {
            let start_idx = find_prefix_start(index_data, lines, &p_norm);
            for &off in lines.get(start_idx..).unwrap_or(&[]) {
                if results.len() >= max * 2 {
                    break;
                }
                let Some(line) = get_line(index_data, off as usize) else {
                    continue;
                };
                let Some(lemma) = line.split_whitespace().next() else {
                    continue;
                };
                if !lemma.starts_with(&p_norm) {
                    break;
                }
                let clean = lemma.replace('_', " ");
                if seen.insert(clean.to_lowercase()) {
                    results.push(clean);
                }
            }
        }

        // 2. Collect from Character Names
        if results.len() < max.saturating_mul(3) {
            for (name_lower, info) in &self.names().entries {
                if results.len() >= max.saturating_mul(3) {
                    break;
                }
                if name_lower.starts_with(&p_norm) && seen.insert(info.name.to_lowercase()) {
                    results.push(info.name.to_string());
                }
            }
        }

        // 3. Collect from the Wiktionary compact index.
        for word in super::wiktionary::suggest(&p_norm, max.saturating_mul(2)) {
            if results.len() >= max.saturating_mul(4) {
                break;
            }
            if seen.insert(word.to_lowercase()) {
                results.push(word);
            }
        }

        // Sort by length then alphabetically
        results.sort_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));
        results.truncate(max);
        results
    }

    /// Finds a name in the bundled character names database.
    pub fn lookup_name(&self, query: &str) -> Option<CharacterNameInfo> {
        let q_lower = query.trim().to_lowercase();
        let names = self.names();
        let entry = names.entries.get(q_lower.as_str())?;
        Some(CharacterNameInfo {
            name: entry.name.to_string(),
            gender: entry.gender,
            cultures: entry.cultures[..entry.cultures_len as usize]
                .iter()
                .map(|&idx| {
                    names
                        .cultures
                        .get(idx as usize)
                        .copied()
                        .unwrap_or("General")
                        .to_string()
                })
                .collect(),
        })
    }

    fn lookup_senses(&self, lemma: &str) -> Vec<SynsetEntry> {
        let mut senses = Vec::new();

        for (pos, index_data, lines, get_data) in [
            (
                PartOfSpeech::Noun,
                &self.files.index_noun,
                &self.noun_lines,
                WordNetFiles::data_noun as fn(&WordNetFiles) -> &[u8],
            ),
            (
                PartOfSpeech::Verb,
                &self.files.index_verb,
                &self.verb_lines,
                WordNetFiles::data_verb as fn(&WordNetFiles) -> &[u8],
            ),
            (
                PartOfSpeech::Adjective,
                &self.files.index_adj,
                &self.adj_lines,
                WordNetFiles::data_adj as fn(&WordNetFiles) -> &[u8],
            ),
            (
                PartOfSpeech::Adverb,
                &self.files.index_adv,
                &self.adv_lines,
                WordNetFiles::data_adv as fn(&WordNetFiles) -> &[u8],
            ),
        ] {
            if let Some(offsets) = self.find_lemma_offsets(index_data, lines, lemma) {
                let data_bytes = get_data(&self.files);
                for offset in offsets {
                    if let Some(entry) = self.parse_synset(pos, data_bytes, offset) {
                        senses.push(entry);
                    }
                }
            }
        }

        senses
    }

    fn find_lemma_offsets(
        &self,
        index_data: &[u8],
        lines: &[u32],
        lemma: &str,
    ) -> Option<Vec<u32>> {
        let pos = lines.binary_search_by(|&off| {
            let line = get_line(index_data, off as usize).unwrap_or("");
            let line_lemma = line.split_whitespace().next().unwrap_or("");
            line_lemma.cmp(lemma)
        });

        let Ok(idx) = pos else {
            return None;
        };
        let line_off = *lines.get(idx)? as usize;
        let line = get_line(index_data, line_off)?;
        let parts: Vec<&str> = line.split_whitespace().collect();

        // format: lemma pos synset_cnt p_cnt [ptr_symbol...] sense_cnt tagsense_cnt offset [offset...]
        let synset_cnt: usize = parts.get(2).and_then(|s| s.parse().ok())?;
        let len = parts.len();
        if len < synset_cnt {
            return None;
        }

        let offsets_slice = parts.get(len.saturating_sub(synset_cnt)..)?;
        let mut offsets = Vec::with_capacity(synset_cnt);
        for s in offsets_slice {
            if let Ok(off) = s.parse::<u32>() {
                offsets.push(off);
            }
        }

        Some(offsets)
    }

    fn parse_synset(
        &self,
        pos: PartOfSpeech,
        data_bytes: &[u8],
        offset: u32,
    ) -> Option<SynsetEntry> {
        let line = get_line(data_bytes, offset as usize)?;
        let pipe_idx = line.find('|')?;
        let header = line.get(..pipe_idx)?.trim();
        let gloss = line.get(pipe_idx + 1..)?.trim();

        let parts: Vec<&str> = header.split_whitespace().collect();
        if parts.len() < 5 {
            return None;
        }

        let w_cnt = usize::from_str_radix(parts.get(3)?, 16).ok()?;
        let mut idx = 4;
        let mut words = Vec::with_capacity(w_cnt);

        for _ in 0..w_cnt {
            if let Some(w) = parts.get(idx) {
                words.push(w.replace('_', " "));
            }
            idx += 2; // word and lex_id
        }

        let p_cnt = parts
            .get(idx)
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(0);
        idx += 1;

        let mut antonyms = Vec::new();
        let mut similar = Vec::new();
        let mut hypernyms = Vec::new();

        for _ in 0..p_cnt {
            if let (Some(sym), Some(off_str), Some(pos_char)) = (
                parts.get(idx).copied(),
                parts.get(idx + 1).copied(),
                parts.get(idx + 2).copied(),
            ) && let Ok(p_off) = off_str.parse::<u32>()
            {
                match sym {
                    "!" => {
                        if let Some(ant_words) = self.get_synset_words(pos_char, p_off) {
                            antonyms.extend(ant_words);
                        }
                    }
                    "&" => {
                        if let Some(sim_words) = self.get_synset_words(pos_char, p_off) {
                            similar.extend(sim_words);
                        }
                    }
                    "@" | "@i" => {
                        if let Some(hyp_words) = self.get_synset_words(pos_char, p_off)
                            && let Some(first) = hyp_words.into_iter().next()
                            && !hypernyms.contains(&first)
                        {
                            hypernyms.push(first);
                        }
                    }
                    _ => {}
                }
            }
            idx += 4;
        }

        // Parse gloss into definition and examples
        let (definition, examples) = parse_gloss(gloss);

        Some(SynsetEntry {
            pos,
            offset,
            words,
            definition,
            examples,
            antonyms,
            similar,
            hypernyms,
        })
    }

    fn get_synset_words(&self, pos_char: &str, offset: u32) -> Option<Vec<String>> {
        let (data, _pos) = match pos_char {
            "n" => (self.files.data_noun(), PartOfSpeech::Noun),
            "v" => (self.files.data_verb(), PartOfSpeech::Verb),
            "a" | "s" => (self.files.data_adj(), PartOfSpeech::Adjective),
            "r" => (self.files.data_adv(), PartOfSpeech::Adverb),
            _ => return None,
        };

        let line = get_line(data, offset as usize)?;
        let pipe_idx = line.find('|')?;
        let header = line.get(..pipe_idx)?.trim();
        let parts: Vec<&str> = header.split_whitespace().collect();
        let w_cnt = usize::from_str_radix(parts.get(3)?, 16).ok()?;
        let mut idx = 4;
        let mut words = Vec::with_capacity(w_cnt);

        for _ in 0..w_cnt {
            if let Some(w) = parts.get(idx) {
                words.push(w.replace('_', " "));
            }
            idx += 2;
        }

        Some(words)
    }

    fn morph_candidates(&self, word: &str) -> Vec<String> {
        let mut candidates = Vec::new();
        let mut seen = HashSet::new();

        // 1. Check irregular tables (.exc files)
        for exc_bytes in [
            &self.files.noun_exc,
            &self.files.verb_exc,
            &self.files.adj_exc,
            &self.files.adv_exc,
        ] {
            if let Some(bases) = find_exc_bases(exc_bytes, word) {
                for b in bases {
                    if seen.insert(b.clone()) {
                        candidates.push(b);
                    }
                }
            }
        }

        // 2. Regular inflection suffix rules
        let suffix_rules: &[(&str, &[&str])] = &[
            // Nouns
            ("s", &[""]),
            ("ses", &["s"]),
            ("xes", &["x"]),
            ("zes", &["z"]),
            ("ches", &["ch"]),
            ("shes", &["sh"]),
            ("men", &["man"]),
            ("ies", &["y"]),
            // Verbs
            ("ing", &["", "e"]),
            ("ed", &["", "e"]),
            ("es", &["e", ""]),
            // Adjectives & Adverbs
            ("er", &["", "e"]),
            ("est", &["", "e"]),
            ("ier", &["y"]),
            ("iest", &["y"]),
            ("ly", &["", "le"]),
            ("ily", &["y"]),
        ];

        for (suffix, replacements) in suffix_rules {
            if let Some(stem) = word.strip_suffix(suffix)
                && stem.len() >= 2
            {
                for rep in *replacements {
                    let c = format!("{stem}{rep}");
                    if seen.insert(c.clone()) {
                        candidates.push(c);
                    }
                }

                // Doubled consonant: running -> run, stopped -> stop
                let bytes = stem.as_bytes();
                if (*suffix == "ing" || *suffix == "ed" || *suffix == "er" || *suffix == "est")
                    && bytes.len() >= 3
                    && bytes.last() == bytes.get(bytes.len().saturating_sub(2))
                    && let Some(single) = stem.get(..stem.len().saturating_sub(1))
                {
                    let s = single.to_string();
                    if seen.insert(s.clone()) {
                        candidates.push(s);
                    }
                }
            }
        }

        candidates
    }
}

fn parse_gloss(gloss: &str) -> (String, Vec<String>) {
    let mut examples = Vec::new();
    let mut def_parts = Vec::new();

    for seg in gloss.split(';') {
        let trimmed = seg.trim();
        if (trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\''))
        {
            let quote_stripped = trimmed.trim_matches(['"', '\'']).trim();
            if !quote_stripped.is_empty() {
                examples.push(quote_stripped.to_string());
            }
        } else if !trimmed.is_empty() {
            def_parts.push(trimmed);
        }
    }

    let definition = if def_parts.is_empty() {
        gloss.to_string()
    } else {
        def_parts.join("; ")
    };

    (definition, examples)
}

fn get_line(bytes: &[u8], offset: usize) -> Option<&str> {
    let slice = bytes.get(offset..)?;
    let end = slice
        .iter()
        .position(|&b| b == b'\n')
        .unwrap_or(slice.len());
    let line_bytes = slice.get(..end)?;
    std::str::from_utf8(line_bytes).ok()
}

fn find_prefix_start(index_data: &[u8], lines: &[u32], prefix: &str) -> usize {
    lines.partition_point(|&off| {
        let line = get_line(index_data, off as usize).unwrap_or("");
        let lemma = line.split_whitespace().next().unwrap_or("");
        lemma < prefix
    })
}

fn build_line_index(index_bytes: &[u8]) -> Vec<u32> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    let len = index_bytes.len();

    while start < len {
        let slice = index_bytes.get(start..).unwrap_or(&[]);
        let nl = slice
            .iter()
            .position(|&b| b == b'\n')
            .unwrap_or(slice.len());
        // Skip WordNet comment lines starting with double spaces
        if !slice.starts_with(b"  ") && start < u32::MAX as usize {
            lines.push(start as u32);
        }
        start += nl + 1;
    }

    lines
}

fn find_exc_bases(exc_bytes: &[u8], word: &str) -> Option<Vec<String>> {
    let text = std::str::from_utf8(exc_bytes).ok()?;
    for line in text.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.first().copied() == Some(word) {
            return Some(parts.into_iter().skip(1).map(String::from).collect());
        }
    }
    None
}

fn parse_names_database(src: &'static str) -> NameIndex {
    let mut cultures: Vec<&'static str> = Vec::with_capacity(200);
    let mut map: HashMap<&'static str, CompactNameInfo> = HashMap::with_capacity(205_000);
    let mut arena = String::with_capacity(1_800_000);

    for line in src.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.is_empty() {
            continue;
        }
        if let Some(culture) = trimmed.strip_prefix('N') {
            cultures.push(culture);
            continue;
        }

        let is_female = trimmed.starts_with('F');
        let is_male = trimmed.starts_with('M');
        if !is_female && !is_male {
            continue;
        }

        let name = trimmed.get(1..).unwrap_or("").trim();
        if name.is_empty() {
            continue;
        }

        for c in name.chars() {
            for lc in c.to_lowercase() {
                arena.push(lc);
            }
        }
        arena.push('\0');
    }

    let static_arena: &'static str = Box::leak(arena.into_boxed_str());
    let mut arena_cursor = 0usize;
    let mut current_culture_idx = 0u8;
    let mut culture_count = 0usize;

    for line in src.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('#') || trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('N') {
            current_culture_idx = culture_count as u8;
            culture_count += 1;
            continue;
        }

        let is_female = trimmed.starts_with('F');
        let is_male = trimmed.starts_with('M');
        if !is_female && !is_male {
            continue;
        }

        let name = trimmed.get(1..).unwrap_or("").trim();
        if name.is_empty() {
            continue;
        }

        let name_lower_len = static_arena[arena_cursor..].find('\0').unwrap_or(0);
        let key = &static_arena[arena_cursor..arena_cursor + name_lower_len];
        arena_cursor += name_lower_len + 1;

        if let Some(existing) = map.get_mut(key) {
            if (is_female && existing.gender == "Male") || (is_male && existing.gender == "Female")
            {
                existing.gender = "Unisex";
            }
            let cur_len = existing.cultures_len as usize;
            if !existing.cultures[..cur_len].contains(&current_culture_idx)
                && cur_len < existing.cultures.len()
            {
                existing.cultures[cur_len] = current_culture_idx;
                existing.cultures_len += 1;
            }
        } else {
            let mut cult = [0u8; 2];
            cult[0] = current_culture_idx;
            map.insert(
                key,
                CompactNameInfo {
                    name,
                    gender: if is_female { "Female" } else { "Male" },
                    cultures: cult,
                    cultures_len: 1,
                },
            );
        }
    }

    NameIndex {
        entries: map,
        cultures,
    }
}

fn unpack_archive(archive: &'static [u8]) -> Option<WordNetFiles> {
    if !archive.starts_with(b"SCWNPLUS\x01") {
        return None;
    }

    let mut cursor = 9usize;
    let num_files = u32::from_be_bytes(archive.get(cursor..cursor + 4)?.try_into().ok()?);
    cursor += 4;

    let mut map_decomp = HashMap::new();
    let mut map_comp: HashMap<&str, &'static [u8]> = HashMap::new();

    for _ in 0..num_files {
        let name_len =
            u16::from_be_bytes(archive.get(cursor..cursor + 2)?.try_into().ok()?) as usize;
        cursor += 2;

        let name = std::str::from_utf8(archive.get(cursor..cursor + name_len)?).ok()?;
        cursor += name_len;

        let _ulen = u32::from_be_bytes(archive.get(cursor..cursor + 4)?.try_into().ok()?) as usize;
        cursor += 4;

        let clen = u32::from_be_bytes(archive.get(cursor..cursor + 4)?.try_into().ok()?) as usize;
        cursor += 4;

        let comp_bytes = archive.get(cursor..cursor + clen)?;
        cursor += clen;

        if name.starts_with("data.") {
            map_comp.insert(name, comp_bytes);
        } else {
            let decompressed = miniz_oxide::inflate::decompress_to_vec_zlib(comp_bytes).ok()?;
            map_decomp.insert(name.to_string(), decompressed);
        }
    }

    Some(WordNetFiles {
        index_noun: map_decomp.remove("index.noun").unwrap_or_default(),
        comp_data_noun: map_comp.remove("data.noun").unwrap_or_default(),
        data_noun: OnceLock::new(),
        noun_exc: map_decomp.remove("noun.exc").unwrap_or_default(),
        index_verb: map_decomp.remove("index.verb").unwrap_or_default(),
        comp_data_verb: map_comp.remove("data.verb").unwrap_or_default(),
        data_verb: OnceLock::new(),
        verb_exc: map_decomp.remove("verb.exc").unwrap_or_default(),
        index_adj: map_decomp.remove("index.adj").unwrap_or_default(),
        comp_data_adj: map_comp.remove("data.adj").unwrap_or_default(),
        data_adj: OnceLock::new(),
        adj_exc: map_decomp.remove("adj.exc").unwrap_or_default(),
        index_adv: map_decomp.remove("index.adv").unwrap_or_default(),
        comp_data_adv: map_comp.remove("data.adv").unwrap_or_default(),
        data_adv: OnceLock::new(),
        adv_exc: map_decomp.remove("adv.exc").unwrap_or_default(),
    })
}

fn empty_files() -> WordNetFiles {
    WordNetFiles {
        index_noun: Vec::new(),
        comp_data_noun: &[],
        data_noun: OnceLock::new(),
        noun_exc: Vec::new(),
        index_verb: Vec::new(),
        comp_data_verb: &[],
        data_verb: OnceLock::new(),
        verb_exc: Vec::new(),
        index_adj: Vec::new(),
        comp_data_adj: &[],
        data_adj: OnceLock::new(),
        adj_exc: Vec::new(),
        index_adv: Vec::new(),
        comp_data_adv: &[],
        data_adv: OnceLock::new(),
        adv_exc: Vec::new(),
    }
}
