//! Conservative recovery of common screenplay patterns in unstructured imports.

use super::{
    Document, Element, Id, Paragraph, is_character_cue_candidate, is_plausible_dialogue,
    is_screenplay_scene_heading, is_standalone_parenthetical,
};
use std::collections::BTreeSet;

/// Recognize labels often emitted by screenplay-generating tools.
pub(crate) fn labeled_element(line: &str) -> Option<(Element, &str)> {
    let (label, value) = line.trim().split_once([':', '：'])?;
    let kind = match label.trim().to_ascii_lowercase().as_str() {
        "scene" | "scene heading" | "slugline" | "slug line" => Element::SceneHeading,
        "shot" | "shot cue" | "camera" | "camera shot" => Element::Shot,
        "character" | "character cue" | "speaker" => Element::Character,
        "dialogue" | "dialog" => Element::Dialogue,
        "parenthetical" | "direction" => Element::Parenthetical,
        "action" => Element::Action,
        "transition" => Element::Transition,
        _ => return None,
    };
    let value = value.trim();
    (!value.is_empty()).then_some((kind, value))
}

/// Require corroborating labels before interpreting ordinary colon text as markup.
pub(crate) fn has_labeled_structure(lines: &[&str]) -> bool {
    let mut kinds = Vec::new();
    for line in lines {
        for (kind, _) in line.lines().filter_map(labeled_element) {
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
    }
    (kinds.contains(&Element::Character) && kinds.contains(&Element::Dialogue))
        || (kinds.contains(&Element::SceneHeading) && kinds.len() >= 2)
        || kinds.len() >= 3
}

fn title_case_name(text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 42 || text.contains([':', '!', '?', ',']) {
        return false;
    }
    let name = if let Some((name, suffix)) = text.split_once(" (") {
        if !matches!(
            suffix.to_ascii_uppercase().as_str(),
            "V.O.)" | "O.S.)" | "O.C.)" | "CONT'D)" | "CONT’D)"
        ) {
            return false;
        }
        name
    } else {
        text
    };
    let words: Vec<_> = name.split_whitespace().collect();
    if !(1..=3).contains(&words.len())
        || matches!(
            words[0].to_ascii_lowercase().as_str(),
            "the"
                | "a"
                | "an"
                | "this"
                | "that"
                | "it"
                | "we"
                | "you"
                | "he"
                | "she"
                | "they"
                | "fade"
                | "cut"
                | "close"
                | "wide"
                | "angle"
        )
    {
        return false;
    }
    let valid = words.iter().all(|word| {
        if matches!(*word, "Dr." | "Mr." | "Ms." | "Mrs." | "Prof." | "St.") {
            return true;
        }
        word.split(['-', '\'', '’']).all(|part| {
            let mut chars = part.chars();
            chars.next().is_some_and(char::is_uppercase) && chars.all(|ch| ch.is_alphabetic())
        })
    });
    valid && name.chars().any(char::is_lowercase)
}

/// Infer title-case cues only alongside speech and screenplay evidence.
pub(crate) fn mixed_case_cues(lines: &[&str]) -> Vec<bool> {
    let mut cues = vec![false; lines.len()];
    let has_scene = lines.iter().any(|line| is_screenplay_scene_heading(line));
    for (index, line) in lines.iter().enumerate() {
        if !title_case_name(line) || is_screenplay_scene_heading(line) {
            continue;
        }
        let mut following = lines[index + 1..]
            .iter()
            .copied()
            .filter(|s| !s.trim().is_empty());
        let mut next = following.next();
        if next.is_some_and(is_standalone_parenthetical) {
            next = following.next();
        }
        cues[index] = next.is_some_and(|s| {
            is_plausible_dialogue(s)
                && !is_screenplay_scene_heading(s)
                && !is_character_cue_candidate(s)
        });
    }
    if !has_scene && cues.iter().filter(|cue| **cue).count() < 2 {
        cues.fill(false);
    }
    cues
}

/// Recognize sentence-case camera directions in a document with scene headings.
pub(crate) fn mixed_case_shot(text: &str) -> bool {
    let upper = text.trim().to_uppercase();
    [
        "CLOSE ON ",
        "CLOSE UP ",
        "CLOSE-UP ",
        "EXTREME CLOSE-UP ",
        "EXTREME CLOSE UP ",
        "WIDE SHOT",
        "ANGLE ON ",
        "ANGLE AT ",
        "ANOTHER ANGLE",
        "TRACKING SHOT",
        "AERIAL SHOT",
        "TWO SHOT",
    ]
    .iter()
    .any(|prefix| upper.starts_with(prefix))
}

fn safe_to_rewrite(p: &Paragraph) -> bool {
    p.style_ranges.is_empty()
        && p.revision_ranges.is_empty()
        && p.deletion_marks.is_empty()
        && p.revision.is_none()
        && p.alternate_dialogue.is_none()
        && p.subtitle_timing.is_none()
        && !p.markup_directive
        && !p.markup_quote
}

/// Recover labeled elements in generic imported paragraphs. Explicit source types and
/// paragraphs with text-offset annotations are left alone.
pub(super) fn repair_labeled_elements(doc: &mut Document, explicit: &BTreeSet<Id>) {
    let lines: Vec<_> = doc.paragraphs.iter().map(|p| p.text.as_str()).collect();
    if !has_labeled_structure(&lines) {
        return;
    }
    let mut result = Vec::with_capacity(doc.paragraphs.len());
    let paragraphs = std::mem::take(&mut doc.paragraphs);
    let mut extra_budget = scrupulous_studio_doc::MAX_PARAGRAPHS.saturating_sub(paragraphs.len());
    for mut paragraph in paragraphs {
        if explicit.contains(&paragraph.id)
            || !matches!(paragraph.kind, Element::Action | Element::General)
            || !safe_to_rewrite(&paragraph)
            || paragraph
                .text
                .lines()
                .next()
                .and_then(labeled_element)
                .is_none()
        {
            result.push(paragraph);
            continue;
        }
        let mut parts: Vec<(Element, String)> = Vec::new();
        for line in paragraph.text.lines() {
            if let Some((kind, value)) = labeled_element(line) {
                parts.push((kind, value.to_owned()));
            } else if let Some((_, value)) = parts.last_mut() {
                value.push('\n');
                value.push_str(line);
            }
        }
        // Allocate before modifying anything, and respect the document's paragraph limit.
        let extra = parts.len().saturating_sub(1);
        if extra > extra_budget || doc.next_id.checked_add(extra as Id).is_none() {
            result.push(paragraph);
            continue;
        }
        extra_budget -= extra;
        let mut parts = parts.into_iter();
        if let Some((kind, value)) = parts.next() {
            paragraph.kind = kind;
            paragraph.text = value;
            if kind == Element::SceneHeading {
                paragraph.style.bold = true;
            }
            result.push(paragraph);
            for (kind, value) in parts {
                let id = doc.next_id;
                doc.next_id += 1;
                result.push(Paragraph::new(id, kind, value));
            }
        }
    }
    doc.paragraphs = result;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn elements(doc: &Document) -> Vec<(Element, &str)> {
        doc.paragraphs
            .iter()
            .map(|p| (p.kind, p.text.as_str()))
            .collect()
    }

    #[test]
    fn labeled_ai_drafts_import_in_text_and_fountain() {
        let source = "Scene: INT. LAB - NIGHT\nShot: CLOSE ON the monitor\nCharacter: Alice\nParenthetical: (quietly)\nDialogue: I can see it.\nAction: The lights flicker.\nTransition: CUT TO:";
        let expected = vec![
            (Element::SceneHeading, "INT. LAB - NIGHT"),
            (Element::Shot, "CLOSE ON the monitor"),
            (Element::Character, "Alice"),
            (Element::Parenthetical, "(quietly)"),
            (Element::Dialogue, "I can see it."),
            (Element::Action, "The lights flicker."),
            (Element::Transition, "CUT TO:"),
        ];
        for (format, doc) in [
            ("text", super::super::read_unformatted(source).unwrap()),
            ("fountain", crate::fountain::read(source).unwrap()),
        ] {
            doc.validate().unwrap();
            assert_eq!(elements(&doc), expected, "{format}");
        }
    }

    #[test]
    fn mixed_case_speakers_use_scene_and_speech_context() {
        let source = "INT. LAB - NIGHT\n\nAlice (V.O.)\n(quietly)\nI can see it.\n\nDr. Lane\nWe should leave.";
        for doc in [
            super::super::read_unformatted(source).unwrap(),
            crate::fountain::read(source).unwrap(),
        ] {
            let paragraphs = elements(&doc);
            assert!(
                paragraphs
                    .iter()
                    .any(|(kind, text)| *kind == Element::Character
                        && text.eq_ignore_ascii_case("Alice (V.O.)"))
            );
            assert!(
                paragraphs
                    .iter()
                    .any(|(kind, text)| *kind == Element::Character
                        && text.eq_ignore_ascii_case("Dr. Lane"))
            );
            assert!(paragraphs.contains(&(Element::Parenthetical, "(quietly)")));
            assert!(paragraphs.contains(&(Element::Dialogue, "I can see it.")));
            assert!(paragraphs.contains(&(Element::Dialogue, "We should leave.")));
        }
    }

    #[test]
    fn sentence_case_camera_directions_import_with_scene_context() {
        let source = "INT. LAB - NIGHT\n\nClose on the monitor\n\nAlice\nI can see it.";
        for doc in [
            super::super::read_unformatted(source).unwrap(),
            crate::fountain::read(source).unwrap(),
        ] {
            let paragraphs = elements(&doc);
            assert!(paragraphs.contains(&(Element::Shot, "Close on the monitor")));
            assert!(
                paragraphs
                    .iter()
                    .any(|(kind, text)| *kind == Element::Character
                        && text.eq_ignore_ascii_case("Alice"))
            );
            assert!(paragraphs.contains(&(Element::Dialogue, "I can see it.")));
        }
        assert!(!has_labeled_structure(&["Action: The door opens."]));
    }

    #[test]
    fn ordinary_prose_and_explicit_elements_are_preserved() {
        assert!(!has_labeled_structure(&["Action: The door opens."]));
        assert!(!mixed_case_cues(&["The Door", "It opens."]).contains(&true));
        let mut doc = Document::default();
        doc.paragraphs = vec![
            Paragraph::new(1, Element::Action, "Character: Alice"),
            Paragraph::new(2, Element::Action, "Dialogue: Hello."),
        ];
        doc.next_id = 3;
        super::super::classify_imported_screenplay_preserving(&mut doc, &BTreeSet::from([1]));
        assert_eq!(doc.paragraphs[0].text, "Character: Alice");
        assert_eq!(doc.paragraphs[0].kind, Element::Action);
        assert_eq!(doc.paragraphs[1].kind, Element::Dialogue);
    }
}
