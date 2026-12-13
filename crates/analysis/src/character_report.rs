//! Character dialogue metrics with page and location appearances.
use crate::appearances::location_name;
use scrupulous_studio_doc::{Document, Element, Id, character_name};
use scrupulous_studio_layout::Layout;
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CharacterReportEntry {
    pub name: String,
    pub cues: usize,
    /// Number of character cues followed by non-empty dialogue.
    pub speeches: usize,
    /// Number of non-empty, laid-out dialogue lines.
    pub dialogue_lines: usize,
    pub dialogue_words: usize,
    pub scenes: usize,
    /// Page labels in screenplay order, deduplicated.
    pub pages: Vec<String>,
    /// Normalized scene-heading locations in screenplay order, deduplicated.
    pub locations: Vec<String>,
}

impl CharacterReportEntry {
    pub fn average_words_per_speech(&self) -> Option<f64> {
        (self.speeches > 0).then(|| self.dialogue_words as f64 / self.speeches as f64)
    }
}

/// Builds screenplay character metrics from the document and its current print layout.
pub fn analyze(doc: &Document, layout: &Layout) -> Vec<CharacterReportEntry> {
    let mut records = BTreeMap::<String, CharacterReportEntry>::new();
    let mut scene_ids = BTreeMap::<String, BTreeSet<Id>>::new();
    let mut paragraph_speakers = HashMap::<Id, String>::new();
    let mut speaker: Option<String> = None;
    let mut speech_counted = false;
    let mut scene_id = None;
    let mut scene_location = String::new();

    for paragraph in &doc.paragraphs {
        match paragraph.kind {
            Element::SceneHeading => {
                speaker = None;
                speech_counted = false;
                if !paragraph.text.trim().is_empty() {
                    scene_id = Some(paragraph.id);
                    scene_location = location_name(&paragraph.display_text());
                } else {
                    scene_id = None;
                    scene_location.clear();
                }
            }
            Element::Character => {
                let name = character_name(&paragraph.text);
                speaker = (!name.is_empty()).then_some(name.clone());
                speech_counted = false;
                if !name.is_empty() {
                    let entry =
                        records
                            .entry(name.clone())
                            .or_insert_with(|| CharacterReportEntry {
                                name,
                                ..CharacterReportEntry::default()
                            });
                    entry.cues += 1;
                }
            }
            Element::Dialogue => {
                if let Some(name) = speaker.as_ref() {
                    paragraph_speakers.insert(paragraph.id, name.clone());
                    if paragraph.text.trim().is_empty() {
                        continue;
                    }
                    let entry = records.entry(name.clone()).or_default();
                    if !speech_counted {
                        entry.speeches += 1;
                        speech_counted = true;
                    }
                    entry.dialogue_words += paragraph.text.split_whitespace().count();
                    if let Some(id) = scene_id {
                        scene_ids.entry(name.clone()).or_default().insert(id);
                    }
                    if !scene_location.is_empty()
                        && !entry.locations.iter().any(|item| item == &scene_location)
                    {
                        entry.locations.push(scene_location.clone());
                    }
                }
            }
            Element::Parenthetical => {}
            _ => {
                speaker = None;
                speech_counted = false;
            }
        }
    }

    for page in &layout.pages {
        for line in &page.lines {
            if line.generated || line.text.trim().is_empty() {
                continue;
            }
            let Some(name) = paragraph_speakers.get(&line.paragraph) else {
                continue;
            };
            let entry = records.entry(name.clone()).or_default();
            entry.dialogue_lines += 1;
            if !entry.pages.iter().any(|label| label == &page.label) {
                entry.pages.push(page.label.clone());
            }
        }
    }

    for (name, entry) in &mut records {
        entry.scenes = scene_ids.get(name).map_or(0, BTreeSet::len);
    }

    records.into_values().collect()
}
