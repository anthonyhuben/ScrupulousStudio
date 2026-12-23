//! Contextual recovery for screenplay drafts produced as plain text or Fountain.
//!
//! Recovery is deliberately limited to recognizable formatting evidence. Native
//! document formats retain their own explicit element types and text annotations.

use crate::text;
use crate::text::smart::context::{delivery_direction, short_dialogue_reply};
use regex::Regex;
use serde::Serialize;
use std::{borrow::Cow, collections::BTreeSet, sync::OnceLock};

#[path = "screenplay_assessment.rs"]
mod assessment;
pub use assessment::{ElementScore, LineAssessment, RecoveryPreview, preview_source};

#[derive(Clone, Debug, Serialize)]
pub struct RecoveryChange {
    /// One-based line number in the original input.
    pub line: usize,
    pub rule: &'static str,
    pub before: String,
    pub after: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Recovery {
    pub text: String,
    /// Bounded preview of changes. The total includes changes beyond the preview.
    pub changes: Vec<RecoveryChange>,
    pub total_changes: usize,
}

impl Recovery {
    fn record(&mut self, line: usize, rule: &'static str, before: &str, after: &str) {
        self.total_changes += 1;
        if self.changes.len() < 1000 {
            self.changes.push(RecoveryChange {
                line,
                rule,
                before: before.to_owned(),
                after: after.to_owned(),
            });
        }
    }
}

// These expressions are fixed or assembled exclusively from escaped constants.
#[allow(clippy::unwrap_used)]
fn scene_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(
        r"(?i)^(interior|exterior|int\.?\s*/\s*ext\.?|ext\.?\s*/\s*int\.?|int|ext|est)\s*(?:[.:–—-]\s*|\s+)(.+)$"
    ).unwrap())
}

#[allow(clippy::unwrap_used)]
fn numbered_scene_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"(?i)^scene\s+(\d+[a-z]?)\s*[:.\-–—]\s*(.+)$").unwrap())
}

#[allow(clippy::unwrap_used)]
fn time_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        let times = text::smart::context::scene_times()
            .map(regex::escape)
            .collect::<Vec<_>>()
            .join("|");
        Regex::new(&format!(r"(?i)\s[-–—]\s*(?:{times})(?:\s*\([^\n]*\))?\s*$")).unwrap()
    })
}

fn strip_decoration(line: &str) -> &str {
    let mut line = line.trim();
    // Markdown headings and list markers are removed only for structural
    // recognition. The caller keeps the original line unless it repairs it.
    let hashes = line.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
        line = line[hashes..].trim_start();
    } else if let Some(rest) = line
        .strip_prefix("- ")
        .or_else(|| line.strip_prefix("* "))
        .or_else(|| line.strip_prefix("+ "))
    {
        line = rest.trim_start();
    } else {
        let digits = line.bytes().take_while(u8::is_ascii_digit).count();
        if digits > 0 && (line[digits..].starts_with(". ") || line[digits..].starts_with(") ")) {
            line = line[digits + 2..].trim_start();
        }
    }
    // Strip a wrapper around a label or name, including **Character:**.
    for marker in ["**", "__", "\u{60}"] {
        if let Some(rest) = line.strip_prefix(marker)
            && let Some(end) = rest.find(marker)
        {
            let inside = &rest[..end];
            let tail = &rest[end + marker.len()..];
            if inside.ends_with(':') || tail.starts_with(':') || tail.is_empty() {
                // A separate allocation is needed to join a wrapped name and
                // its suffix. Those forms are handled by structural_text.
                break;
            }
        }
    }
    line
}

fn structural_text(line: &str) -> String {
    let line = strip_decoration(line);
    for marker in ["**", "__", "\u{60}"] {
        if let Some(rest) = line.strip_prefix(marker)
            && let Some(end) = rest.find(marker)
        {
            let inside = &rest[..end];
            let tail = &rest[end + marker.len()..];
            if inside.ends_with(':') || tail.starts_with(':') || tail.is_empty() {
                return format!("{inside}{tail}");
            }
        }
    }
    line.to_owned()
}

fn label_kind(label: &str) -> Option<&'static str> {
    match label.trim().to_ascii_lowercase().as_str() {
        "scene" | "scence" | "scene heading" | "slug" | "slugline" | "slug line"
        | "slugline heading" => Some("Scene"),
        "shot" | "shot cue" | "shot type" | "camera" | "camera shot" | "camera direction" => {
            Some("Shot")
        }
        "character" | "charater" | "charcter" | "character name" | "character cue" | "speaker"
        | "speaker name" => Some("Character"),
        "dialogue" | "dialog" | "dialouge" | "dialoge" | "spoken dialogue" | "speech" | "line" => {
            Some("Dialogue")
        }
        "parenthetical" | "parenthetical direction" | "delivery" | "delivery direction" => {
            Some("Parenthetical")
        }
        "action" | "action line" | "description" | "visual action" => Some("Action"),
        "transition" | "transistion" | "edit transition" => Some("Transition"),
        _ => None,
    }
}

