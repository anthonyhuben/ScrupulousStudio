//! Shared proofing results, bounded independently of document length.
use scrupulous_studio_doc::WriterPreferences;
use scrupulous_suggest::{Issue, Options, ProofingContext};
use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

const MAX_ENTRIES: usize = 2048;
const MAX_BYTES: usize = 8 * 1024 * 1024;

struct Settings {
    options: Options,
    spelling: bool,
    grammar: bool,
    dictionary_generation: u64,
    personal_dictionary: Vec<String>,
    ignored_words: Vec<String>,
    characters: Arc<HashSet<String>>,
}

struct Entry {
    text: String,
    context: ProofingContext,
    parenthetical: bool,
    issues: Arc<Vec<Issue>>,
    bytes: usize,
}

#[derive(Default)]
pub(crate) struct ProofCache {
    settings: Option<Settings>,
    entries: HashMap<u64, Entry>,
    order: VecDeque<u64>,
    bytes: usize,
}

impl ProofCache {
    pub(crate) fn configure(
        &mut self,
        options: Options,
        spelling: bool,
        grammar: bool,
        preferences: &WriterPreferences,
        characters: &Arc<HashSet<String>>,
    ) {
        let dictionary_generation = scrupulous_suggest::dictionary_generation();
        if self.settings.as_ref().is_some_and(|settings| {
            settings.options == options
                && settings.spelling == spelling
                && settings.grammar == grammar
                && settings.dictionary_generation == dictionary_generation
                && settings.personal_dictionary == preferences.personal_dictionary
                && settings.ignored_words == preferences.ignored_words
                && (Arc::ptr_eq(&settings.characters, characters)
                    || *settings.characters == **characters)
        }) {
            if let Some(settings) = &mut self.settings {
                settings.characters = Arc::clone(characters);
            }
            return;
        }
        self.clear();
        self.settings = Some(Settings {
            options,
            spelling,
            grammar,
            dictionary_generation,
            personal_dictionary: preferences.personal_dictionary.clone(),
            ignored_words: preferences.ignored_words.clone(),
            characters: Arc::clone(characters),
        });
    }

    pub(crate) fn get(
        &self,
        text: &str,
        context: ProofingContext,
        parenthetical: bool,
    ) -> Option<Arc<Vec<Issue>>> {
        self.entries
            .get(&key(text, context, parenthetical))
            // Compare inputs too: a hash collision must never return unrelated marks.
            .filter(|entry| {
                entry.text == text
                    && entry.context == context
                    && entry.parenthetical == parenthetical
            })
            .map(|entry| Arc::clone(&entry.issues))
    }

