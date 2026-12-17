//! Contextual screenplay cues shared by the text readers and paragraph classifier.
//! Rules describe formatting and ordinary language. Speaker identities are learned
//! only from repeated cues in the current document.

use super::super::{
    Document, Element, Id, is_act_or_end_marker, is_character_cue_candidate, is_plausible_dialogue,
    is_screenplay_scene_heading, is_screenplay_transition, is_standalone_parenthetical,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

mod wording {
    use super::{BTreeMap, BTreeSet, OnceLock};

    fn normalize(text: &str) -> String {
        text.trim()
            .to_lowercase()
            .replace(['’', '‘', 'ʼ'], "'")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn sections() -> &'static BTreeMap<&'static str, BTreeSet<String>> {
        static SECTIONS: OnceLock<BTreeMap<&'static str, BTreeSet<String>>> = OnceLock::new();
        SECTIONS.get_or_init(|| {
            let mut sections = BTreeMap::<&str, BTreeSet<String>>::new();
            // Each element has its own editable file. Sections distinguish
            // different kinds of evidence within an element.
            let files = [
                include_str!("screenplay_patterns/action.txt"),
                include_str!("screenplay_patterns/character.txt"),
                include_str!("screenplay_patterns/dialogue.txt"),
                include_str!("screenplay_patterns/parenthetical.txt"),
                include_str!("screenplay_patterns/scene_heading.txt"),
                include_str!("screenplay_patterns/shot.txt"),
                include_str!("screenplay_patterns/transition.txt"),
            ];
            for source in files {
                let mut section = "";
                for line in source.lines().map(str::trim) {
                    if line.is_empty() || line.starts_with('#') {
                        continue;
                    }
                    if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                        section = name;
                        sections.entry(section).or_default();
                    } else if !section.is_empty() {
                        sections.entry(section).or_default().insert(normalize(line));
                    }
                }
            }
            sections
        })
    }

    pub(super) fn exact(section: &str, text: &str) -> bool {
        sections()
            .get(section)
            .is_some_and(|entries| entries.contains(&normalize(text)))
    }

    pub(super) fn entries(section: &str) -> impl Iterator<Item = &'static str> {
        sections()
            .get(section)
            .into_iter()
            .flatten()
            .map(String::as_str)
    }

    pub(super) fn starts(section: &str, text: &str) -> bool {
        let Some(entries) = sections().get(section) else {
            return false;
        };
        let text = normalize(text);
        if entries.contains(&text) {
            return true;
        }
        for (index, ch) in text.char_indices() {
            if ch.is_whitespace() && entries.contains(&text[..index]) {
                return true;
            }
            if ch == ':' && entries.contains(&text[..index + 1]) {
                return true;
            }
        }
        false
    }

    pub(super) fn scene_prefix(text: &str) -> bool {
        let text = normalize(text);
        sections().get("scene_prefixes").is_some_and(|prefixes| {
            prefixes.iter().any(|prefix| {
                if prefix.ends_with('.') {
                    text.starts_with(prefix)
                } else {
                    text.strip_prefix(prefix)
                        .is_some_and(|rest| rest.starts_with(' ') && rest.len() > 1)
                }
            })
        })
    }
}

pub(crate) fn scene_prefix(text: &str) -> bool {
    wording::scene_prefix(text)
        || (uppercase(text) && wording::exact("standalone_scene_times", text))
}

pub(crate) fn scene_times() -> impl Iterator<Item = &'static str> {
    wording::entries("scene_times")
}

/// Check one or more parenthesized cue extensions, including combined cues.
pub(crate) fn valid_cue_extensions(mut suffix: &str) -> bool {
    let mut count = 0;
    while !suffix.trim().is_empty() && count < 4 {
        let Some(rest) = suffix.trim().strip_prefix('(') else {
            return false;
        };
        let Some((extension, remaining)) = rest.split_once(')') else {
            return false;
        };
        if !extension.split(',').all(|part| {
            let part = part.trim();
            !part.is_empty() && wording::exact("cue_extensions", part)
        }) {
            return false;
        }
        count += 1;
        suffix = remaining;
    }
    count > 0 && suffix.trim().is_empty()
}

/// Exact transition phrases from the editable wording list.
pub(crate) fn transition_wording(text: &str) -> bool {
    wording::exact(
        "transition_phrases",
        text.trim().trim_end_matches([':', '.']),
    )
}

fn plain(text: &str) -> String {
    if text.contains(['*', '_']) {
        scrupulous_studio_doc::emphasis::plain_text(text)
            .trim()
            .to_owned()
    } else {
        text.trim().to_owned()
    }
}