fn label_parts(line: &str) -> Option<(&'static str, &str)> {
    if let Some((index, separator)) = [":", "：", " — ", " – ", " - ", " = "]
        .iter()
        .filter_map(|separator| line.find(separator).map(|index| (index, *separator)))
        .min_by_key(|(index, _)| *index)
    {
        return Some((
            label_kind(&line[..index])?,
            line[index + separator.len()..].trim(),
        ));
    }
    for suffix in [" —", " –", " -"] {
        if let Some(label) = line.strip_suffix(suffix) {
            return Some((label_kind(label)?, ""));
        }
    }
    None
}

fn canonical_label(kind: &str, value: &str) -> String {
    match kind {
        "Character" => character_cue(value),
        "Dialogue" if value.starts_with('(') && value.ends_with(')') => {
            format!("Parenthetical: {value}")
        }
        "Dialogue" => dialogue_lines(value),
        "Parenthetical" if !value.starts_with('(') => format!("Parenthetical: ({value})"),
        "Transition" if transition(value) => format!("Transition: {}", transition_heading(value)),
        "Scene" => format!(
            "Scene: {}",
            repaired_scene(value).unwrap_or_else(|| value.to_owned())
        ),
        _ => format!("{kind}: {value}"),
    }
}

fn speaker_name(name: &str) -> bool {
    let name = name.trim();
    if name.is_empty()
        || name.chars().count() > 42
        || name.contains([':', '：', '!', '?', ',', ';', '"', '“', '”'])
        || text::is_act_or_end_marker(name)
        || short_dialogue_reply(name)
    {
        return false;
    }
    let base = name.split(" (").next().unwrap_or(name);
    let words: Vec<_> = base.split_whitespace().collect();
    if !(1..=4).contains(&words.len()) {
        return false;
    }
    if matches!(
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
            | "note"
            | "notes"
            | "example"
            | "warning"
            | "warning:"
            | "time"
            | "location"
            | "title"
            | "author"
            | "written"
            | "fade"
            | "cut"
            | "close"
            | "wide"
            | "angle"
            | "int"
            | "ext"
            | "scene"
            | "silence"
            | "darkness"
            | "blackout"
            | "later"
            | "morning"
            | "night"
            | "day"
            | "meanwhile"
            | "yes"
            | "no"
            | "okay"
            | "hello"
            | "well"
            | "please"
            | "hey"
    ) {
        return false;
    }
    if name.contains('(') && !name.ends_with(')') {
        return false;
    }
    words.iter().all(|word| {
        matches!(*word, "Dr." | "Mr." | "Ms." | "Mrs." | "Prof." | "St.")
            || word.split(['-', '\'', '’']).all(|part| {
                let mut chars = part.chars();
                chars.next().is_some_and(char::is_uppercase)
                    && chars.all(|ch| ch.is_alphabetic() || ch.is_ascii_digit())
            })
    }) && name.chars().any(char::is_alphabetic)
}

fn inline_speaker(line: &str) -> Option<(&str, Option<&str>, &str)> {
    if text::is_act_or_end_marker(line) {
        return None;
    }
    let (index, separator) = [":", "：", " — ", " – ", " | "]
        .iter()
        .filter_map(|separator| line.find(separator).map(|index| (index, *separator)))
        .min_by_key(|(index, _)| *index)?;
    let name = &line[..index];
    let dialogue = &line[index + separator.len()..];
    let name = name.trim();
    let dialogue = dialogue.trim();
    if !speaker_name(name) || dialogue.is_empty() || dialogue.starts_with("//") {
        return None;
    }
    let (name, direction) = cue_direction(name);
    Some((name, direction, dialogue))
}

fn cue_direction(name: &str) -> (&str, Option<&str>) {
    if let Some((base, suffix)) = name.split_once(" (")
        && let Some(direction) = suffix.strip_suffix(')')
    {
        let lower = direction.to_ascii_lowercase();
        if [
            "whisper",
            "shout",
            "yell",
            "soft",
            "quiet",
            "angry",
            "laugh",
            "sigh",
            "hesitan",
            "to ",
            "into ",
            "under ",
            "beat",
            "sarcastic",
            "murmur",
            "cry",
        ]
        .iter()
        .any(|prefix| lower.starts_with(prefix))
        {
            return (base, Some(direction));
        }
    }
    (name, None)
}

