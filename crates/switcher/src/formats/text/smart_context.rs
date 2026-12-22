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

    macro_rules! screenplay_pattern_shards {
        ($folder:literal) => {
            screenplay_pattern_shards!($folder, [
                A, B, C, D, E, F, G, H, I, J, K, L, M,
                N, O, P, Q, R, S, T, U, V, W, X, Y, Z, Other
            ])
        };
        ($folder:literal, [$($letter:ident),*]) => {
            [$(include_str!(concat!(
                "screenplay_patterns/", $folder, "/", $folder, "_", stringify!($letter), ".txt"
            ))),*]
        };
    }

    pub(super) fn normalize(text: &str) -> String {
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
            // Each element has A–Z and Other files. Sections distinguish
            // different kinds of evidence within each element.
            let files = [
                screenplay_pattern_shards!("action"),
                screenplay_pattern_shards!("character"),
                screenplay_pattern_shards!("dialogue"),
                screenplay_pattern_shards!("parenthetical"),
                screenplay_pattern_shards!("scene_heading"),
                screenplay_pattern_shards!("section"),
                screenplay_pattern_shards!("shot"),
                screenplay_pattern_shards!("transition"),
            ];
            for source in files.into_iter().flatten() {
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

    pub(super) fn prefix_matches(
        section: &str,
        prefix: &str,
    ) -> impl Iterator<Item = &'static str> {
        let prefix = prefix.to_owned();
        let range_start = prefix.clone();
        sections()
            .get(section)
            .into_iter()
            .flat_map(move |entries| entries.range(range_start.clone()..))
            .take_while(move |entry| entry.starts_with(&prefix))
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

    pub(super) fn phrase_start(section: &str, text: &str) -> bool {
        let Some(entries) = sections().get(section) else {
            return false;
        };
        let text = normalize(text);
        entries.contains(&text)
            || text.char_indices().any(|(index, ch)| {
                (ch.is_whitespace() || matches!(ch, ',' | '.' | '!' | '?' | ':'))
                    && entries.contains(&text[..index])
            })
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

/// A location and time without an interior/exterior prefix. Use only with
/// independent screenplay context, since ordinary documents can contain dashes.
pub(crate) fn bare_scene_heading(text: &str) -> bool {
    let text = text.trim();
    if text.chars().count() > 100 || !uppercase(text) {
        return false;
    }
    let Some((location, time)) = [" - ", " – ", " — "]
        .iter()
        .find_map(|separator| text.split_once(separator))
    else {
        return false;
    };
    let time = time.trim().trim_end_matches('.');
    wording::exact("scene_locations", location)
        && (wording::exact("scene_times", time) || wording::exact("standalone_scene_times", time))
}

/// Require an existing slug, multiple bare slugs, or a corroborating speaker.
pub(crate) fn has_scene_context(lines: &[&str]) -> bool {
    if lines.iter().any(|line| is_screenplay_scene_heading(line)) {
        return true;
    }
    let bare_count = lines.iter().filter(|line| bare_scene_heading(line)).count();
    bare_count >= 2 || (bare_count == 1 && cue_mask(lines, false).contains(&true))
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
    let text = text.trim().trim_end_matches([':', '.']);
    wording::exact("transition_phrases", text) || wording::exact("transition_variants", text)
}

pub(crate) fn section_marker(text: &str) -> bool {
    let text = text
        .trim()
        .trim_matches(['*', '_', '-', '=', '~', '.', '•', ':']);
    wording::exact("section_markers", text)
        || (uppercase(text)
            && [": ", " - ", " – ", " — "].iter().any(|separator| {
                text.split_once(separator).is_some_and(|(heading, title)| {
                    heading.trim().starts_with("ACT ")
                        && !title.trim().is_empty()
                        && wording::exact("section_markers", heading)
                })
            }))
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
    // A capitalized camera instruction can run straight into mixed-case action.
    // Sentence-case prose keeps the stricter checks below.
    if in_screenplay && text.chars().count() <= 700 {
        let lower = text.to_ascii_lowercase();
        if wording::entries("shot_inline_prefixes").any(|prefix| {
            lower.strip_prefix(prefix).is_some_and(|rest| {
                rest.starts_with(char::is_whitespace)
                    && text.get(..prefix.len()).is_some_and(uppercase)
                    && rest.chars().any(char::is_lowercase)
            })
        }) {
            return true;
        }
    }
    // Some imports put a camera label and the following action on one line.
    // Only accept an uppercase label with an explicit separator.
    if in_screenplay
        && [" - ", " – ", " — ", ":"].iter().any(|separator| {
            text.split_once(separator).is_some_and(|(label, body)| {
                let label = label.trim();
                uppercase(label)
                    && label.chars().count() <= 60
                    && !label.contains(['.', '!', '?'])
                    && !body.trim().is_empty()
                    && wording::starts("shot_labels", label)
            })
        })
    {
        return true;
    }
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
    if in_screenplay && !text.ends_with(['.', '!', '?']) {
        if uppercase(text) && wording::exact("shot_standalone", text.trim_end_matches(':')) {
            return true;
        }
        let technical = [
            "establishing shot",
            "medium close",
            "wide-angle shot",
            "low-angle shot",
            "high-angle shot",
            "over-the-shoulder shot",
            "rack focus",
            "zoom in",
            "zoom out",
        ];
        let lower = text.to_lowercase();
        let clear_mixed_case = technical.iter().any(|prefix| lower.starts_with(prefix));
        let ambiguous = ["hold on", "focus on", "from ", "in profile"];
        let ambiguous = ambiguous.iter().any(|prefix| lower.starts_with(prefix));
        if !ambiguous
            && (uppercase(text) || clear_mixed_case)
            && (wording::phrase_start("shot_framing", text)
                || wording::phrase_start("shot_movement", text))
        {
            return true;
        }
        if uppercase(text)
            && (wording::exact("shot_framing", text)
                && matches!(
                    lower.as_str(),
                    "from above" | "from below" | "from behind" | "from the side" | "in profile"
                ))
        {
            return true;
        }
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
    if ["action_movement", "action_expression", "action_environment"]
        .iter()
        .any(|section| wording::phrase_start(section, text))
    {
        return true;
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
    if dialogue_wording(text) {
        return true;
    }
    // A complete sentence or a short reply can follow a cue even when it has
    // no stereotypical dialogue opening.
    !cue_shape(text)
        && (!uppercase(text) || (w.len() >= 2 && text.ends_with(['.', '?', '!'])))
        && (text.ends_with(['.', '?', '!', '”', '"', '…'])
            || (w.len() <= 4 && !text.ends_with(':')))
}

pub(crate) fn dialogue_wording(text: &str) -> bool {
    short_dialogue_reply(text)
        || wording::starts("dialogue_openings", text)
        || [
            "dialogue_questions",
            "dialogue_responses",
            "dialogue_requests",
        ]
        .iter()
        .any(|section| wording::phrase_start(section, text))
}

pub(crate) fn short_dialogue_reply(text: &str) -> bool {
    wording::exact(
        "dialogue_short_replies",
        text.trim_end().trim_end_matches(['.', '!', '?', '…']),
    )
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
    wording::starts("delivery_prefixes", text)
        || wording::starts("reaction_prefixes", text)
        || wording::phrase_start("delivery_variants", text)
        || wording::exact("delivery_fragments", text)
}

fn cue_shape(text: &str) -> bool {
    let text = text.trim().trim_end_matches(['^', ' ']).trim();
    if text.is_empty()
        || text.chars().count() > 42
        || is_screenplay_scene_heading(text)
        || bare_scene_heading(text)
        || is_screenplay_transition(text)
        || is_shot(text, true)
        || is_act_or_end_marker(text)
        || short_dialogue_reply(text)
        || delivery_direction(text)
        || narrative_action(text)
    {
        return false;
    }
    let base = text.split(" (").next().unwrap_or(text);
    if role_cue(base) {
        return true;
    }
    let first = base
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    if wording::exact("cue_exclusions", &first) {
        return false;
    }
    is_character_cue_candidate(text) || super::title_case_name(text)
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
    if wording::exact("character_roles", base) {
        return true;
    }
    let words: Vec<_> = base.split_whitespace().collect();
    if words.len() < 2 || words.len() > 8 {
        return false;
    }
    for start in 0..=2.min(words.len() - 1) {
        if start > 0 && !wording::exact("role_modifiers", &words[..start].join(" ")) {
            continue;
        }
        for end in (start + 1)..=words.len() {
            if wording::exact("character_roles", &words[start..end].join(" "))
                && (end == words.len()
                    || wording::exact("role_qualifiers", &words[end..].join(" ")))
            {
                return true;
            }
        }
    }
    false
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
            || ((uppercase(line) || role_cue(line))
                && (is_plausible_dialogue(next_line) || short_dialogue_reply(next_line)))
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
    let has_scene = has_scene_context(&refs)
        || doc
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
    fn generic_locations_require_screenplay_context() {
        assert!(bare_scene_heading("HALLWAY - NIGHT"));
        assert!(!bare_scene_heading("Hallway - night"));
        assert!(!bare_scene_heading("HALLWAY - THE NEXT STEP"));
        assert!(!has_scene_context(&["HALLWAY - NIGHT"]));
        assert!(has_scene_context(&["HALLWAY - NIGHT", "KITCHEN - DAY"]));
        assert!(has_scene_context(&[
            "HALLWAY - NIGHT",
            "OFFICER",
            "I can hear you.",
        ]));

        let source =
            "HALLWAY - NIGHT\n\nOlder Nurse on the Radio\nI can hear you.\n\nKITCHEN - DAY";
        for doc in [
            crate::text::read_unformatted(source).unwrap(),
            crate::fountain::read(source).unwrap(),
        ] {
            assert!(
                doc.paragraphs
                    .iter()
                    .any(|p| { p.kind == Element::SceneHeading && p.text == "HALLWAY - NIGHT" })
            );
            assert!(doc.paragraphs.iter().any(|p| {
                p.kind == Element::Character
                    && p.text.eq_ignore_ascii_case("Older Nurse on the Radio")
            }));
            assert!(
                doc.paragraphs
                    .iter()
                    .any(|p| { p.kind == Element::Dialogue && p.text == "I can hear you." })
            );
        }
    }

    #[test]
    fn new_wording_sections_are_used_with_context() {
        assert!(role_cue("second nurse on the radio"));
        assert!(!role_cue("someone in the hall speaks"));
        assert!(dialogue_wording("What do you mean by that?"));
        assert!(dialogue_wording("Please don't go."));
        assert!(narrative_action("She glances down at the phone."));
        assert!(narrative_action("The lights go out one by one."));
        assert!(delivery_direction("in a low, quiet voice"));
        assert!(is_shot("RACK FOCUS TO THE DOOR", true));
        assert!(is_shot("Establishing shot of the room", true));
        assert!(!is_shot("Hold on to the door.", true));
        assert!(transition_wording("FADE OUT TO BLACK."));
        assert!(section_marker("END OF EPISODE."));
        assert!(!is_screenplay_transition("END OF EPISODE."));
    }

    #[test]
    fn unformatted_import_recovers_act_markers_and_short_cues() {
        let source = "INT. EXAM ROOM - NIGHT\n\nACT II: THE CALL\n\nNight shift nurse\n\
                      loud whisper\nGOOD QUESTION\n\nWIDER\n\nEND OF ACT II\n\nFADE TO BLACK.";
        let doc = crate::text::read_unformatted(source).unwrap();
        let elements: Vec<_> = doc.paragraphs.iter().map(|p| p.kind).collect();
        assert_eq!(
            elements,
            [
                Element::SceneHeading,
                Element::Centered,
                Element::Character,
                Element::Parenthetical,
                Element::Dialogue,
                Element::Shot,
                Element::Centered,
                Element::Transition,
            ],
            "recovered text: {}",
            crate::screenplay_recovery::recover_source(source).text
        );
    }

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
    fn camera_labels_can_precede_long_action_on_the_same_line() {
        let line = "BACK ON THE FIELD - The players gather near the sideline as the crowd slowly makes its way down from the stands.";
        assert!(is_shot(line, true));
        assert!(!is_shot(line, false));
        assert!(is_shot("ON SCREEN: The message fills the display.", true));
        assert!(is_shot("FLASH CUT - The hallway is suddenly empty.", true));
        assert!(!is_shot("Back on the field, the players gather.", true));
        assert!(!is_shot("Back on his feet, the player stands.", true));
        assert!(is_shot(
            "CLOSE ON the folded note as the page turns in the draft.",
            true
        ));
        assert!(!is_shot("Close on the door as it swings open.", true));
    }

    #[test]
    fn expanded_generic_cues_are_available_to_each_element() {
        assert!(bare_scene_heading("FUNERAL HOME VIEWING ROOM - NIGHT"));
        assert!(role_cue("pie shop employee"));
        assert!(narrative_action(
            "He slides the receipt across the counter."
        ));
        assert!(dialogue_wording("Can you make out the writing?"));
        assert!(delivery_direction("with a look of recognition"));
        assert!(transition_wording("CLOCK WIPE TO THE NEXT SCENE"));
        assert!(section_marker("ACT THREE BREAK"));
        assert!(!transition_wording("ACT THREE BREAK"));
    }

    #[test]
    fn group_and_screen_cues_are_available() {
        assert!(role_cue("kids in red"));
        assert!(role_cue("the boys"));
        assert!(narrative_action("The kids all blink at once."));
        assert!(is_shot("ANGLE VIDEO SCREEN", true));
        assert!(delivery_direction("in a high voice"));
        assert!(dialogue_wording("Can you hear me in the back?"));
        assert!(transition_wording("DISSOLVE BACK TO:"));
        assert!(section_marker("ACT THREE START"));
        assert!(!transition_wording("ACT THREE START"));
    }

    #[test]
    fn expanded_import_cues_cover_generic_staging() {
        assert!(bare_scene_heading("SCHOOL AUDITORIUM ENTRANCE - NIGHT"));
        assert!(role_cue("news desk editor"));
        assert!(narrative_action("The visitor moves aside to make room."));
        assert!(is_shot("ANGLE: THE PENCIL", true));
        assert!(delivery_direction("off her confused look"));
        assert!(dialogue_wording("Does this mean we can leave?"));
        assert!(transition_wording("TIME DISSOLVE TO:"));
        assert!(section_marker("FIRST COMMERCIAL BREAK"));
        assert!(!transition_wording("FIRST COMMERCIAL BREAK"));
    }

    #[test]
    fn expanded_observation_and_reaction_cues_are_recognized() {
        assert!(bare_scene_heading("ART GALLERY EXHIBITION ROOM - NIGHT"));
        assert!(role_cue("conference attendee"));
        assert!(narrative_action("She shakes her head and looks away."));
        assert!(delivery_direction("off his silent stare"));
        assert!(dialogue_wording("How did that make you feel?"));
        assert!(transition_wording("QUICK MATCH CUT TO:"));
        assert!(section_marker("END OF THE TEASER SEQUENCE"));
        assert!(!transition_wording("END OF THE TEASER SEQUENCE"));
    }

    #[test]
    fn expanded_conversation_and_reflection_cues_are_recognized() {
        assert!(bare_scene_heading("MANSION SIDE ROOM - NIGHT"));
        assert!(role_cue("news announcer"));
        assert!(role_cue("student in the hallway by the door"));
        assert!(narrative_action("She looks from one face to the next."));
        assert!(delivery_direction("off his sudden silence"));
        assert!(dialogue_wording("How do you remember it?"));
        assert!(short_dialogue_reply("You're okay?"));
        assert!(transition_wording("QUICK MATCH CUT TO:"));
        assert!(section_marker("END OF THE INTERCUT"));
        assert!(!transition_wording("END OF THE INTERCUT"));
    }

    #[test]
    fn expanded_observation_and_timing_cues_are_recognized() {
        assert!(bare_scene_heading("HOSPITAL CONSULTATION ROOM - DAY"));
        assert!(role_cue("recording technician"));
        assert!(narrative_action("She holds the page up to the light."));
        assert!(delivery_direction("off their shared look"));
        assert!(is_shot(
            "CAMERA RACKS FOCUS FROM THE GLASS TO THE ROOM",
            true
        ));
        assert!(dialogue_wording("Can we talk about it later?"));
        assert!(transition_wording("HARD CUT TO:"));
        assert!(section_marker("END OF THE OPENING MONTAGE"));
        assert!(!transition_wording("END OF THE OPENING MONTAGE"));
    }

    #[test]
    fn expanded_staging_and_clarification_cues_are_recognized() {
        assert!(bare_scene_heading("HOSPITAL PATIENT LOUNGE - DAY"));
        assert!(role_cue("hospital ward clerk"));
        assert!(narrative_action("She moves aside to clear the passage."));
        assert!(delivery_direction("off a look of recognition"));
        assert!(is_shot("CAMERA DRIFTS FROM THE PAGE TO THE WINDOW", true));
        assert!(dialogue_wording("What did you make of the question?"));
        assert!(transition_wording("CROSSFADE TO:"));
        assert!(section_marker("COMMERCIAL BREAK BEGINS"));
        assert!(!transition_wording("COMMERCIAL BREAK BEGINS"));
    }

    #[test]
    fn expanded_format_variants_are_recognized() {
        assert!(valid_cue_extensions("(CONT D) (O. S.)"));
        assert!(is_shot("ECU: The page turns.", true));
        assert!(is_shot("REVERSE: The room comes into view.", true));
        assert!(transition_wording("CROSS-FADE TO:"));
        assert!(section_marker("ACT III RESUMES"));
        assert!(!transition_wording("ACT III RESUMES"));
        assert!(bare_scene_heading("HOSPITAL STAFF LOUNGE - NIGHT"));
        assert!(delivery_direction("off a puzzled glance"));
        assert!(dialogue_wording("What did you hear?"));
    }

    #[test]
    fn expanded_location_and_conversation_variants_are_recognized() {
        assert!(bare_scene_heading("HOSPITAL/WAITING ROOM - DAY"));
        assert!(bare_scene_heading("HALLWAY - A BIT LATER"));
        assert!(role_cue("assistant principal"));
        assert!(delivery_direction("off a brief glance"));
        assert!(is_shot("EXTREME LONG SHOT", true));
        assert!(transition_wording("FADE BACK OUT TO:"));
        assert!(section_marker("ACT NO. 3"));
        assert!(!transition_wording("ACT NO. 3"));
        assert!(dialogue_wording("Would you mind saying that again?"));
        assert!(speech_evidence("The door is open."));
    }

    #[test]
    fn expanded_generic_cues_and_formats_are_recognized() {
        assert!(bare_scene_heading("AUDITORIUM STAGE - FLASHBACK"));
        assert!(role_cue("radio voice two"));
        assert!(narrative_action("She crosses to the front door."));
        assert!(delivery_direction("as it continues to ring"));
        assert!(dialogue_wording("Could we talk privately?"));
        assert!(short_dialogue_reply("It can wait."));
        assert!(is_shot("MEDIUM-LONG SHOT", true));
        assert!(transition_wording("CROSS-FADE FROM:"));
        assert!(section_marker("ACT #3 (CONTINUED)"));
        assert!(!transition_wording("ACT #3 (CONTINUED)"));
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

fn action_subject(text: &str) -> Option<(&str, &str)> {
    let mut end = 0;
    for word in text.split_whitespace().take(4) {
        if (end > 0 && action_verb(word))
            || !word.starts_with(char::is_uppercase)
            || !word
                .chars()
                .all(|c| c.is_alphabetic() || matches!(c, '-' | '’' | '\''))
        {
            break;
        }
        end += text[end..].len() - text[end..].trim_start().len() + word.len();
        if text[..end].eq_ignore_ascii_case("she") || text[..end].eq_ignore_ascii_case("he") {
            return None;
        }
    }
    (end > 0 && end < text.len()).then(|| (&text[..end], text[end..].trim_start()))
}

/// Match the unfinished sentence, keeping earlier text outside the replacement.
pub fn completion_fragment(kind: Element, text: &str) -> &str {
    match kind {
        Element::Action | Element::Dialogue => {
            let start = text
                .char_indices()
                .rev()
                .find_map(|(index, ch)| {
                    let end = index + ch.len_utf8();
                    (ch == '\n'
                        || (matches!(ch, '.' | '?' | '!' | '…' | '。' | '！' | '？')
                            && text[end..]
                                .trim_start_matches(['”', '"', '’', ')'])
                                .starts_with(char::is_whitespace)))
                    .then_some(end)
                })
                .unwrap_or(0);
            text[start..]
                .trim_start_matches(['”', '"', '’', ')'])
                .trim_start()
                .trim_start_matches(['“', '"'])
        }
        Element::Parenthetical => text
            .trim()
            .trim_start_matches('(')
            .trim_end_matches(')')
            .trim_start(),
        _ => text.trim_start(),
    }
}

/// Normalize only the lookup key. A trailing space starts a new word.
pub fn completion_key(text: &str) -> String {
    let mut key = wording::normalize(text);
    if !key.is_empty() && text.ends_with(char::is_whitespace) {
        key.push(' ');
    }
    key
}

fn completion_sections(kind: Element) -> &'static [&'static str] {
    match kind {
        Element::Action => &[
            "action_openings",
            "action_movement",
            "action_expression",
            "action_environment",
        ],
        Element::Dialogue => &[
            "dialogue_openings",
            "dialogue_questions",
            "dialogue_responses",
            "dialogue_requests",
            "dialogue_short_replies",
        ],
        Element::Character => &["character_roles"],
        Element::Parenthetical => &[
            "delivery_prefixes",
            "delivery_variants",
            "delivery_fragments",
            "reaction_prefixes",
        ],
        Element::Shot => &[
            "shot_prefixes",
            "shot_framing",
            "shot_movement",
            "shot_standalone",
            "shot_fragments",
        ],
        Element::Transition => &["transition_phrases", "transition_variants"],
        Element::Section => &["section_markers"],
        Element::SceneHeading => &["scene_prefixes", "standalone_scene_times"],
        _ => &[],
    }
}

/// Frequency of a word and of its preceding word pair in this element's patterns.
/// The maps borrow the already-loaded wording and are built once per element.
pub fn pattern_words(kind: Element, previous: &str, prefix: &str) -> Vec<String> {
    #[derive(Default)]
    struct Counts {
        total: usize,
        preceding: BTreeMap<&'static str, usize>,
    }
    type Frequencies = BTreeMap<&'static str, Counts>;
    static ACTION: OnceLock<Frequencies> = OnceLock::new();
    static DIALOGUE: OnceLock<Frequencies> = OnceLock::new();
    let index = match kind {
        Element::Action => &ACTION,
        Element::Dialogue => &DIALOGUE,
        _ => return Vec::new(),
    };
    let frequencies = index.get_or_init(|| {
        let mut frequencies = Frequencies::new();
        for section in completion_sections(kind) {
            for line in wording::entries(section) {
                let mut last = "";
                for token in line
                    .split(|c: char| !c.is_alphabetic())
                    .filter(|s| !s.is_empty())
                {
                    let counts = frequencies.entry(token).or_default();
                    counts.total += 1;
                    *counts.preceding.entry(last).or_default() += 1;
                    last = token;
                }
            }
        }
        frequencies
    });
    // Rank the entire matching range, including words beyond an alphabetical
    // dictionary page. The editor applies category filters and the final limit.
    let mut matches: Vec<_> = frequencies
        .range(prefix..)
        .take_while(|(word, _)| word.starts_with(prefix))
        .map(|(&word, counts)| {
            let pair = counts.preceding.get(previous).copied().unwrap_or(0);
            (
                std::cmp::Reverse((pair, counts.total)),
                word.chars().count(),
                word,
            )
        })
        .collect();
    matches.sort_unstable();
    matches
        .into_iter()
        .map(|(_, _, word)| word.to_owned())
        .collect()
}

pub fn contextual_completions(kind: Element, text: &str) -> Vec<String> {
    ranked_completions(kind, text, &|_| 0)
}

/// Score matches against the scene before limiting the results. The callback
/// sees the words being completed, including a partially typed first word.
pub fn ranked_completions(
    kind: Element,
    text: &str,
    relevance: &dyn Fn(&str) -> usize,
) -> Vec<String> {
    let prose = matches!(kind, Element::Action | Element::Dialogue);
    let sections = completion_sections(kind);
    if sections.is_empty() {
        return Vec::new();
    }

    // Scene headings have separate location and time fields.
    if kind == Element::SceneHeading {
        let upper = text.to_uppercase();
        let (head, prefix, field) = if let Some((head, prefix)) = upper.rsplit_once(" - ") {
            (format!("{head} - "), prefix, "scene_times")
        } else if let Some((head, prefix)) = upper.split_once(". ") {
            (format!("{head}. "), prefix, "scene_locations")
        } else {
            (String::new(), upper.as_str(), "")
        };
        if !field.is_empty() {
            if prefix.chars().filter(|c| c.is_alphabetic()).count() < 2 {
                return Vec::new();
            }
            let prefix = prefix.to_lowercase();
            if wording::exact(field, &prefix) {
                return Vec::new();
            }
            return wording::prefix_matches(field, &prefix)
                .map(|value| format!("{head}{}", value.to_uppercase()))
                .filter(|value| !value.eq_ignore_ascii_case(text))
                .take(12)
                .collect();
        }
    }

    let text = if kind == Element::Parenthetical {
        text.strip_suffix(')').unwrap_or(text)
    } else {
        text
    };
    let mut typed = completion_fragment(kind, text);
    let mut prefix = completion_key(typed);
    if prefix.chars().filter(|c| c.is_alphabetic()).take(3).count() < 3 {
        return Vec::new();
    }
    if kind == Element::Parenthetical
        && sections
            .iter()
            .any(|section| wording::exact(section, &prefix))
    {
        return Vec::new();
    }
    // Many importer patterns are sentence openings. Prefer self-contained
    // sentences over entries ending in a determiner or connective.
    let sentence_like = |value: &str| {
        let last = value.split_whitespace().next_back().unwrap_or("");
        value.split_whitespace().count() >= 3
            && !matches!(
                last,
                "a" | "an"
                    | "the"
                    | "to"
                    | "at"
                    | "of"
                    | "in"
                    | "on"
                    | "for"
                    | "with"
                    | "from"
                    | "into"
                    | "and"
                    | "or"
                    | "but"
                    | "that"
                    | "his"
                    | "her"
                    | "their"
                    | "my"
                    | "your"
                    | "i"
                    | "you"
                    | "he"
                    | "she"
                    | "we"
                    | "they"
                    | "can"
                    | "could"
                    | "would"
                    | "should"
                    | "did"
                    | "do"
                    | "does"
                    | "is"
                    | "are"
                    | "was"
                    | "were"
                    | "will"
                    | "have"
                    | "has"
            )
    };
    let matches = |prefix: &str| -> Vec<&'static str> {
        sections
            .iter()
            .flat_map(|section| wording::prefix_matches(section, prefix))
            .filter(|value| *value != prefix || prose && sentence_like(value))
            .collect()
    };
    let mut candidates = matches(&prefix);
    if prose
        && candidates.is_empty()
        && let Some((_, clause)) = typed.rsplit_once([',', ';', ':', '—', '–'])
        && clause
            .trim_start()
            .chars()
            .filter(|c| c.is_alphabetic())
            .take(3)
            .count()
            == 3
    {
        typed = clause.trim_start();
        prefix = completion_key(typed);
        candidates = matches(&prefix);
    }
    // After a lead-in, try the longest matching phrase at the caret.
    // Keep at least two full words to avoid unrelated one-word guesses.
    if prose && candidates.is_empty() {
        let starts: Vec<_> = prefix
            .rmatch_indices(' ')
            .skip(2)
            .take(6)
            .map(|(i, _)| i + 1)
            .collect();
        for start in starts.into_iter().rev() {
            let suffix = &prefix[start..];
            let continuations = matches(suffix);
            if !continuations.is_empty() {
                candidates = continuations;
                prefix = suffix.to_owned();
                break;
            }
        }
    }
    let start = text.len() - typed.len();
    // A named subject can use the same action wording as a generic pronoun.
    if kind == Element::Action
        && candidates.is_empty()
        && let Some((subject, predicate)) = action_subject(typed)
        && !matches!(
            subject.to_lowercase().as_str(),
            "the"
                | "a"
                | "an"
                | "he"
                | "she"
                | "they"
                | "we"
                | "you"
                | "it"
                | "his"
                | "her"
                | "this"
                | "that"
        )
        && predicate.chars().filter(|c| c.is_alphabetic()).count() >= 3
    {
        let mut results = Vec::new();
        for pronoun in ["She", "He"] {
            let query = format!("{pronoun} {predicate}");
            for suggestion in ranked_completions(kind, &query, relevance) {
                if let Some(suffix) = suggestion.strip_prefix(&query) {
                    let value = format!("{text}{suffix}");
                    if !results.contains(&value) {
                        results.push(value);
                    }
                }
            }
        }
        results.sort_by_cached_key(|value| std::cmp::Reverse(relevance(&value[text.len()..])));
        results.truncate(12);
        return results;
    }
    let word_start = prefix.rfind(' ').map_or(0, |i| i + 1);
    candidates.sort_by_cached_key(|value| {
        (
            prose && !sentence_like(value),
            std::cmp::Reverse(relevance(&value[word_start..])),
            value.chars().count(),
            *value,
        )
    });
    candidates.dedup();
    candidates
        .into_iter()
        .filter_map(|value| {
            let mut suffix = value[prefix.len()..].to_owned();
            if prose
                && typed
                    .chars()
                    .filter(|c| c.is_alphabetic())
                    .all(char::is_uppercase)
            {
                suffix = suffix.to_uppercase();
            }
            if suffix.is_empty() && !(prose && sentence_like(value)) {
                return None;
            }
            let mut result = format!("{text}{suffix}");
            if prose {
                // The wording index is case-folded. Restore the English pronoun
                // in generated text without changing what the writer typed.
                let typed_end = text.len();
                let mut restored = String::with_capacity(result.len());
                let mut chars = result.char_indices().peekable();
                let mut previous = None;
                while let Some((index, ch)) = chars.next() {
                    let next = chars.peek().map(|(_, ch)| *ch);
                    restored.push(
                        if index >= typed_end
                            && ch == 'i'
                            && !previous.is_some_and(char::is_alphabetic)
                            && !next.is_some_and(char::is_alphabetic)
                        {
                            'I'
                        } else {
                            ch
                        },
                    );
                    previous = Some(ch);
                }
                result = restored;
            }
            if matches!(
                kind,
                Element::Character
                    | Element::Transition
                    | Element::SceneHeading
                    | Element::Shot
                    | Element::Section
            ) {
                result = result.to_uppercase();
            } else if kind == Element::Parenthetical {
                if result.starts_with('(') && !result.ends_with(')') {
                    result.push(')');
                }
            } else if prose && start == 0 {
                // Capitalize a newly typed sentence while retaining the rest of the text.
                let mut chars = result.chars();
                if let Some(first) = chars.next() {
                    result = first.to_uppercase().chain(chars).collect();
                }
            }
            if prose && sentence_like(value) && !result.ends_with(['.', '?', '!']) {
                let question =
                    kind == Element::Dialogue && wording::exact("dialogue_questions", value);
                result.push(if question { '?' } else { '.' });
            }
            (!result.eq_ignore_ascii_case(text)).then_some(result)
        })
        .take(12)
        .collect()
}

#[cfg(test)]
mod contextual_completion_tests {
    use super::contextual_completions;
    use scrupulous_studio_doc::Element;

    #[test]
    fn prose_uses_the_current_sentence_and_its_element() {
        let action = contextual_completions(Element::Action, "She waits. She opens the do");
        assert!(action.contains(&"She waits. She opens the door.".to_owned()));
        let dialogue = contextual_completions(Element::Dialogue, "How can i he");
        assert!(dialogue.contains(&"How can i help?".to_owned()));
        assert!(contextual_completions(Element::Action, "How can i he").is_empty());
        assert!(
            contextual_completions(Element::Action, "A pause. Mira opens the do")
                .contains(&"A pause. Mira opens the door.".to_owned())
        );
        assert!(contextual_completions(Element::Dialogue, "Ho").is_empty());
        for input in [
            "Near the staircase she opens the do",
            "In the hall, Mira Chen opens the do",
            "Rain.  Ana-María opens the do",
            "Wait!\nShe  opens the do",
        ] {
            assert!(
                contextual_completions(Element::Action, input).contains(&format!("{input}or.")),
                "{input}"
            );
        }
        assert!(
            contextual_completions(Element::Parenthetical, "(quietl)")
                .contains(&"(quietly)".into())
        );
        assert!(contextual_completions(Element::Parenthetical, "(smiling)").is_empty());
        assert!(
            contextual_completions(Element::Action, "SHE OPENS THE DO")
                .contains(&"SHE OPENS THE DOOR.".to_owned())
        );
        assert!(
            contextual_completions(Element::Dialogue, "How can ")
                .iter()
                .any(|value| value == "How can I help?")
        );
    }

    #[test]
    fn structured_elements_use_their_own_patterns() {
        for (kind, input, expected) in [
            (Element::Character, "academic advis", "ACADEMIC ADVISER"),
            (Element::Parenthetical, "(quietl", "(quietly)"),
            (Element::Shot, "close o", "CLOSE ON"),
            (Element::Transition, "cut to bl", "CUT TO BLACK"),
            (Element::SceneHeading, "INT. KIT", "INT. KITCHEN"),
            (
                Element::SceneHeading,
                "INT. ROOM - NIG",
                "INT. ROOM - NIGHT",
            ),
            (Element::Section, "act 1 en", "ACT 1 END"),
        ] {
            assert!(
                contextual_completions(kind, input).contains(&expected.to_owned()),
                "{kind:?}: {input}"
            );
        }
        assert!(contextual_completions(Element::General, "She opens").is_empty());
    }
}