fn uppercase(text: &str) -> bool {
    text.chars().any(char::is_alphabetic) && !text.chars().any(char::is_lowercase)
}

/// Camera directions often start with ANGLE, CLOSE ON, or ON. Restrict the
/// shorter ON form to compact uppercase fragments to avoid prose sentences.
pub(crate) fn is_shot(text: &str, in_screenplay: bool) -> bool {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 100 || !text.chars().any(char::is_alphabetic) {
        return false;
    }
    let upper = text.to_uppercase();
    if !uppercase(text) {
        // A camera phrase embedded in a descriptive sentence remains Action.
        let clause = [" AS ", " WHILE ", " THEN ", " AND "]
            .iter()
            .any(|part| upper.contains(part));
        if text.chars().count() > 60
            || clause
            || (text.ends_with(['.', '!', '?']) && text.chars().count() > 35)
        {
            return false;
        }
    }
    if wording::starts("shot_prefixes", text) {
        return text.chars().count() <= 60 || !text.contains(['.', '!', '?']);
    }
    if in_screenplay
        && uppercase(text)
        && text.split_whitespace().count() <= 8
        && !text.contains([',', '.', '!', '?', ';'])
        && !words(text).iter().skip(2).any(|word| action_verb(word))
        && wording::starts("shot_fragments", text)
    {
        return true;
    }
    if (upper.starts_with("BACK TO ") || upper.starts_with("INSERT "))
        && uppercase(text)
        && !text.ends_with(['.', '!', '?'])
    {
        return true;
    }
    in_screenplay
        && uppercase(text)
        && upper.starts_with("ON ")
        && text.split_whitespace().count() <= 7
        && !text.ends_with(['.', '!', '?'])
        && !words(text).iter().skip(2).any(|word| action_verb(word))
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace()
        .take(12)
        .map(|word| {
            word.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'' && c != '’')
                .to_ascii_lowercase()
                .replace('’', "'")
        })
        .collect()
}

fn action_verb(word: &str) -> bool {
    wording::exact("action_verbs", word)
}

/// Descriptive third-person action and audience-camera narration are useful
/// negative evidence when deciding whether an untyped line is spoken.
pub(crate) fn narrative_action(text: &str) -> bool {
    let w = words(text);
    if w.len() < 2 {
        return false;
    }
    let first = w[0].as_str();
    if matches!(first, "we" | "you")
        && matches!(w[1].as_str(), "see" | "hear" | "watch" | "follow")
        && !text
            .split_whitespace()
            .nth(1)
            .is_some_and(|s| s.ends_with(','))
    {
        return true;
    }
    if text.ends_with(['?', '!']) || text.contains(['“', '”', '"']) {
        return false;
    }
    let descriptive = wording::exact("action_subjects", first);
    let verb = w.iter().enumerate().take(7).skip(1).any(|(index, word)| {
        action_verb(word) && !matches!(w[index - 1].as_str(), "is" | "are" | "was" | "were" | "be")
    });
    (descriptive && verb)
        || (wording::starts("action_openings", text)
            && (verb
                || !text.ends_with(['.', '!', '?'])
                || text.eq_ignore_ascii_case("a beat")
                || text.eq_ignore_ascii_case("a pause")))
}

/// Speech evidence is deliberately used near a cue, never as a global label.
pub(crate) fn speech_evidence(text: &str) -> bool {
    let text = text.trim();
    if text.is_empty()
        || text.chars().count() > 700
        || is_screenplay_scene_heading(text)
        || is_screenplay_transition(text)
        || is_shot(text, true)
        || is_act_or_end_marker(text)
        || is_standalone_parenthetical(text)
        || narrative_action(text)
    {
        return false;
    }
    if is_plausible_dialogue(text) {
        return true;
    }
    let w = words(text);
    if w.is_empty() {
        return false;
    }
    if wording::starts("dialogue_openings", text) {
        return true;
    }
    // A complete sentence or a short reply can follow a cue even when it has
    // no stereotypical dialogue opening.
    !cue_shape(text)
        && (!uppercase(text) || (w.len() >= 2 && text.ends_with(['.', '?', '!'])))
        && (text.ends_with(['.', '?', '!', '”', '"', '…'])
            || (w.len() <= 4 && !text.ends_with(':')))
}

pub(crate) fn delivery_direction(text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() || text.chars().count() > 80 {
        return false;
    }
    if is_standalone_parenthetical(text) {
        return true;
    }
    if text.starts_with('[') && text.ends_with(']') {
        return true;
    }
    if text.ends_with(['.', '!', '?', ':']) {
        return false;
    }
    wording::starts("delivery_prefixes", text) || wording::starts("reaction_prefixes", text)
}

