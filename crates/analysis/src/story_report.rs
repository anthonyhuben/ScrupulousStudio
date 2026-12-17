//! Read-only, layout-independent screenplay metrics and structural diagnostics.

use std::collections::{BTreeMap, BTreeSet};

use scrupulous_studio_doc::{Document, Element, Id, character_name};
use serde::Serialize;

use crate::appearances::location_name;

#[derive(Debug, Serialize)]
pub struct Report {
    pub summary: Summary,
    pub scenes: Vec<SceneReport>,
    pub characters: Vec<CharacterReport>,
    pub issues: Vec<Issue>,
}

#[derive(Debug, Default, Serialize)]
pub struct Summary {
    pub scenes: usize,
    pub omitted_scenes: usize,
    pub characters: usize,
    pub locations: usize,
    pub action_words: usize,
    pub dialogue_words: usize,
    pub speeches: usize,
    pub scenes_without_synopsis: usize,
    pub scenes_without_mapping: usize,
    pub issues: usize,
    pub has_story_embryo: bool,
}

#[derive(Debug, Default, Serialize)]
pub struct SceneReport {
    pub id: Id,
    pub number: String,
    pub heading: String,
    pub location: String,
    pub synopsis: String,
    pub omitted: bool,
    pub word_count: usize,
    pub action_words: usize,
    pub dialogue_words: usize,
    pub speeches: usize,
    pub characters: Vec<String>,
    pub has_mapping: bool,
}