fn character_cue(name: &str) -> String {
    let (name, direction) = cue_direction(name);
    let mut result = format!("Character: {name}");
    if let Some(direction) = direction {
        result.push_str(&format!("\nParenthetical: ({direction})"));
    }
    result
}

fn split_delivery(text: &str) -> Option<(&str, &str)> {
    let text = text.trim();
    if !text.starts_with('(') {
        return None;
    }
    let mut depth = 0usize;
    for (index, ch) in text.char_indices() {
        if index > 100 {
            return None;
        }
        match ch {
            '(' => depth += 1,
            ')' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    let rest = text[index + 1..].trim();
                    return (!rest.is_empty()).then_some((&text[..=index], rest));
                }
            }
            _ => {}
        }
    }
    None
}

fn unquote_dialogue(text: &str) -> &str {
    let text = text.trim();
    for (open, close) in [('"', '"'), ('“', '”')] {
        if let Some(inner) = text.strip_prefix(open).and_then(|s| s.strip_suffix(close))
            && !inner.is_empty()
            && !inner.starts_with(['"', '“'])
            && !inner.ends_with(['"', '”'])
        {
            return inner;
        }
    }
    text
}

fn dialogue_lines(dialogue: &str) -> String {
    if let Some((direction, rest)) = split_delivery(dialogue) {
        format!(
            "Parenthetical: {direction}\nDialogue: {}",
            unquote_dialogue(rest)
        )
    } else {
        format!("Dialogue: {}", unquote_dialogue(dialogue))
    }
}

fn attributed_label(line: &str) -> Option<(&str, &str)> {
    let (label, value) = line.split_once([':', '：'])?;
    let (kind, name) = label.trim().split_once(" (")?;
    let name = name.strip_suffix(')')?.trim();
    (label_kind(kind) == Some("Dialogue") && speaker_name(name) && !value.trim().is_empty())
        .then_some((name, value.trim()))
}

fn cue_followed_by_speech(lines: &[String], index: usize) -> bool {
    let mut following = lines[index + 1..]
        .iter()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty());
    let mut next = following.next();
    for _ in 0..2 {
        if !next.is_some_and(delivery_direction) {
            break;
        }
        next = following.next();
    }
    next.is_some_and(|s| {
        label_parts(s).is_some_and(|(kind, value)| kind == "Dialogue" && !value.is_empty())
            || (!strong_scene(s)
                && !camera_direction(s)
                && !transition(s)
                && !text::is_act_or_end_marker(s)
                && label_parts(s).is_none()
                && inline_speaker(s).is_none()
                && (text::is_plausible_dialogue(s)
                    || short_dialogue_reply(s)
                    || (s.chars().count() <= 500 && s.ends_with(['.', '!', '?', '”', '"']))))
    })
}

fn speaker_turn(name: &str, direction: Option<&str>, dialogue: &str) -> String {
    let mut value = format!("Character: {name}");
    if let Some(direction) = direction {
        value.push_str(&format!("\nParenthetical: ({direction})"));
    }
    value.push('\n');
    value.push_str(&dialogue_lines(dialogue));
    value
}

fn repaired_scene(line: &str) -> Option<String> {
    let (number, line) = if let Some(captures) = numbered_scene_pattern().captures(line) {
        (Some(captures.get(1)?.as_str()), captures.get(2)?.as_str())
    } else {
        (None, line)
    };
    let upper = line.to_ascii_uppercase();
    if number.is_none()
        && [
            "INT. ",
            "EXT. ",
            "EST. ",
            "INT./EXT. ",
            "EXT./INT. ",
            "INT/EXT. ",
            "EXT/INT. ",
        ]
        .iter()
        .any(|prefix| upper.starts_with(prefix))
    {
        return None;
    }
    let captures = scene_pattern().captures(line)?;
    let prefix = captures.get(1)?.as_str();
    let location = captures.get(2)?.as_str().trim();
    if !time_pattern().is_match(location) {
        return None;
    }
    let canonical = match prefix.to_ascii_lowercase().replace(['.', ' '], "").as_str() {
        "interior" | "int" => "INT.",
        "exterior" | "ext" => "EXT.",
        "est" => "EST.",
        "int/ext" => "INT./EXT.",
        "ext/int" => "EXT./INT.",
        _ => return None,
    };
    let heading = format!("{canonical} {}", location.to_uppercase());
    Some(if let Some(number) = number {
        format!("{number} {heading}")
    } else {
        heading
    })
}

fn strong_scene(line: &str) -> bool {
    text::is_screenplay_scene_heading(line) || repaired_scene(line).is_some()
}

fn camera_direction(line: &str) -> bool {
    text::smart::context::is_shot(line, true)
}

fn transition(line: &str) -> bool {
    text::smart::context::transition_wording(line)
}