fn cue_shape(text: &str) -> bool {
    let text = text.trim().trim_end_matches(['^', ' ']).trim();
    if text.is_empty()
        || text.chars().count() > 42
        || is_screenplay_scene_heading(text)
        || is_screenplay_transition(text)
        || is_shot(text, true)
        || is_act_or_end_marker(text)
        || delivery_direction(text)
        || narrative_action(text)
    {
        return false;
    }
    let base = text.split(" (").next().unwrap_or(text);
    let first = base
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    if wording::exact("cue_exclusions", &first) {
        return false;
    }
    is_character_cue_candidate(text) || super::title_case_name(text) || role_cue(base)
}

fn role_cue(text: &str) -> bool {
    let base = text.split(" (").next().unwrap_or(text).trim();
    let base = base
        .rsplit_once(' ')
        .filter(|(_, suffix)| {
            suffix
                .trim_start_matches('#')
                .chars()
                .all(|c| c.is_ascii_digit())
                && !suffix.is_empty()
        })
        .map_or(base, |(name, _)| name);
    wording::exact("character_roles", base)
}

fn cue_key(text: &str) -> String {
    text.trim()
        .trim_end_matches(['^', ' '])
        .split(" (")
        .next()
        .unwrap_or(text)
        .trim()
        .to_uppercase()
}

fn next_visible(lines: &[&str]) -> Vec<usize> {
    let mut next = vec![lines.len(); lines.len() + 1];
    for i in (0..lines.len()).rev() {
        next[i] = if lines[i].trim().is_empty() {
            next[i + 1]
        } else {
            i
        };
    }
    next
}

/// Find cue-shaped lines using the following speech and repetition within
/// this document. No character-name dictionary is used.
pub(crate) fn cue_mask(lines: &[&str], has_scene: bool) -> Vec<bool> {
    let mut result = vec![false; lines.len()];
    let next = next_visible(lines);
    let mut occurrences = BTreeMap::<String, usize>::new();
    for line in lines.iter().filter(|line| cue_shape(line)) {
        *occurrences.entry(cue_key(line)).or_default() += 1;
    }
    for (index, line) in lines.iter().enumerate() {
        if !cue_shape(line) {
            continue;
        }
        let mut following = next[index + 1];
        for _ in 0..2 {
            if following < lines.len() && delivery_direction(lines[following]) {
                following = next[following + 1];
            } else {
                break;
            }
        }
        if following >= lines.len() || !speech_evidence(lines[following]) {
            continue;
        }
        // A second name-shaped line without sentence punctuation is more
        // likely a cue than speech.
        let next_line = lines[following].trim();
        if cue_shape(next_line)
            && !next_line.ends_with(['.', '?', '!', '"', '”'])
            && !is_plausible_dialogue(next_line)
        {
            continue;
        }
        let repeated = occurrences.get(&cue_key(line)).copied().unwrap_or(0) > 1;
        if has_scene
            || repeated
            || ((uppercase(line) || role_cue(line)) && is_plausible_dialogue(next_line))
        {
            result[index] = true;
        }
    }
    result
}