#[derive(Debug, Default, Serialize)]
pub struct CharacterReport {
    pub name: String,
    pub cues: usize,
    pub speeches: usize,
    pub dialogue_words: usize,
    pub scene_ids: Vec<Id>,
    pub locations: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Issue {
    pub code: &'static str,
    pub scene_id: Option<Id>,
    pub paragraph_id: Option<Id>,
    pub message: String,
}

/// Counts use whitespace-delimited words. Omitted scenes are excluded from
/// dialogue, character and location totals. No print-page estimates are made.
pub fn analyze(document: &Document) -> Report {
    let scenes = document.scenes();
    let mut summary = Summary {
        scenes: scenes.len(),
        has_story_embryo: document.story_embryo.is_some(),
        ..Summary::default()
    };
    let mut reports = Vec::with_capacity(scenes.len());
    let mut characters = BTreeMap::<String, CharacterReport>::new();
    let mut locations = BTreeSet::new();
    let mut numbers = BTreeSet::new();
    let mut issues = Vec::new();

    if scenes.is_empty() {
        issues.push(Issue {
            code: "no_scenes",
            scene_id: None,
            paragraph_id: None,
            message: "No nonempty scene headings were found.".into(),
        });
    }
    let first_heading = scenes
        .first()
        .map_or(document.paragraphs.len(), |s| s.start);
    for p in &document.paragraphs[..first_heading] {
        if p.kind.is_printed() && !p.text.trim().is_empty() {
            issues.push(Issue {
                code: "before_first_scene",
                scene_id: None,
                paragraph_id: Some(p.id),
                message: "Printed text appears before the first scene heading.".into(),
            });
        }
    }

    for scene in scenes {
        let location = location_name(&scene.heading);
        let has_mapping = document.scene_mappings.contains_key(&scene.id);
        let mut report = SceneReport {
            id: scene.id,
            number: scene.number.clone(),
            heading: scene.heading.clone(),
            location: location.clone(),
            synopsis: scene.synopsis.clone(),
            omitted: scene.omitted,
            word_count: scene.word_count,
            has_mapping,
            ..SceneReport::default()
        };
        if scene.omitted {
            summary.omitted_scenes += 1;
            reports.push(report);
            continue;
        }
        if !numbers.insert(scene.number.clone()) {
            issues.push(Issue {
                code: "duplicate_scene_number",
                scene_id: Some(scene.id),
                paragraph_id: Some(scene.id),
                message: format!("Scene number {} is used more than once.", scene.number),
            });
        }
        if !location.is_empty() {
            locations.insert(location.clone());
        }
        summary.scenes_without_synopsis += usize::from(scene.synopsis.trim().is_empty());
        summary.scenes_without_mapping += usize::from(!has_mapping);
        let mut scene_characters = BTreeSet::new();
        let mut speaker: Option<(String, Id, bool)> = None;
        let finish_cue = |speaker: &mut Option<(String, Id, bool)>, issues: &mut Vec<Issue>| {
            if let Some((name, id, false)) = speaker.take() {
                issues.push(Issue {
                    code: "cue_without_dialogue",
                    scene_id: Some(scene.id),
                    paragraph_id: Some(id),
                    message: format!("Character cue {name} has no following dialogue."),
                });
            }
        };
        for p in &document.paragraphs[scene.start + 1..scene.end] {
            let words = p.text.split_whitespace().count();
            match p.kind {
                Element::Character => {
                    finish_cue(&mut speaker, &mut issues);
                    let name = character_name(&p.text);
                    if name.is_empty() {
                        issues.push(Issue {
                            code: "empty_character_cue",
                            scene_id: Some(scene.id),
                            paragraph_id: Some(p.id),
                            message: "Character cue has no name.".into(),
                        });
                        continue;
                    }
                    scene_characters.insert(name.clone());
                    let record =
                        characters
                            .entry(name.clone())
                            .or_insert_with(|| CharacterReport {
                                name: name.clone(),
                                ..CharacterReport::default()
                            });
                    record.cues += 1;
                    if record.scene_ids.last() != Some(&scene.id) {
                        record.scene_ids.push(scene.id);
                    }
                    if !location.is_empty() && !record.locations.contains(&location) {
                        record.locations.push(location.clone());
                    }
                    speaker = Some((name, p.id, false));
                }
                Element::Dialogue => {
                    report.dialogue_words += words;
                    if words == 0 {
                        continue;
                    }
                    if let Some((name, _, counted)) = speaker.as_mut() {
                        if let Some(record) = characters.get_mut(name) {
                            record.dialogue_words += words;
                            if !*counted {
                                record.speeches += 1;
                                report.speeches += 1;
                                *counted = true;
                            }
                        }
                    } else {
                        issues.push(Issue {
                            code: "orphan_dialogue",
                            scene_id: Some(scene.id),
                            paragraph_id: Some(p.id),
                            message: "Dialogue has no preceding character cue.".into(),
                        });
                    }
                }
                Element::Parenthetical => {}
                _ => {
                    finish_cue(&mut speaker, &mut issues);
                    if p.kind == Element::Action {
                        report.action_words += words;
                    }
                }
            }
        }
        finish_cue(&mut speaker, &mut issues);
        report.characters = scene_characters.into_iter().collect();
        summary.action_words += report.action_words;
        summary.dialogue_words += report.dialogue_words;
        summary.speeches += report.speeches;
        reports.push(report);
    }
    summary.characters = characters.len();
    summary.locations = locations.len();
    summary.issues = issues.len();
    Report {
        summary,
        scenes: reports,
        characters: characters.into_values().collect(),
        issues,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scrupulous_studio_doc::Paragraph;

    #[test]
    fn counts_speeches_and_reports_structural_problems() {
        let mut doc = Document {
            paragraphs: [
                (Element::SceneHeading, "INT. STATION - NIGHT"),
                (Element::Character, "MAYA (V.O.)"),
                (Element::Parenthetical, "(quietly)"),
                (Element::Dialogue, "Wait here."),
                (Element::Dialogue, "Please."),
                (Element::Action, "Rain falls."),
                (Element::Dialogue, "Unassigned words."),
                (Element::Character, "ELI"),
                (Element::SceneHeading, "EXT. STATION - DAY"),
                (Element::Character, "MAYA"),
                (Element::Dialogue, "I know."),
            ]
            .into_iter()
            .enumerate()
            .map(|(i, (kind, text))| Paragraph::new(i as u64 + 1, kind, text))
            .collect(),
            ..Document::default()
        };
        doc.paragraphs[8].omitted = true;
        let report = analyze(&doc);
        assert_eq!(report.summary.scenes, 2);
        assert_eq!(report.summary.omitted_scenes, 1);
        assert_eq!(report.summary.characters, 2);
        assert_eq!(report.summary.locations, 1);
        assert_eq!(report.summary.dialogue_words, 5);
        assert_eq!(report.summary.speeches, 1);
        assert_eq!(report.summary.action_words, 2);
        assert!(
            report
                .issues
                .iter()
                .any(|issue| issue.code == "orphan_dialogue" && issue.paragraph_id == Some(7))
        );
        assert!(
            report
                .issues
                .iter()
                .any(|issue| issue.code == "cue_without_dialogue" && issue.paragraph_id == Some(8))
        );
        assert_eq!(
            report
                .characters
                .iter()
                .find(|c| c.name == "MAYA")
                .map(|c| c.scene_ids.as_slice()),
            Some([1].as_slice())
        );
    }
}
