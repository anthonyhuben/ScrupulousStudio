//! Script-derived SmartType lists and deterministic completion candidates.
use scrupulous_studio_doc::{
    Document, Element, Id, SmartCategory as Category, SmartOrder, SmartTypes,
};
use std::collections::{BTreeSet, HashMap};

mod history;
pub use history::WritingHistory;

fn unique(values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = std::collections::BTreeSet::new();
    values
        .into_iter()
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty() && seen.insert(s.clone()))
        .collect()
}

fn starts_with_prefix(word: &str, prefix: &str) -> bool {
    if word.is_ascii() && prefix.is_ascii() {
        word.get(..prefix.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
    } else {
        word.to_lowercase().starts_with(prefix)
    }
}

/// Incremental index for repeated words and screenplay character names.
/// The UI updates one paragraph after ordinary text edits instead of rescanning
/// the full screenplay for every keystroke.
#[derive(Default)]
pub struct CompletionWordIndex {
    document: Option<Id>,
    generation: u64,
    action_counts: HashMap<String, u32>,
    dialogue_counts: HashMap<String, u32>,
    action_repeated: BTreeSet<String>,
    dialogue_repeated: BTreeSet<String>,
    character_names: HashMap<String, u32>,
}

impl CompletionWordIndex {
    fn word_counts(text: &str) -> HashMap<String, u32> {
        let mut counts = HashMap::new();
        for word in text.split(|ch: char| !ch.is_alphabetic()) {
            if word.chars().count() >= 4 {
                *counts.entry(word.to_lowercase()).or_default() += 1;
            }
        }
        counts
    }

    fn name_counts(text: &str) -> HashMap<String, u32> {
        let mut counts = HashMap::new();
        for name in scrupulous_studio_doc::character_name(text).split_whitespace() {
            *counts.entry(name.to_lowercase()).or_default() += 1;
        }
        counts
    }

    fn adjust_words(&mut self, kind: Element, text: &str, add: bool) {
        let (counts, repeated) = match kind {
            Element::Action => (&mut self.action_counts, &mut self.action_repeated),
            Element::Dialogue => (&mut self.dialogue_counts, &mut self.dialogue_repeated),
            _ => return,
        };
        for (word, amount) in Self::word_counts(text) {
            let old = counts.get(&word).copied().unwrap_or(0);
            let new = if add {
                old.saturating_add(amount)
            } else {
                old.saturating_sub(amount)
            };
            if old <= 1 && new > 1 {
                repeated.insert(word.clone());
            } else if old > 1 && new <= 1 {
                repeated.remove(&word);
            }
            if new == 0 {
                counts.remove(&word);
            } else {
                counts.insert(word, new);
            }
        }
    }

    fn adjust_names(&mut self, text: &str, add: bool) {
        for (word, amount) in Self::name_counts(text) {
            let old = self.character_names.get(&word).copied().unwrap_or(0);
            let new = if add {
                old.saturating_add(amount)
            } else {
                old.saturating_sub(amount)
            };
            if new == 0 {
                self.character_names.remove(&word);
            } else {
                self.character_names.insert(word, new);
            }
        }
    }

    fn add_paragraph(&mut self, paragraph: &scrupulous_studio_doc::Paragraph) {
        self.adjust_words(paragraph.kind, &paragraph.text, true);
        if paragraph.kind == Element::Character {
            self.adjust_names(&paragraph.text, true);
        }
    }

    fn rebuild(&mut self, document_id: Id, generation: u64, document: &Document) {
        self.document = Some(document_id);
        self.generation = generation;
        self.action_counts.clear();
        self.dialogue_counts.clear();
        self.action_repeated.clear();
        self.dialogue_repeated.clear();
        self.character_names.clear();
        for paragraph in &document.paragraphs {
            self.add_paragraph(paragraph);
        }
    }

    /// Refresh after a document edit. A single SetText can be applied in O(the
    /// edited paragraph); other changes rebuild the index once.
    pub fn update(
        &mut self,
        document_id: Id,
        generation: u64,
        last_text_edit: Option<(u64, Id)>,
        document: &Document,
        previous_paragraph: Option<(u64, Id, Element, &str)>,
    ) {
        if self.document == Some(document_id) && self.generation == generation {
            return;
        }

        if self.document == Some(document_id)
            && self.generation.checked_add(1) == Some(generation)
            && let Some((edit_generation, id)) = last_text_edit
            && edit_generation == generation
            && let Some((previous_generation, previous_id, previous_kind, previous_text)) =
                previous_paragraph
            && previous_generation == self.generation
            && previous_id == id
        {
            self.adjust_words(previous_kind, previous_text, false);
            if previous_kind == Element::Character {
                self.adjust_names(previous_text, false);
            }
            if let Some(paragraph) = document.paragraph(id) {
                self.add_paragraph(paragraph);
            }
            self.generation = generation;
            return;
        }

        self.rebuild(document_id, generation, document);
    }

    /// Return alphabetically earliest repeated words matching a prefix.
    pub fn repeated_words(&self, kind: Element, prefix: &str) -> Vec<String> {
        let words = match kind {
            Element::Action => &self.action_repeated,
            Element::Dialogue => &self.dialogue_repeated,
            _ => return Vec::new(),
        };
        words
            .range::<String, _>(prefix.to_owned()..)
            .take_while(|word| word.starts_with(prefix))
            .filter(|word| !self.character_names.contains_key(word.as_str()))
            .take(12)
            .cloned()
            .collect()
    }

    pub fn is_character_name(&self, word: &str) -> bool {
        self.character_names.contains_key(word)
    }
}

fn dictionary_for_element(doc: &Document, kind: Element, prefix: &str) -> Vec<String> {
    let character_name_words: std::collections::HashSet<_> = doc
        .paragraphs
        .iter()
        .filter(|paragraph| paragraph.kind == Element::Character)
        .flat_map(|paragraph| {
            scrupulous_studio_doc::character_name(&paragraph.text)
                .split_whitespace()
                .map(str::to_lowercase)
                .collect::<Vec<_>>()
        })
        .collect();
    let mut counts = std::collections::HashMap::<String, u8>::new();
    for paragraph in doc
        .paragraphs
        .iter()
        .filter(|paragraph| paragraph.kind == kind)
    {
        for word in paragraph.text.split(|ch: char| !ch.is_alphabetic()) {
            if word.chars().count() < 4 || !starts_with_prefix(word, prefix) {
                continue;
            }
            let word = word.to_lowercase();
            if character_name_words.contains(&word) {
                continue;
            }
            let count = counts.entry(word).or_default();
            *count = (*count + 1).min(2);
        }
    }
    let mut words: Vec<_> = counts
        .into_iter()
        .filter_map(|(word, count)| (count > 1).then_some(word))
        .collect();
    words.sort_unstable();
    words.truncate(12);
    words
}

pub fn rebuild(doc: &Document, category: Category) -> Vec<String> {
    let values: Vec<_> = match category {
        Category::Characters => doc
            .paragraphs
            .iter()
            .filter(|p| p.kind == Element::Character)
            .map(|p| p.text.split(" (").next().unwrap_or("").trim().to_owned())
            .collect(),
        Category::Extensions => doc
            .paragraphs
            .iter()
            .filter(|p| p.kind == Element::Character)
            .filter_map(|p| p.text.find('(').map(|index| p.text[index..].to_owned()))
            .collect(),
        Category::Transitions => doc
            .paragraphs
            .iter()
            .filter(|p| p.kind == Element::Transition)
            .map(|p| p.text.clone())
            .collect(),
        Category::SceneIntros => doc
            .scenes()
            .iter()
            .filter_map(|s| s.heading.split_once('.').map(|(intro, _)| intro.to_owned()))
            .collect(),
        Category::Locations => doc
            .scenes()
            .iter()
            .map(|s| {
                let heading = s
                    .heading
                    .split_once('.')
                    .map_or(s.heading.as_str(), |(_, rest)| rest)
                    .trim();
                heading
                    .rsplit_once(doc.smart_types.time_separator.trim())
                    .map_or(heading, |(location, _)| location)
                    .trim()
                    .to_owned()
            })
            .collect(),
        Category::Times => doc
            .scenes()
            .iter()
            .filter_map(|s| {
                s.heading
                    .rsplit_once(doc.smart_types.time_separator.trim())
                    .map(|(_, time)| time.trim().to_owned())
            })
            .collect(),
    };
    unique(values)
}
pub fn rebuild_list(doc: &Document, settings: &SmartTypes, category: Category) -> Vec<String> {
    if matches!(category, Category::Characters | Category::Locations) {
        rebuild(doc, category)
    } else {
        unique(
            settings
                .list(category)
                .iter()
                .cloned()
                .chain(rebuild(doc, category)),
        )
    }
}
pub fn completions(doc: &Document, id: Id, text: &str) -> Vec<String> {
    let Some(p) = doc.paragraph(id) else {
        return Vec::new();
    };
    let word_prefix = text
        .rsplit_once(|ch: char| !ch.is_alphabetic())
        .map_or(text, |(_, suffix)| suffix);
    if word_prefix.chars().count() >= 3 && matches!(p.kind, Element::Action | Element::Dialogue) {
        let prefix = word_prefix.to_lowercase();
        let start = text.len() - word_prefix.len();
        let element_dictionary = dictionary_for_element(doc, p.kind, &prefix);
        let dictionary = element_dictionary
            .iter()
            .filter(|word| word.starts_with(&prefix))
            .map(|word| format!("{}{}", &text[..start], word))
            .filter(|value| !value.eq_ignore_ascii_case(text))
            .take(12)
            .collect::<Vec<_>>();
        if !dictionary.is_empty() {
            return dictionary;
        }
    }
    let settings = &doc.smart_types;
    let (category, head, prefix) = match p.kind {
        Element::Character if settings.character_matching => {
            if let Some(index) = text.find('(') {
                (
                    Category::Extensions,
                    text[..index].to_owned(),
                    text[index..].to_owned(),
                )
            } else {
                (Category::Characters, String::new(), text.to_owned())
            }
        }
        Element::Transition if settings.transition_matching => {
            (Category::Transitions, String::new(), text.to_owned())
        }
        Element::SceneHeading if settings.scene_matching => {
            let intro_separator = settings.intro_separator.trim();
            let time_separator = settings.time_separator.trim();
            if let Some((head, prefix)) = text.rsplit_once(time_separator) {
                (
                    Category::Times,
                    format!("{}{}", head.trim_end(), settings.time_separator),
                    prefix.trim_start().to_owned(),
                )
            } else if let Some((head, prefix)) = text.split_once(intro_separator) {
                (
                    Category::Locations,
                    format!("{}{}", head.trim_end(), settings.intro_separator),
                    prefix.trim_start().to_owned(),
                )
            } else {
                (Category::SceneIntros, String::new(), text.to_owned())
            }
        }
        _ => return Vec::new(),
    };
    let mut values = unique(
        settings
            .list(category)
            .iter()
            .cloned()
            .chain(rebuild(doc, category)),
    );
    if settings.order == SmartOrder::Alphabetical {
        values.sort();
    }
    if category == Category::Characters && settings.sort_characters_by_dialogues {
        let counts = doc.characters();
        values
            .sort_by_key(|name| std::cmp::Reverse(counts.get(name).map_or(0, |stats| stats.cues)));
    }
    if category == Category::Characters && settings.auto_guess_character {
        let current_index = doc
            .paragraphs
            .iter()
            .position(|paragraph| paragraph.id == id)
            .unwrap_or(doc.paragraphs.len());
        let scene_start = doc.paragraphs[..current_index]
            .iter()
            .rposition(|paragraph| paragraph.kind == Element::SceneHeading)
            .map_or(0, |index| index + 1);
        let previous: Vec<_> = doc.paragraphs[scene_start..current_index]
            .iter()
            .rev()
            .filter(|paragraph| paragraph.kind == Element::Character && !paragraph.omitted)
            .take(6)
            .map(|paragraph| scrupulous_studio_doc::character_name(&paragraph.text))
            .collect();
        if prefix.trim().is_empty() {
            if let Some(last) = previous.first()
                && let Some(guess) = previous.iter().find(|name| *name != last)
                && let Some(index) = values.iter().position(|name| name == guess)
            {
                let guess = values.remove(index);
                values.insert(0, guess);
            }
        } else if settings.order == SmartOrder::Custom {
            // Promote recent speakers before applying the popup limit. Preserve
            // configured order for everyone else.
            values.sort_by_key(|name| {
                previous
                    .iter()
                    .position(|cue| cue == name)
                    .unwrap_or(usize::MAX)
            });
        }
    }
    let prefix = prefix.trim().to_uppercase();
    values
        .into_iter()
        .filter(|value| value.starts_with(&prefix))
        .map(|value| {
            if category == Category::SceneIntros {
                format!("{value}{}", settings.intro_separator)
            } else {
                format!("{head}{value}")
            }
        })
        .filter(|value| !value.eq_ignore_ascii_case(text))
        .take(12)
        .collect()
}
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn matching_rebuild_separators_and_disable_options_use_the_script() {
        let mut doc = crate::Session::sample().unwrap().document;
        doc.paragraphs.push(scrupulous_studio_doc::Paragraph::new(
            999,
            Element::Character,
            "TREE",
        ));
        let cue = doc
            .paragraphs
            .iter()
            .find(|p| p.kind == Element::Character)
            .unwrap()
            .id;
        assert_eq!(
            rebuild(&doc, Category::Characters),
            vec!["BRANCH", "LEAF", "TREE"]
        );
        assert!(completions(&doc, cue, "TR").contains(&"TREE".into()));
        assert!(completions(&doc, cue, "TREE (V").contains(&"TREE (V.O.)".into()));
        doc.smart_types.character_matching = false;
        assert!(completions(&doc, cue, "TR").is_empty());
        let scene = doc
            .paragraphs
            .iter()
            .find(|p| p.kind == Element::SceneHeading)
            .unwrap()
            .id;
        assert!(completions(&doc, scene, "I").contains(&"INT. ".into()));
        assert!(
            completions(&doc, scene, "EXT. FOREST CLEARING - N")
                .contains(&"EXT. FOREST CLEARING - NIGHT".into())
        );
    }

    #[test]
    fn script_dictionary_completes_words_from_three_letters() {
        let mut doc = Document::default();
        doc.paragraphs[0].text = "The lantern glows. The lantern is bright.".into();
        doc.rebuild_script_dictionary();
        assert_eq!(doc.script_dictionary, vec!["lantern".to_string()]);
        assert!(completions(&doc, 1, "lan").contains(&"lantern".into()));
        assert!(completions(&doc, 1, "la").is_empty());
    }
}