    pub(crate) fn insert(
        &mut self,
        text: &str,
        context: ProofingContext,
        parenthetical: bool,
        issues: Arc<Vec<Issue>>,
    ) {
        let bytes = text.len()
            + issues.capacity() * std::mem::size_of::<Issue>()
            + issues
                .iter()
                .map(|issue| {
                    issue.message.capacity()
                        + issue.suggestions.capacity() * std::mem::size_of::<String>()
                        + issue
                            .suggestions
                            .iter()
                            .map(String::capacity)
                            .sum::<usize>()
                })
                .sum::<usize>();
        if bytes > MAX_BYTES {
            return;
        }
        let hash = key(text, context, parenthetical);
        if let Some(previous) = self.entries.remove(&hash) {
            self.bytes -= previous.bytes;
            self.order.retain(|old| *old != hash);
        }
        while self.entries.len() >= MAX_ENTRIES || self.bytes + bytes > MAX_BYTES {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if let Some(entry) = self.entries.remove(&oldest) {
                self.bytes -= entry.bytes;
            }
        }
        self.entries.insert(
            hash,
            Entry {
                text: text.to_owned(),
                context,
                parenthetical,
                issues,
                bytes,
            },
        );
        self.order.push_back(hash);
        self.bytes += bytes;
    }

    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
        self.bytes = 0;
        self.settings = None;
    }

    #[cfg(test)]
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn key(text: &str, context: ProofingContext, parenthetical: bool) -> u64 {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    (text, context, parenthetical).hash(&mut hash);
    hash.finish()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use scrupulous_suggest::ScreenplayContext;

    const ACTION: ProofingContext = ProofingContext::Screenplay(ScreenplayContext::Action);

    #[test]
    fn identical_text_shares_results_but_context_and_text_changes_do_not() {
        let mut cache = ProofCache::default();
        let issues = Arc::new(Vec::new());
        cache.insert("Repeated action.", ACTION, false, Arc::clone(&issues));
        assert!(Arc::ptr_eq(
            &issues,
            &cache.get("Repeated action.", ACTION, false).unwrap()
        ));
        assert!(cache.get("Changed action.", ACTION, false).is_none());
        assert!(cache.get("Repeated action.", ACTION, true).is_none());
        assert!(
            cache
                .get(
                    "Repeated action.",
                    ProofingContext::Screenplay(ScreenplayContext::Dialogue),
                    false
                )
                .is_none()
        );
        // Even an adversarial hash collision cannot reuse a different text's marks.
        cache
            .entries
            .get_mut(&key("Repeated action.", ACTION, false))
            .unwrap()
            .text = "Other text".into();
        assert!(cache.get("Repeated action.", ACTION, false).is_none());
    }

    #[test]
    fn settings_custom_dictionaries_and_cast_changes_invalidate_results() {
        let mut cache = ProofCache::default();
        let mut preferences = WriterPreferences::default();
        let mut options = Options::default();
        let mut spelling = true;
        let mut grammar = true;
        let mut characters = Arc::new(HashSet::new());
        cache.configure(options, spelling, grammar, &preferences, &characters);
        for change in 0..6 {
            cache.insert("A word.", ACTION, false, Arc::new(Vec::new()));
            match change {
                0 => options.ignore_uppercase = false,
                1 => spelling = false,
                2 => grammar = false,
                3 => preferences.personal_dictionary.push("Scrupulous".into()),
                4 => preferences.ignored_words.push("Mira".into()),
                _ => characters = Arc::new(HashSet::from(["mira".into()])),
            }
            cache.configure(options, spelling, grammar, &preferences, &characters);
            assert!(cache.is_empty());
        }
    }

    #[test]
    fn eviction_bounds_entry_count_and_releases_old_results() {
        let mut cache = ProofCache::default();
        let oldest = Arc::new(Vec::new());
        cache.insert("0", ACTION, false, Arc::clone(&oldest));
        for i in 1..=MAX_ENTRIES {
            cache.insert(&i.to_string(), ACTION, false, Arc::new(Vec::new()));
        }
        assert_eq!(cache.entries.len(), MAX_ENTRIES);
        assert!(cache.get("0", ACTION, false).is_none());
        assert!(cache.get(&MAX_ENTRIES.to_string(), ACTION, false).is_some());
        assert_eq!(Arc::strong_count(&oldest), 1);
        cache.clear();
        assert!(cache.is_empty());
        assert!(cache.order.is_empty());
        assert_eq!(cache.bytes, 0);
    }

    #[test]
    fn large_results_respect_the_byte_budget() {
        let mut cache = ProofCache::default();
        let issues = Arc::new(vec![Issue {
            start: 0,
            end: 1,
            kind: scrupulous_suggest::IssueKind::Spelling,
            message: "x".repeat(MAX_BYTES / 3),
            suggestions: Vec::new(),
        }]);
        for i in 0..4 {
            cache.insert(&i.to_string(), ACTION, false, Arc::clone(&issues));
        }
        assert!(cache.bytes <= MAX_BYTES);
        assert_eq!(cache.entries.len(), 2);
        assert!(cache.get("0", ACTION, false).is_none());
        assert!(cache.get("3", ACTION, false).is_some());
        let oversized = Arc::new(vec![Issue {
            message: "x".repeat(MAX_BYTES + 1),
            ..issues[0].clone()
        }]);
        cache.insert("oversized", ACTION, false, oversized);
        assert!(cache.get("oversized", ACTION, false).is_none());
        assert_eq!(cache.entries.len(), 2);
    }
}