fn transition_heading(line: &str) -> String {
    let base = line
        .trim()
        .trim_end_matches([':', '.'])
        .to_ascii_uppercase();
    let punctuation = if base.ends_with(" TO") || base == "FADE IN" {
        ':'
    } else {
        '.'
    };
    format!("{base}{punctuation}")
}

fn fenced_body(lines: &[&str]) -> Option<(usize, usize)> {
    let first = lines.iter().position(|line| !line.trim().is_empty())?;
    let last = lines.iter().rposition(|line| !line.trim().is_empty())?;
    if first >= last {
        return None;
    }
    let opening = lines[first].trim();
    let marker = if opening.starts_with("\u{60}\u{60}\u{60}") {
        "\u{60}\u{60}\u{60}"
    } else if opening.starts_with("~~~") {
        "~~~"
    } else {
        return None;
    };
    let language = opening[marker.len()..].trim().to_ascii_lowercase();
    if !matches!(
        language.as_str(),
        "" | "fountain" | "screenplay" | "text" | "txt" | "markdown" | "md"
    ) || lines[last].trim() != marker
    {
        return None;
    }
    Some((first, last))
}

fn protected_lines(lines: &[&str]) -> Vec<bool> {
    let mut protected = vec![false; lines.len()];
    let first = lines.iter().position(|line| !line.trim().is_empty());
    let title_page = first.is_some_and(|index| {
        lines[index].trim().split_once(':').is_some_and(|(key, _)| {
            matches!(
                key.trim().to_ascii_lowercase().as_str(),
                "title"
                    | "author"
                    | "authors"
                    | "credit"
                    | "source"
                    | "draft date"
                    | "date"
                    | "contact"
                    | "info"
            )
        })
    });
    if let Some(first) = first
        && title_page
    {
        for index in first..lines.len() {
            if lines[index].trim().is_empty() {
                break;
            }
            protected[index] = true;
        }
    }
    let mut closing: Option<&str> = None;
    for (index, line) in lines.iter().enumerate() {
        if protected[index] {
            continue;
        }
        let mut rest = *line;
        loop {
            if let Some(end) = closing {
                protected[index] = true;
                if let Some(position) = rest.find(end) {
                    rest = &rest[position + end.len()..];
                    closing = None;
                } else {
                    break;
                }
            } else {
                let marker = [("/*", "*/"), ("[[", "]]")]
                    .iter()
                    .filter_map(|(open, close)| {
                        rest.find(open).map(|position| (position, *open, *close))
                    })
                    .min_by_key(|(position, _, _)| *position);
                let Some((position, open, close)) = marker else {
                    break;
                };
                protected[index] = true;
                rest = &rest[position + open.len()..];
                closing = Some(close);
            }
        }
    }
    protected
}

