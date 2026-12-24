//! Collect attributed thesaurus terms across the bundled dictionaries.

use crate::{LookupResult, roget};
use std::collections::{HashMap, HashSet};

/// A list of unique terms and the sources that supplied them.
#[derive(Debug, Default)]
pub struct TermList {
    pub terms: Vec<String>,
    pub sources: Vec<&'static str>,
    evidence: HashMap<String, Vec<&'static str>>,
    excluded: HashSet<String>,
}

/// Direct relations are kept separate from broader conceptual associations.
#[derive(Debug, Default)]
pub struct Thesaurus {
    pub synonyms: TermList,
    pub antonyms: TermList,
    pub related: TermList,
}

/// Normalize spelling differences that arise between dictionary formats.
pub fn term_key(term: &str) -> String {
    term.replace('_', " ")
        .replace('’', "'")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

impl TermList {
    /// Sources that actually list this term, counted once across all senses.
    pub fn sources_for(&self, term: &str) -> &[&'static str] {
        self.evidence
            .get(&term_key(term))
            .map_or(&[], Vec::as_slice)
    }

    fn rank_by_agreement(&mut self) {
        // Preserve the original sense order among equally supported words.
        self.terms.sort_by_cached_key(|term| {
            std::cmp::Reverse(self.evidence.get(&term_key(term)).map_or(0, Vec::len))
        });
    }

    fn excluding(query: &str, lemma: &str) -> Self {
        Self {
            excluded: [term_key(query), term_key(lemma)].into_iter().collect(),
            ..Self::default()
        }
    }

    fn add(&mut self, source: &'static str, terms: impl IntoIterator<Item = impl AsRef<str>>) {
        let mut contributed = false;
        for term in terms {
            let term = term
                .as_ref()
                .replace('_', " ")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let key = term_key(&term);
            if !key.is_empty() && !self.excluded.contains(&key) {
                contributed = true;
                let sources = self.evidence.entry(key).or_default();
                if sources.is_empty() {
                    self.terms.push(term);
                }
                if !sources.contains(&source) {
                    sources.push(source);
                }
            }
        }
        if contributed {
            self.sources.push(source);
        }
    }
}

impl Thesaurus {
    /// Gather every available sense without limiting the number of results.
    pub fn from_lookup(result: &LookupResult, include_related: bool) -> Self {
        let mut synonyms = TermList::excluding(&result.query, &result.lemma);
        let mut antonyms = TermList::excluding(&result.query, &result.lemma);
        synonyms.add(
            "WordNet",
            result
                .senses
                .iter()
                .flat_map(|s| s.words.iter().chain(&s.similar)),
        );
        antonyms.add("WordNet", result.senses.iter().flat_map(|s| &s.antonyms));
        if let Some(entry) = &result.wiktionary {
            synonyms.add("Wiktionary", &entry.synonyms);
            antonyms.add("Wiktionary", &entry.antonyms);
        }
        if let Some(entry) = &result.fallows {
            synonyms.add("Fallows", entry.synonyms());
            antonyms.add("Fallows", entry.antonyms());
        }
        if let Some(entry) = &result.ordway {
            synonyms.add("Ordway", entry.synonyms());
            antonyms.add("Ordway", entry.antonyms());
        }
        if let Some(entry) = &result.webster {
            let (syn, ant) = labeled_terms(&entry.entries);
            synonyms.add("Webster 1913", syn);
            antonyms.add("Webster 1913", ant);
        }
        if let Some(entry) = &result.webster1828 {
            let (syn, ant) = labeled_terms(&entry.entries);
            synonyms.add("Webster 1828", syn);
            antonyms.add("Webster 1828", ant);
        }

        synonyms.rank_by_agreement();
        antonyms.rank_by_agreement();
        if !include_related {
            return Self {
                synonyms,
                antonyms,
                related: TermList::default(),
            };
        }

        // Roget groups concepts rather than asserting synonymy or antonymy.
        // Webster's numbered glosses likewise provide related candidates only.
        let mut related = TermList::excluding(&result.query, &result.lemma);
        related.excluded.extend(synonyms.evidence.keys().cloned());
        related.excluded.extend(antonyms.evidence.keys().cloned());
        let mut concepts = roget::lookup(&result.query, usize::MAX);
        if concepts.is_empty() && result.is_inflection {
            concepts = roget::lookup(&result.lemma, usize::MAX);
        }
        related.add(
            "Roget 1911",
            concepts
                .iter()
                .flat_map(|c| c.related_terms(&result.lemma, usize::MAX)),
        );
        if let Some(entry) = &result.webster1828 {
            related.add("Webster 1828 glosses", short_glosses(&entry.entries));
        }
        Self {
            synonyms,
            antonyms,
            related,
        }
    }
}

// Webster's explicit Syn:/Ant: notes are distinct from definition prose.
fn labeled_terms(entries: &[String]) -> (Vec<String>, Vec<String>) {
    let mut synonyms = Vec::new();
    let mut antonyms = Vec::new();
    for paragraph in entries.iter().flat_map(|e| e.split("\n\n")) {
        let paragraph = paragraph.trim();
        let (rest, target) = if let Some(rest) = paragraph.strip_prefix("Syn:") {
            (rest, &mut synonyms)
        } else if let Some(rest) = paragraph.strip_prefix("Ant:") {
            (rest, &mut antonyms)
        } else {
            continue;
        };
        let list = rest
            .lines()
            .next()
            .unwrap_or_default()
            .split('.')
            .next()
            .unwrap_or_default();
        target.extend(list.split([';', ',']).filter_map(clean_term));
    }
    (synonyms, antonyms)
}

/// Short, separately listed associations from the 1828 definitions.
pub fn short_glosses(entries: &[String]) -> Vec<String> {
    entries
        .iter()
        .flat_map(|entry| entry.lines())
        .filter_map(|line| {
            let (number, rest) = line.trim().split_once(". ")?;
            if number.is_empty() || !number.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            let first = rest.split('.').next()?;
            let parts = first.split(';').collect::<Vec<_>>();
            if parts.len() < 2 {
                return None;
            }
            let terms = parts
                .into_iter()
                .map(clean_term)
                .collect::<Option<Vec<_>>>()?;
            Some(terms)
        })
        .flatten()
        .collect()
}

fn clean_term(term: &str) -> Option<String> {
    let term = term.trim().trim_matches(['{', '}', ' ', ',', ';']);
    let words = term.split_whitespace().count();
    if !(1..=5).contains(&words)
        || term.chars().count() > 60
        || !term
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, ' ' | '-' | '\'' | '’'))
        || ["see ", "under ", "as ", "the ", "a "]
            .iter()
            .any(|prefix| term.to_lowercase().starts_with(prefix))
    {
        return None;
    }
    Some(term.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agreement_counts_sources_not_repeated_senses_or_spellings() {
        let mut terms = TermList::excluding("roamed", "roam");
        terms.add("First", ["wander", "walk_around", "wander", "roam"]);
        terms.add("Second", ["Walk around", "walk around", "roamed"]);
        terms.rank_by_agreement();
        assert_eq!(terms.terms, ["walk around", "wander"]);
        assert_eq!(terms.sources_for("WALK_AROUND"), ["First", "Second"]);
        assert_eq!(terms.sources_for("wander"), ["First"]);
        assert!(terms.sources_for("roam").is_empty());
    }
}