/// Recover generic paragraphs in place, leaving explicit source types intact.
pub(crate) fn recover_paragraphs(doc: &mut Document, explicit: &BTreeSet<Id>) {
    let lines: Vec<String> = doc.paragraphs.iter().map(|p| plain(&p.text)).collect();
    let refs: Vec<&str> = lines.iter().map(String::as_str).collect();
    let has_scene = doc
        .paragraphs
        .iter()
        .any(|p| p.kind == Element::SceneHeading || is_screenplay_scene_heading(&p.text));
    let cues = cue_mask(&refs, has_scene);
    let next = next_visible(&refs);
    let generic = |p: &scrupulous_studio_doc::Paragraph| {
        matches!(p.kind, Element::Action | Element::General) && !explicit.contains(&p.id)
    };
    for index in 0..doc.paragraphs.len() {
        if cues[index] && generic(&doc.paragraphs[index]) {
            doc.paragraphs[index].kind = Element::Character;
        }
    }
    for index in 0..doc.paragraphs.len() {
        if doc.paragraphs[index].kind != Element::Character {
            continue;
        }
        let mut following = next[index + 1];
        let mut directions = Vec::new();
        while following < refs.len()
            && directions.len() < 2
            && delivery_direction(refs[following])
            && generic(&doc.paragraphs[following])
        {
            directions.push(following);
            following = next[following + 1];
        }
        if following >= refs.len()
            || !speech_evidence(refs[following])
            || !generic(&doc.paragraphs[following])
            || cues[following]
        {
            continue;
        }
        for direction in directions {
            doc.paragraphs[direction].kind = Element::Parenthetical;
        }
        doc.paragraphs[following].kind = Element::Dialogue;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scrupulous_studio_doc::Paragraph;

    #[test]
    fn camera_and_scene_syntax_respect_sentence_context() {
        for shot in [
            "ANGLE ON THE DOOR",
            "ANGLE - THE HALL",
            "CLOSE ON THE SCREEN",
            "ON THE FLOOR",
            "Close on the screen",
            "ANGLE THEIR POV",
            "BACK ON THE CLOCK",
            "ON DAWN",
            "ANOTHER ANGLE: THE DOOR",
            "WIDER: THE ROOM",
        ] {
            assert!(is_shot(shot, true), "{shot}");
        }
        for action in [
            "Angle on the door as it swings open.",
            "On the floor, a bag lies open.",
            "She turns toward the door.",
            "On the floor lies a bag.",
            "Back on the phone, she waits.",
        ] {
            assert!(!is_shot(action, true), "{action}");
        }
        assert!(scene_prefix("INT. ROOM - DAY"));
        assert!(scene_prefix("EXT/INT. VEHICLE - NIGHT"));
        assert!(scene_prefix("EXT HALL - DAY"));
        assert!(!scene_prefix("The interior of the room."));
        assert!(scene_prefix("THE NEXT MORNING"));
        assert!(!scene_prefix("The next morning"));
    }

    #[test]
    fn cue_extensions_and_reaction_directions_use_generic_wording() {
        assert!(valid_cue_extensions("(V.O.) (CONT'D)"));
        assert!(valid_cue_extensions("(O.S., CONT’D)"));
        assert!(valid_cue_extensions("(ON THE RADIO)"));
        assert!(!valid_cue_extensions("(quietly)"));
        assert!(super::super::title_case_name("Officer (V.O.) (CONT'D)"));
        assert!(delivery_direction("off their looks"));
    }

    #[test]
    fn relative_slugs_and_radio_cues_import_in_text_and_fountain() {
        let source = "INT. ROOM - DAY\n\nOfficer (ON THE RADIO)\nI can hear you.\n\nTHE NEXT MORNING\n\nBACK ON THE CLOCK";
        for doc in [
            crate::text::read_unformatted(source).unwrap(),
            crate::fountain::read(source).unwrap(),
        ] {
            assert!(doc.paragraphs.iter().any(|p| {
                p.kind == Element::Character
                    && p.text.eq_ignore_ascii_case("Officer (ON THE RADIO)")
            }));
            assert!(
                doc.paragraphs
                    .iter()
                    .any(|p| { p.kind == Element::SceneHeading && p.text == "THE NEXT MORNING" })
            );
            assert!(
                doc.paragraphs
                    .iter()
                    .any(|p| { p.kind == Element::Shot && p.text == "BACK ON THE CLOCK" })
            );
        }
    }

    #[test]
    fn speech_and_action_are_distinguished_by_context() {
        for speech in [
            "Are you sure?",
            "What if we leave?",
            "No way.",
            "I don’t know.",
            "THE DOOR IS OPEN.",
            "You see, we have time.",
        ] {
            assert!(speech_evidence(speech), "{speech}");
        }
        for action in [
            "She turns toward the door.",
            "The lights flicker.",
            "We see the room.",
            "A beat",
        ] {
            assert!(narrative_action(action), "{action}");
            assert!(!speech_evidence(action), "{action}");
        }
    }

    #[test]
    fn recover_turns_and_preserve_explicit_types() {
        let mut doc = Document::default();
        let lines = [
            "INT. ROOM - DAY",
            "OFFICER",
            "to him",
            "The door is open.",
            "She turns toward the door.",
            "ANGLE ON THE DOOR",
            "BLACK OUT.",
        ];
        doc.paragraphs = lines
            .iter()
            .enumerate()
            .map(|(i, line)| Paragraph::new(i as Id + 1, Element::Action, *line))
            .collect();
        doc.next_id = 8;
        crate::text::classify_imported_screenplay(&mut doc);
        let kinds: Vec<_> = doc.paragraphs.iter().map(|p| p.kind).collect();
        assert_eq!(
            kinds,
            [
                Element::SceneHeading,
                Element::Character,
                Element::Parenthetical,
                Element::Dialogue,
                Element::Action,
                Element::Shot,
                Element::Transition,
            ]
        );
        let mut protected = Document::default();
        protected.paragraphs = vec![Paragraph::new(1, Element::Action, "ANGLE ON THE DOOR")];
        protected.next_id = 2;
        crate::text::classify_imported_screenplay_preserving(&mut protected, &BTreeSet::from([1]));
        assert_eq!(protected.paragraphs[0].kind, Element::Action);
    }
}