/// Recover common AI formatting mistakes in an unstructured draft.
///
/// The original text is returned unchanged when evidence is insufficient.
/// Changes are line-addressed and can be previewed before importing.
pub fn recover_source(source: &str) -> Recovery {
    let mut report = Recovery {
        text: source.to_owned(),
        changes: Vec::new(),
        total_changes: 0,
    };
    if source.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return report;
    }
    if source.lines().take(100_001).count() > 100_000 {
        return report;
    }
    let lines: Vec<_> = source.lines().collect();
    if lines.is_empty() || lines.len() > 100_000 {
        return report;
    }
    let fence = fenced_body(&lines);
    let (start, end) = fence.map_or((0, lines.len()), |(first, last)| (first + 1, last));
    let protected = protected_lines(&lines[start..end]);
    let cleaned: Vec<_> = lines[start..end]
        .iter()
        .enumerate()
        .map(|(index, line)| {
            if protected[index] {
                String::new()
            } else {
                structural_text(line)
            }
        })
        .collect();
    let mut labels = BTreeSet::new();
    let mut speakers = BTreeSet::new();
    let mut scenes = 0;
    let mut directions = 0;
    for line in &cleaned {
        let line = line.trim();
        if let Some((name, _)) = attributed_label(line) {
            speakers.insert(name.to_uppercase());
        } else if let Some((kind, value)) = label_parts(line) {
            labels.insert(kind);
            scenes += usize::from(strong_scene(value));
            directions += usize::from(camera_direction(value) || transition(value));
            if let Some((name, _, _)) = inline_speaker(value) {
                speakers.insert(name.to_uppercase());
            }
        } else if let Some((name, _, _)) = inline_speaker(line) {
            speakers.insert(name.to_uppercase());
        }
        scenes += usize::from(strong_scene(line));
        directions += usize::from(camera_direction(line) || transition(line));
    }
    let labeled_script = (labels.contains("Character") && labels.contains("Dialogue"))
        || ((labels.contains("Scene") || scenes > 0) && labels.len() >= 2)
        || labels.len() >= 3;
    let inline_script = speakers.len() >= 2 || (scenes > 0 && !speakers.is_empty());
    let cue_lines: BTreeSet<_> = if scenes > 0 || labeled_script || inline_script {
        cleaned
            .iter()
            .enumerate()
            .filter_map(|(i, line)| {
                (speaker_name(line)
                    && label_parts(line).is_none()
                    && !strong_scene(line)
                    && !camera_direction(line)
                    && !transition(line)
                    && cue_followed_by_speech(&cleaned, i))
                .then_some(i)
            })
            .collect()
    } else {
        BTreeSet::new()
    };
    let screenplay = labeled_script
        || inline_script
        || (scenes > 0 && directions > 0)
        || (scenes >= 2)
        || (scenes > 0 && !cue_lines.is_empty());
    if !screenplay {
        return report;
    }

    let mut output = Vec::with_capacity(lines.len());
    if let Some((first, last)) = fence {
        report.record(first + 1, "screenplay_fence", lines[first], "");
        report.record(last + 1, "screenplay_fence", lines[last], "");
    }
    let mut skip_until = 0;
    let mut pending_speech = false;
    for (offset, cleaned_line) in cleaned.iter().enumerate() {
        if offset < skip_until {
            continue;
        }
        let index = start + offset;
        let raw = lines[index];
        if protected[offset] {
            output.push(raw.to_owned());
            continue;
        }
        let line = cleaned_line.trim();
        if pending_speech
            && (strong_scene(line)
                || camera_direction(line)
                || transition(line)
                || text::is_act_or_end_marker(line))
        {
            pending_speech = false;
        }
        if let Some((kind, "")) = label_parts(line) {
            if let Some((next, value)) = cleaned
                .iter()
                .enumerate()
                .skip(offset + 1)
                .take(3)
                .map(|(i, s)| (i, s.trim()))
                .find(|(_, s)| !s.is_empty())
                && label_parts(value).is_none()
                && !protected[offset..=next].iter().any(|value| *value)
                && inline_speaker(value).is_none()
                && (!strong_scene(value) || kind == "Scene")
                && (!camera_direction(value) || kind == "Shot")
                && (!transition(value) || kind == "Transition")
            {
                let replacement = canonical_label(kind, value);
                report.record(
                    index + 1,
                    "standalone_label",
                    &lines[index..=start + next].join("\n"),
                    &replacement,
                );
                pending_speech = kind == "Character" || replacement.starts_with("Parenthetical:");
                output.push(replacement);
                skip_until = next + 1;
                continue;
            }
        }
        let mut replacement: Option<(&'static str, String)> = None;
        if let Some((name, dialogue)) = attributed_label(line) {
            replacement = Some(("attributed_dialogue", speaker_turn(name, None, dialogue)));
            pending_speech = false;
        } else if let Some((kind, value)) = label_parts(line) {
            pending_speech = kind == "Character" && !value.is_empty();
            if value.is_empty() {
                // An unresolved label is retained verbatim.
            } else if kind == "Dialogue"
                && (split_delivery(value).is_some() || unquote_dialogue(value) != value)
            {
                replacement = Some(("dialogue_delivery", dialogue_lines(value)));
            } else if kind == "Character" && cue_direction(value).1.is_some() {
                replacement = Some(("cue_parenthetical", character_cue(value)));
            } else if let Some((name, direction, dialogue)) = inline_speaker(value)
                && matches!(kind, "Character" | "Dialogue" | "Action")
                && inline_script
            {
                replacement = Some(("inline_speaker", speaker_turn(name, direction, dialogue)));
                pending_speech = false;
            } else if matches!(kind, "Action" | "Dialogue")
                && speaker_name(value)
                && scenes > 0
                && cue_followed_by_speech(&cleaned, offset)
            {
                replacement = Some(("misplaced_character", character_cue(value)));
                pending_speech = true;
            } else {
                let corrected = if strong_scene(value) && kind != "Scene" {
                    Some("Scene")
                } else if camera_direction(value) && kind != "Shot" {
                    Some("Shot")
                } else if transition(value) && kind != "Transition" {
                    Some("Transition")
                } else if value.starts_with('(') && value.ends_with(')') && kind == "Dialogue" {
                    Some("Parenthetical")
                } else {
                    None
                };
                if let Some(corrected) = corrected {
                    let value = repaired_scene(value).unwrap_or_else(|| value.to_owned());
                    replacement = Some((
                        "misplaced_element_label",
                        canonical_label(corrected, &value),
                    ));
                    if corrected == "Parenthetical" {
                        pending_speech = true;
                    }
                } else if let Some(scene) = repaired_scene(value).filter(|_| kind == "Scene") {
                    replacement = Some(("scene_heading", format!("Scene: {scene}")));
                } else {
                    let canonical = canonical_label(kind, value);
                    if canonical != raw.trim() {
                        replacement = Some(("element_label", canonical));
                    }
                }
            }
        } else if inline_script && let Some((name, direction, dialogue)) = inline_speaker(line) {
            replacement = Some(("inline_speaker", speaker_turn(name, direction, dialogue)));
            pending_speech = false;
        } else if cue_lines.contains(&offset)
            && scenes > 0
            && (line != raw.trim()
                || line.chars().any(char::is_lowercase)
                || !cleaned[offset + 1..]
                    .iter()
                    .find(|s| !s.trim().is_empty())
                    .is_some_and(|s| text::is_plausible_dialogue(s)))
        {
            replacement = Some(("contextual_character", character_cue(line)));
            pending_speech = true;
        } else if pending_speech && !line.is_empty() && line.starts_with('(') && line.ends_with(')')
        {
            replacement = Some(("contextual_parenthetical", format!("Parenthetical: {line}")));
        } else if pending_speech
            && delivery_direction(line)
            && cue_followed_by_speech(&cleaned, offset)
        {
            replacement = Some((
                "contextual_parenthetical",
                format!("Parenthetical: ({line})"),
            ));
        } else if pending_speech
            && !line.is_empty()
            && !strong_scene(line)
            && !camera_direction(line)
            && !transition(line)
        {
            // Remove Markdown list and heading markers while preserving
            // emphasis in the spoken text.
            replacement = Some(("contextual_dialogue", dialogue_lines(strip_decoration(raw))));
            pending_speech = false;
        } else if let Some(scene) = repaired_scene(line) {
            pending_speech = false;
            replacement = Some(("scene_heading", format!("Scene: {scene}")));
        } else if camera_direction(line) && (line != raw.trim() || !text::is_screenplay_shot(line))
        {
            replacement = Some(("camera_direction", format!("Shot: {line}")));
        } else if transition(line) && (line != raw.trim() || line != transition_heading(line)) {
            replacement = Some((
                "transition",
                format!("Transition: {}", transition_heading(line)),
            ));
        } else if line != raw.trim() && strong_scene(line) {
            replacement = Some(("markdown_structure", format!("Scene: {line}")));
        }
        if let Some((rule, value)) = replacement {
            if value != raw {
                report.record(index + 1, rule, raw, &value);
                output.push(value);
            } else {
                output.push(raw.to_owned());
            }
        } else {
            output.push(raw.to_owned());
        }
    }
    if report.total_changes == 0 {
        return report;
    }
    let mut result = output.join("\n");
    if source.ends_with('\n') {
        result.push('\n');
    }
    // Avoid expanding an otherwise valid input beyond the import limit.
    if result.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return Recovery {
            text: source.to_owned(),
            changes: Vec::new(),
            total_changes: 0,
        };
    }
    report.text = result;
    report
}

/// Internal convenience for readers that only need the recovered text.
pub(crate) fn recovered_text(source: &str) -> Cow<'_, str> {
    let recovery = recover_source(source);
    if recovery.total_changes == 0 {
        Cow::Borrowed(source)
    } else {
        Cow::Owned(recovery.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use scrupulous_studio_doc::{Document, Element};

    fn elements(doc: &Document) -> Vec<(Element, &str)> {
        doc.paragraphs
            .iter()
            .filter(|p| !p.text.is_empty())
            .map(|p| (p.kind, p.text.as_str()))
            .collect()
    }

    fn assert_idempotent(source: &str) -> Recovery {
        let first = recover_source(source);
        assert!(first.total_changes > 0, "{source}");
        let second = recover_source(&first.text);
        assert_eq!(second.total_changes, 0, "second pass: {}", second.text);
        assert_eq!(second.text, first.text);
        first
    }

    #[test]
    fn fenced_markdown_and_inline_turns_import_in_every_text_adapter() {
        let source = "\u{60}\u{60}\u{60}screenplay\n### Interior - Lab - Night\n- **Camera shot:** Close on the monitor\n**Alice (whispering):** I can see it.\nBob: Then keep watching.\nFade out\n\u{60}\u{60}\u{60}\n";
        let recovery = assert_idempotent(source);
        assert!(recovery.text.contains("Scene: INT. LAB - NIGHT"));
        assert!(recovery.text.contains("Shot: Close on the monitor"));
        assert!(
            recovery
                .text
                .contains("Character: Alice\nParenthetical: (whispering)\nDialogue: I can see it.")
        );
        assert!(recovery.text.contains("Transition: FADE OUT."));
        let expected = vec![
            (Element::SceneHeading, "INT. LAB - NIGHT"),
            (Element::Shot, "Close on the monitor"),
            (Element::Character, "Alice"),
            (Element::Parenthetical, "(whispering)"),
            (Element::Dialogue, "I can see it."),
            (Element::Character, "Bob"),
            (Element::Dialogue, "Then keep watching."),
            (Element::Transition, "FADE OUT."),
        ];
        for doc in [
            text::read_unformatted(source).unwrap(),
            text::read_formatted(source).unwrap(),
            crate::fountain::read(source).unwrap(),
            crate::markdown::read(source).unwrap(),
        ] {
            doc.validate().unwrap();
            assert_eq!(elements(&doc), expected);
        }
    }

    #[test]
    fn mislabeled_elements_follow_syntax_and_context() {
        let source = "Action: INT. LAB - NIGHT\nDialogue: ALICE\nDialogue: I can see it.\nDialogue: (quietly)\nDialogue: We should leave.\nAction: CUT TO:\nAction: CLOSE ON the door";
        let recovery = assert_idempotent(source);
        assert!(recovery.text.contains("Scene: INT. LAB - NIGHT"));
        assert!(recovery.text.contains("Character: ALICE"));
        assert!(recovery.text.contains("Parenthetical: (quietly)"));
        assert!(recovery.text.contains("Transition: CUT TO:"));
        assert!(recovery.text.contains("Shot: CLOSE ON the door"));
        let doc = crate::fountain::read(source).unwrap();
        assert_eq!(elements(&doc)[0].0, Element::SceneHeading);
        assert_eq!(elements(&doc)[1].0, Element::Character);
    }

    #[test]
    fn standalone_labels_and_delivery_are_recovered() {
        let source = "**Scene heading:**\nInterior - Kitchen - Morning\n\nCharacter:\nAlice (whispering)\nDialogue:\nThe door is open.\nTransition:\nCut to black";
        let recovery = assert_idempotent(source);
        assert!(recovery.text.contains("Scene: INT. KITCHEN - MORNING"));
        assert!(recovery.text.contains("Dialogue: The door is open."));
        assert!(
            recovery
                .changes
                .iter()
                .any(|c| c.rule == "standalone_label")
        );
        let doc = crate::fountain::read(source).unwrap();
        assert!(elements(&doc).contains(&(Element::Dialogue, "The door is open.")));
    }

    #[test]
    fn aliases_typos_and_alternate_label_separators_are_canonicalized() {
        let source = "Scence — INT. LAB - DAY\nCharater - Alice\nDelivery: quietly\nDialouge = \"Wait here.\"\nTransistion: fade out";
        let recovery = assert_idempotent(source);
        assert_eq!(
            recovery.text,
            "Scene: INT. LAB - DAY\nCharacter: Alice\nParenthetical: (quietly)\nDialogue: Wait here.\nTransition: FADE OUT."
        );
        let doc = crate::fountain::read(source).unwrap();
        assert!(elements(&doc).contains(&(Element::Parenthetical, "(quietly)")));
        assert!(elements(&doc).contains(&(Element::Dialogue, "Wait here.")));
    }

    #[test]
    fn decorated_cues_and_unusual_speech_openings_use_context() {
        let source = "INT. LAB - NIGHT\n\n**Alice**\n(quietly)\nThe door is open.\n\nBOB (V.O.)\nThe lights are out.";
        let recovery = assert_idempotent(source);
        assert!(recovery.text.contains("Character: Alice"));
        assert!(recovery.text.contains("Parenthetical: (quietly)"));
        assert!(recovery.text.contains("Character: BOB (V.O.)"));
        let doc = crate::fountain::read(source).unwrap();
        assert!(elements(&doc).contains(&(Element::Dialogue, "The lights are out.")));
    }

    #[test]
    fn attributed_and_nested_dialogue_are_split() {
        let source =
            "INT. LAB - DAY\nDialogue (Alice): Hello.\nDialogue: Bob (whispering): Be quiet.";
        let recovery = assert_idempotent(source);
        assert!(recovery.text.contains("Character: Alice\nDialogue: Hello."));
        assert!(
            recovery
                .text
                .contains("Character: Bob\nParenthetical: (whispering)\nDialogue: Be quiet.")
        );
    }

    #[test]
    fn inline_delivery_separators_and_quoted_dialogue_are_recovered() {
        let source = "INT. LAB - NIGHT\nAlice — (whispering) “Meet me at 8:00.”\nBob | \"I will.\"\nDialogue: (quietly) \"Stay here.\"";
        let recovery = assert_idempotent(source);
        assert!(
            recovery.text.contains(
                "Character: Alice\nParenthetical: (whispering)\nDialogue: Meet me at 8:00."
            )
        );
        assert!(recovery.text.contains("Character: Bob\nDialogue: I will."));
        assert!(
            recovery
                .text
                .contains("Parenthetical: (quietly)\nDialogue: Stay here.")
        );
        let doc = crate::fountain::read(source).unwrap();
        assert!(elements(&doc).contains(&(Element::Dialogue, "Meet me at 8:00.")));
        assert!(elements(&doc).contains(&(Element::Parenthetical, "(quietly)")));
    }

    #[test]
    fn numbered_and_nonstandard_slugs_keep_location_and_number() {
        let source = "Scene 12 - Exterior - Alley - Night\nAlice: Wait.\nBob: Run.";
        let recovery = assert_idempotent(source);
        assert!(recovery.text.contains("Scene: 12 EXT. ALLEY - NIGHT"));
        for (input, expected) in [
            ("INT HOUSE - DAY", "INT. HOUSE - DAY"),
            ("Exterior. Road – Dawn", "EXT. ROAD – DAWN"),
            ("INT/EXT - Car - Continuous", "INT./EXT. CAR - CONTINUOUS"),
        ] {
            assert_eq!(repaired_scene(input).as_deref(), Some(expected));
        }
    }

    #[test]
    fn normal_scripts_and_prose_are_left_unchanged() {
        for source in [
            "INT. LAB - DAY\n\nALICE\nI can see it.\n\nBOB\nWe should go.",
            "A note: The door is open.\n\nThe room was quiet.",
            "Character: The protagonist\nAction: Opens the door.",
            "Interior design is important.\nExterior paint is expensive.",
            "\u{60}\u{60}\u{60}rust\nlet x = 1;\n\u{60}\u{60}\u{60}",
            "A normal paragraph.\n\n**A heading**\nSome more prose.",
        ] {
            let recovery = recover_source(source);
            assert_eq!(recovery.total_changes, 0, "{source}");
            assert_eq!(recovery.text, source);
        }
    }

    #[test]
    fn title_pages_notes_and_boneyards_are_preserved_during_repair() {
        let source = "Title: After Hours\nProduction Code: EG:14\nAuthor: Nia\n\n/*\nAlice: Hidden line.\nInterior - Secret - Night\n*/\nINT. LAB - DAY\n[[Bob: A note.]]\nAlice: Hello.\nBob: Goodbye.";
        let recovery = assert_idempotent(source);
        assert!(
            recovery
                .text
                .contains("Title: After Hours\nProduction Code: EG:14\nAuthor: Nia")
        );
        assert!(
            recovery
                .text
                .contains("/*\nAlice: Hidden line.\nInterior - Secret - Night\n*/")
        );
        assert!(recovery.text.contains("[[Bob: A note.]]"));
        assert!(recovery.text.contains("Character: Alice\nDialogue: Hello."));
    }

    #[test]
    fn file_dispatch_imports_recovered_text_and_markdown() {
        let source = "### Interior - Lab - Night\n**Alice:** Hello.\nBob: Wait here.";
        for path in ["draft.txt", "draft.fountain", "draft.md"] {
            let doc = crate::decode(std::path::Path::new(path), source.as_bytes()).unwrap();
            doc.validate().unwrap();
            let elements = elements(&doc);
            assert!(
                elements.contains(&(Element::SceneHeading, "INT. LAB - NIGHT")),
                "{path}: {elements:?}"
            );
            assert!(
                elements.contains(&(Element::Character, "Alice")),
                "{path}: {elements:?}"
            );
            assert!(
                elements.contains(&(Element::Dialogue, "Hello.")),
                "{path}: {elements:?}"
            );
        }
    }

    #[test]
    fn preview_uses_original_line_numbers_and_bounds_details() {
        let source = "~~~fountain\nINT. LAB - DAY\nAlice: Hello.\nBob: Goodbye.\n~~~\n";
        let recovery = assert_idempotent(source);
        assert!(
            recovery
                .changes
                .iter()
                .any(|c| c.line == 3 && c.rule == "inline_speaker")
        );
        assert!(
            recovery
                .changes
                .iter()
                .any(|c| c.line == 5 && c.rule == "screenplay_fence")
        );
        let many = format!(
            "INT. LAB - DAY\n{}",
            "Alice: Hello.\nBob: Goodbye.\n".repeat(600)
        );
        let report = recover_source(&many);
        assert_eq!(report.changes.len(), 1000);
        assert!(report.total_changes > 1000);
    }

    #[test]
    fn highland_source_offsets_are_not_rewritten() {
        let source = "INT. LAB - DAY\n\nAlice: Hello.\nBob: Goodbye.";
        let (doc, _) = crate::fountain::read_highland_located(source).unwrap();
        assert!(
            doc.paragraphs
                .iter()
                .any(|p| p.text.contains("Alice: Hello."))
        );
    }
}
