//! Apply reviewed Fountain or Scruple drafts at screenplay boundaries.
use crate::{Error, Result, inserted_number, production_edit};
use scrupulous_studio_doc::{Document, Element, Id, Paragraph};
use scrupulous_studio_layout::{paragraph_line_ends, sentence_cut_positions};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    hash::{Hash, Hasher},
    ops::Range,
};

pub const MAX_ACTION_LINES: usize = 4;
pub const MAX_PARENTHETICAL_LINES: usize = 2;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum SceneDraftEdit {
    InsertAfter(Option<Id>),
    AppendTo(Id),
    ReplaceBody(Id),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SceneDraftFormat {
    #[default]
    Fountain,
    Scruple,
}

/// A scene ends at the next heading or outline section, including unfinished headings.
pub fn scene_range(document: &Document, id: Id) -> Option<Range<usize>> {
    let start = document.index(id)?;
    if document.paragraphs[start].kind != Element::SceneHeading {
        return None;
    }
    let body = start + 1;
    let end = document.paragraphs[body..]
        .iter()
        .position(|p| matches!(p.kind, Element::SceneHeading | Element::Section))
        .map_or(document.paragraphs.len(), |offset| body + offset);
    Some(start..end)
}

fn detect_format(source: &str) -> SceneDraftFormat {
    if scrupulous_switcher::scruple::looks_like(source) {
        SceneDraftFormat::Scruple
    } else {
        SceneDraftFormat::Fountain
    }
}

fn parse_as(
    source: &str,
    complete_scene: bool,
    format: SceneDraftFormat,
) -> Result<Vec<Paragraph>> {
    let paragraphs = read_draft(source, format)?;
    check_scene_shape(&paragraphs, complete_scene)?;
    Ok(paragraphs)
}

fn read_draft(source: &str, format: SceneDraftFormat) -> Result<Vec<Paragraph>> {
    let fragment = match format {
        SceneDraftFormat::Fountain => scrupulous_switcher::fountain::read(source.trim())?,
        SceneDraftFormat::Scruple => scrupulous_switcher::scruple::read(source)?,
    };
    let mut paragraphs = fragment.paragraphs;
    paragraphs.retain(|p| !p.text.trim().is_empty() || !p.kind.is_printed());
    if fragment.include_title_page
        || !fragment.notes.is_empty()
        || paragraphs.iter().any(|p| !p.kind.is_printed() || p.omitted)
    {
        return Err(Error::Invalid(
            "Keep only screenplay text in the draft. Remove title fields, notes, sections, and page breaks."
                .into(),
        ));
    }
    Ok(paragraphs)
}

fn check_scene_shape(paragraphs: &[Paragraph], complete_scene: bool) -> Result<()> {
    let headings = paragraphs
        .iter()
        .filter(|p| p.kind == Element::SceneHeading)
        .count();
    if complete_scene {
        if headings != 1
            || paragraphs
                .first()
                .is_none_or(|p| p.kind != Element::SceneHeading)
            || paragraphs.len() < 2
        {
            return Err(Error::Invalid(
                "The draft must begin with one scene heading and include screenplay text beneath it.".into(),
            ));
        }
    } else if headings != 0 || paragraphs.is_empty() {
        return Err(Error::Invalid(
            "Use scene body text here. Remove any scene headings.".into(),
        ));
    }
    Ok(())
}

/// Validate a Fountain or Scruple draft before applying it to the document.
/// A complete scene starts with its heading. A scene body has no headings.
pub fn validate(source: &str, complete_scene: bool) -> Result<()> {
    validate_as(source, complete_scene, detect_format(source))
}

/// Validate a draft against the selected interchange syntax.
pub fn validate_as(source: &str, complete_scene: bool, format: SceneDraftFormat) -> Result<()> {
    parse_as(source, complete_scene, format).map(|_| ())
}

/// Recover redundant scene headings and apply paragraph conventions to a generated draft.
/// Returns replacement source only when the result fits the requested scene shape.
pub fn format_generated_scene(
    document: &Document,
    source: &str,
    complete_scene: bool,
    format: Option<SceneDraftFormat>,
) -> Option<String> {
    let format_was_selected = format.is_some();
    let format = format.unwrap_or_else(|| detect_format(source));
    let mut normalized_source = source.to_owned();
    let title_page_removed =
        format == SceneDraftFormat::Scruple && strip_generated_title_page(&mut normalized_source);
    let missing_scruple_header = format_was_selected
        && format == SceneDraftFormat::Scruple
        && !looks_like_scruple_header(&normalized_source);
    if missing_scruple_header {
        normalized_source = format!(
            "{}\n{normalized_source}",
            scrupulous_switcher::scruple::HEADER
        );
    }
    let mut repaired_jsonl = false;
    let paragraphs = match read_draft(&normalized_source, format) {
        Ok(paragraphs) => paragraphs,
        Err(_) if format == SceneDraftFormat::Scruple => {
            normalized_source = repair_generated_scruple(&normalized_source)?;
            repaired_jsonl = true;
            read_draft(&normalized_source, format).ok()?
        }
        Err(_) => return None,
    };
    let (paragraphs, placeholders_removed) = remove_generated_placeholders(paragraphs);
    let mut paragraphs = paragraphs;
    let duplicate_block_removed = remove_repeated_blocks(&mut paragraphs);
    let recovered = complete_scene && remove_repeated_headings(&mut paragraphs);
    check_scene_shape(&paragraphs, complete_scene).ok()?;
    let (paragraphs, dialogue_changed) = split_embedded_dialogue_cues(paragraphs);
    let (paragraphs, cues_changed) = format_cues(document, paragraphs);
    let mut changed = title_page_removed
        || missing_scruple_header
        || repaired_jsonl
        || placeholders_removed
        || duplicate_block_removed
        || recovered
        || dialogue_changed
        || cues_changed;
    let mut formatted = Vec::new();
    'paragraphs: for mut paragraph in paragraphs {
        if paragraph.kind == Element::Action && paragraph.text.contains('—') {
            replace_action_dashes(&mut paragraph);
            changed = true;
        }
        while paragraph.kind == Element::Action {
            let ends = paragraph_line_ends(document, &paragraph);
            if ends.len() <= MAX_ACTION_LINES {
                break;
            }
            let limit = ends[MAX_ACTION_LINES - 1];
            let cut = sentence_cut_positions(&paragraph.text)
                .into_iter()
                .take_while(|&end| end <= limit)
                .last()
                .unwrap_or(limit);
            let count = paragraph.text.chars().count();
            if cut == 0 || cut >= count {
                break;
            }
            if let Some(block) = paragraph_slice(&paragraph, 0..cut) {
                formatted.push(block);
            }
            changed = true;
            let Some(tail) = paragraph_slice(&paragraph, cut..count) else {
                continue 'paragraphs;
            };
            paragraph = tail;
        }
        if !paragraph.text.trim().is_empty() {
            formatted.push(paragraph);
        }
    }
    if !changed {
        return None;
    }
    let fragment = Document {
        paragraphs: formatted,
        include_title_page: false,
        ..Document::default()
    };
    match format {
        SceneDraftFormat::Fountain => {
            Some(scrupulous_switcher::fountain::write_fragment(&fragment))
        }
        SceneDraftFormat::Scruple => scrupulous_switcher::scruple::write(&fragment).ok(),
    }
}

fn repair_generated_scruple(source: &str) -> Option<String> {
    let mut lines: Vec<String> = source.lines().map(str::to_owned).collect();
    let first = lines.iter().position(|line| !line.trim().is_empty())?;
    if lines[first].trim_start().starts_with("```") {
        lines.remove(first);
        if lines.last().is_some_and(|line| line.trim() == "```") {
            lines.pop();
        }
    }
    let header_index = lines.iter().position(|line| !line.trim().is_empty())?;
    let repaired_header = repair_json_object(&lines[header_index])?;
    let mut header: serde_json::Value = serde_json::from_str(&repaired_header).ok()?;
    if header.get("format").and_then(serde_json::Value::as_str) != Some("Scruple")
        || scruple_version(header.get("version")?) != Some(1)
    {
        return None;
    }

    let mut changed = repaired_header != lines[header_index];
    let first_record = take_combined_header_record(&mut header);
    lines[header_index] = r#"{"format":"Scruple","version":1}"#.to_owned();
    if let Some(record) = first_record {
        lines.insert(header_index + 1, serde_json::to_string(&record).ok()?);
        changed = true;
    }
    for line in &mut lines[header_index + 1..] {
        if line.trim().is_empty() {
            continue;
        }
        if let Some(normalized) = normalize_scruple_record(line) {
            if normalized != *line {
                *line = normalized;
                changed = true;
            }
            continue;
        }
        *line = repair_scruple_record(line)?;
        changed = true;
    }
    changed.then(|| lines.join("\n"))
}

fn looks_like_scruple_header(source: &str) -> bool {
    if scrupulous_switcher::scruple::looks_like(source) {
        return true;
    }
    let first = source
        .lines()
        .find(|line| !line.trim().is_empty() && !line.trim_start().starts_with("```"))
        .unwrap_or("");
    first.contains("\"format\"") && first.contains("Scruple") && first.contains("\"version\"")
}

fn scruple_version(value: &serde_json::Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str()?.parse::<u64>().ok())
}

fn take_combined_header_record(
    header: &mut serde_json::Value,
) -> Option<serde_json::Map<String, serde_json::Value>> {
    let fields = header.as_object_mut()?;
    let has_record = fields
        .get("kind")
        .and_then(serde_json::Value::as_str)
        .is_some()
        && fields
            .get("text")
            .and_then(serde_json::Value::as_str)
            .is_some();
    let record = if has_record {
        let mut record = serde_json::Map::new();
        for key in [
            "kind",
            "text",
            "scene_number",
            "synopsis",
            "omitted",
            "dual",
            "style",
        ] {
            if let Some(value) = fields.remove(key) {
                record.insert(key.to_owned(), value);
            }
        }
        normalize_scene_number(&mut record);
        Some(record)
    } else {
        None
    };
    fields.retain(|key, _| matches!(key.as_str(), "format" | "version"));
    record
}

fn normalize_scene_number(fields: &mut serde_json::Map<String, serde_json::Value>) {
    let Some(number) = fields.get_mut("scene_number") else {
        return;
    };
    if let Some(value) = number.as_u64() {
        *number = serde_json::Value::String(value.to_string());
    } else if let Some(value) = number.as_i64() {
        *number = serde_json::Value::String(value.to_string());
    } else if !number.is_string() {
        fields.remove("scene_number");
    }
}

fn repair_scruple_record(line: &str) -> Option<String> {
    normalize_scruple_record(&repair_json_object(line)?)
}

fn normalize_scruple_record(line: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    let mut record = if has_kind_and_text(&value) {
        value
    } else {
        let fields = value.as_object()?;
        if fields.len() != 1 {
            return None;
        }
        let (kind, text) = fields.iter().next()?;
        let text = text.as_str()?;
        let kind = canonical_element_kind(kind)?;
        serde_json::from_value::<Element>(serde_json::Value::String(kind.to_owned())).ok()?;
        serde_json::json!({ "kind": kind, "text": text })
    };
    let fields = record.as_object_mut()?;
    if let Some(kind) = fields
        .get("kind")
        .and_then(serde_json::Value::as_str)
        .and_then(canonical_element_kind)
    {
        fields.insert("kind".into(), serde_json::Value::String(kind.into()));
    }
    normalize_scene_number(fields);
    fields.retain(|key, _| {
        matches!(
            key.as_str(),
            "kind" | "text" | "scene_number" | "synopsis" | "omitted" | "dual" | "style"
        )
    });
    serde_json::to_string(&record).ok()
}

fn canonical_element_kind(kind: &str) -> Option<&'static str> {
    let compact = kind
        .chars()
        .filter(|character| !character.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect::<String>();
    match compact.as_str() {
        "sceneheading" => Some("SceneHeading"),
        "action" => Some("Action"),
        "character" => Some("Character"),
        "dialogue" => Some("Dialogue"),
        "parenthetical" => Some("Parenthetical"),
        "transition" => Some("Transition"),
        "shot" => Some("Shot"),
        "general" => Some("General"),
        "centered" => Some("Centered"),
        "lyrics" => Some("Lyrics"),
        "section" => Some("Section"),
        "synopsis" => Some("Synopsis"),
        "pagebreak" => Some("PageBreak"),
        _ => None,
    }
}

fn repair_json_object(line: &str) -> Option<String> {
    let original = line.trim().trim_start_matches('\u{feff}');
    let mut bases = vec![original.to_owned()];
    if let Some(without_slash) = original.strip_suffix('\\') {
        bases.push(without_slash.trim_end().to_owned());
    }
    for base in bases.clone() {
        if let Some(version_start) = base.find("\"version\"") {
            let after_key = &base[version_start + "\"version\"".len()..];
            if let Some(colon) = after_key.find(':') {
                let value_start = version_start + "\"version\"".len() + colon + 1;
                let digits_start = value_start + base[value_start..].len()
                    - base[value_start..].trim_start().len();
                let digits_end = digits_start
                    + base[digits_start..]
                        .bytes()
                        .take_while(u8::is_ascii_digit)
                        .count();
                if digits_end > digits_start && base.as_bytes().get(digits_end) == Some(&b'"') {
                    let mut fixed = base;
                    fixed.remove(digits_end);
                    bases.push(fixed);
                }
            }
        }
    }
    for base in bases.clone() {
        if let Some(with_text_field) = insert_missing_text_key(&base) {
            bases.push(with_text_field);
        }
    }
    let mut candidates = bases.clone();
    for base in bases {
        if base.ends_with("\"\"") {
            candidates.push(format!("{}}}", &base[..base.len() - 1]));
        }
        if base.ends_with('"') {
            candidates.push(format!("{base}}}"));
        } else {
            candidates.push(format!("{base}\"}}"));
        }
    }
    candidates.into_iter().find(|candidate| {
        serde_json::from_str::<serde_json::Value>(candidate)
            .ok()
            .is_some_and(|value| value.is_object())
    })
}

fn insert_missing_text_key(line: &str) -> Option<String> {
    let key_start = line.find("\"kind\"")?;
    let after_key = &line[key_start + "\"kind\"".len()..];
    let colon = after_key.find(':')? + key_start + "\"kind\"".len();
    let mut value_start = colon + 1;
    while line
        .as_bytes()
        .get(value_start)
        .is_some_and(u8::is_ascii_whitespace)
    {
        value_start += 1;
    }
    if line.as_bytes().get(value_start) != Some(&b'"') {
        return None;
    }
    let mut index = value_start + 1;
    while let Some(byte) = line.as_bytes().get(index) {
        match byte {
            b'\\' => index += 2,
            b'"' => {
                index += 1;
                break;
            }
            _ => index += 1,
        }
    }
    let value_end = index;
    while line
        .as_bytes()
        .get(index)
        .is_some_and(u8::is_ascii_whitespace)
    {
        index += 1;
    }
    if line.as_bytes().get(index) != Some(&b':') {
        return None;
    }
    Some(format!(
        "{},\"text\":{}",
        &line[..value_end],
        &line[index + 1..]
    ))
}

fn has_kind_and_text(value: &serde_json::Value) -> bool {
    value.is_object()
        && value
            .get("kind")
            .and_then(serde_json::Value::as_str)
            .is_some()
        && value
            .get("text")
            .and_then(serde_json::Value::as_str)
            .is_some()
}

fn strip_generated_title_page(source: &mut String) -> bool {
    let mut lines: Vec<_> = source.lines().map(str::to_owned).collect();
    let before = lines.len();
    lines.retain(|line| !line.trim_start().starts_with("Title Page:"));
    let mut changed = lines.len() != before;
    if let Some(index) = lines.iter().position(|line| !line.trim().is_empty())
        && let Ok(mut header) = serde_json::from_str::<serde_json::Value>(&lines[index])
        && header.get("format").and_then(serde_json::Value::as_str) == Some("Scruple")
        && header.get("version").and_then(serde_json::Value::as_u64) == Some(1)
        && let Some(fields) = header.as_object_mut()
        && fields.remove("title_page").is_some()
        && let Ok(serialized) = serde_json::to_string(&header)
    {
        lines[index] = serialized;
        changed = true;
    }
    if changed {
        *source = lines.join("\n");
    }
    changed
}

fn remove_repeated_headings(paragraphs: &mut Vec<Paragraph>) -> bool {
    let Some(first) = paragraphs
        .first()
        .filter(|p| p.kind == Element::SceneHeading)
    else {
        return false;
    };
    if !paragraphs[1..]
        .iter()
        .filter(|p| p.kind == Element::SceneHeading)
        .all(|heading| is_continuation(first, heading))
    {
        return false;
    }
    let initial_heading = first.id;
    let before = paragraphs.len();
    paragraphs.retain(|p| p.kind != Element::SceneHeading || p.id == initial_heading);
    paragraphs.len() < before
}

fn is_continuation(first: &Paragraph, heading: &Paragraph) -> bool {
    let mut duplicate = heading.clone();
    duplicate.id = first.id;
    duplicate.text.clone_from(&first.text);
    if duplicate.scene_number.is_none() {
        duplicate.scene_number.clone_from(&first.scene_number);
    }
    if duplicate.synopsis.is_empty() {
        duplicate.synopsis.clone_from(&first.synopsis);
    }
    if &duplicate != first {
        return false;
    }

    if first.text.trim().eq_ignore_ascii_case(heading.text.trim()) {
        return true;
    }
    let Some((location, _)) = split_slug(&first.text) else {
        return false;
    };
    split_slug(&heading.text).is_some_and(|(next_location, time)| {
        location.trim().eq_ignore_ascii_case(next_location.trim())
            && time.trim().eq_ignore_ascii_case("CONTINUOUS")
    })
}

fn split_slug(text: &str) -> Option<(&str, &str)> {
    let (start, separator) = [" - ", " – ", " — "]
        .into_iter()
        .filter_map(|separator| text.rfind(separator).map(|start| (start, separator)))
        .max_by_key(|&(start, _)| start)?;
    Some((&text[..start], &text[start + separator.len()..]))
}

fn replace_action_dashes(paragraph: &mut Paragraph) {
    let dashes: Vec<_> = paragraph
        .text
        .match_indices('—')
        .map(|(byte, _)| byte)
        .collect();
    for dash in dashes.into_iter().rev() {
        let start = paragraph.text[..dash].trim_end_matches([' ', '\t']).len();
        let dash_end = dash + '—'.len_utf8();
        let end = paragraph.text.len()
            - paragraph.text[dash_end..]
                .trim_start_matches([' ', '\t'])
                .len();
        scrupulous_studio_doc::TextStyleRange::replace(
            &mut paragraph.style_ranges,
            paragraph.text[..start].chars().count(),
            paragraph.text[..end].chars().count(),
            3,
        );
        paragraph.text.replace_range(start..end, " - ");
    }
}

fn split_embedded_dialogue_cues(paragraphs: Vec<Paragraph>) -> (Vec<Paragraph>, bool) {
    let mut changed = false;
    let mut formatted = Vec::with_capacity(paragraphs.len());
    for paragraph in paragraphs {
        if paragraph.kind != Element::Dialogue {
            formatted.push(paragraph);
            continue;
        }
        let Some((cue, dialogue)) = split_dialogue_cue(&paragraph.text) else {
            formatted.push(paragraph);
            continue;
        };

        changed = true;
        formatted.push(generated_paragraph(&paragraph, Element::Character, &cue));
        let mut dialogue = dialogue;
        if let Some((parenthetical, rest)) = leading_parenthetical(&dialogue) {
            formatted.push(generated_paragraph(
                &paragraph,
                Element::Parenthetical,
                parenthetical,
            ));
            dialogue = rest.to_owned();
        }
        if !dialogue.trim().is_empty() {
            formatted.push(generated_paragraph(
                &paragraph,
                Element::Dialogue,
                &dialogue,
            ));
        }
    }
    (formatted, changed)
}

fn split_dialogue_cue(text: &str) -> Option<(String, String)> {
    let (first_line, rest) = text.split_once('\n').unwrap_or((text, ""));
    if let Some((cue, spoken)) = first_line.split_once(':')
        && looks_like_dialogue_cue(cue.trim())
    {
        let dialogue = [spoken.trim(), rest.trim_start()]
            .into_iter()
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        return Some((cue.trim().to_owned(), dialogue));
    }
    if looks_like_dialogue_cue(first_line.trim()) {
        return Some((first_line.trim().to_owned(), rest.to_owned()));
    }
    None
}

fn leading_parenthetical(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start();
    let close = text.find(')')?;
    if !text.starts_with('(') {
        return None;
    }
    let parenthetical = &text[..=close];
    let rest = text[close + 1..].trim_start();
    Some((parenthetical, rest))
}

fn remove_generated_placeholders(paragraphs: Vec<Paragraph>) -> (Vec<Paragraph>, bool) {
    let before = paragraphs.len();
    let paragraphs = paragraphs
        .into_iter()
        .filter(|paragraph| {
            !paragraph
                .text
                .trim()
                .to_ascii_lowercase()
                .starts_with("text missing")
        })
        .collect::<Vec<_>>();
    let changed = paragraphs.len() != before;
    (paragraphs, changed)
}

fn remove_repeated_blocks(paragraphs: &mut Vec<Paragraph>) -> bool {
    const MIN_REPEAT_BLOCK: usize = 6;
    let mut changed = false;
    while let Some((start, length)) = repeated_block(paragraphs, MIN_REPEAT_BLOCK) {
        paragraphs.drain(start..start + length);
        changed = true;
    }
    changed
}

fn repeated_block(paragraphs: &[Paragraph], minimum: usize) -> Option<(usize, usize)> {
    if paragraphs.len() < minimum * 2 {
        return None;
    }
    let mut seen: HashMap<u64, Vec<usize>> = HashMap::new();
    for start in 0..=paragraphs.len() - minimum {
        let hash = paragraph_window_hash(paragraphs, start, minimum);
        if let Some(previous) = seen.get(&hash) {
            for &earlier in previous {
                if start >= earlier + minimum
                    && paragraphs_match(paragraphs, earlier, start, minimum)
                {
                    let mut length = minimum;
                    while start + length < paragraphs.len()
                        && paragraphs_match(paragraphs, earlier, start, length + 1)
                    {
                        length += 1;
                    }
                    return Some((start, length));
                }
            }
        }
        seen.entry(hash).or_default().push(start);
    }
    None
}

fn paragraph_window_hash(paragraphs: &[Paragraph], start: usize, length: usize) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for paragraph in &paragraphs[start..start + length] {
        format!("{:?}", paragraph.kind).hash(&mut hasher);
        paragraph.text.hash(&mut hasher);
        paragraph.scene_number.hash(&mut hasher);
        paragraph.synopsis.hash(&mut hasher);
    }
    hasher.finish()
}

fn paragraphs_match(paragraphs: &[Paragraph], left: usize, right: usize, length: usize) -> bool {
    paragraphs[left..left + length]
        .iter()
        .zip(&paragraphs[right..right + length])
        .all(|(left, right)| {
            left.kind == right.kind
                && left.text == right.text
                && left.scene_number == right.scene_number
                && left.synopsis == right.synopsis
        })
}

fn generated_paragraph(source: &Paragraph, kind: Element, text: &str) -> Paragraph {
    let mut paragraph = Paragraph::new(source.id, kind, text);
    paragraph.style = source.style.clone();
    if kind == Element::Character {
        paragraph.dual = source.dual;
    }
    paragraph
}

fn looks_like_dialogue_cue(text: &str) -> bool {
    let upper = text.trim().to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "I" | "NO"
            | "YES"
            | "OK"
            | "OKAY"
            | "OH"
            | "HEY"
            | "WHAT"
            | "WAIT"
            | "STOP"
            | "GO"
            | "WELL"
            | "FINE"
            | "SURE"
            | "MAYBE"
            | "PLEASE"
            | "THANKS"
    ) {
        return false;
    }
    is_character_cue(text)
}

fn is_character_cue(text: &str) -> bool {
    let text = text.trim();
    if text.is_empty() || text.contains(['\n', '\r']) {
        return false;
    }
    let cue = age_annotation(text).map_or(text, |(range, _)| text[..range.start].trim_end());
    let name_tokens = cue.split_whitespace().all(|token| {
        let letters: Vec<_> = token
            .chars()
            .filter(|character| character.is_alphabetic())
            .collect();
        letters.is_empty()
            || (letters[0].is_uppercase()
                && (letters.iter().all(|letter| letter.is_uppercase())
                    || letters.iter().skip(1).all(|letter| letter.is_lowercase())))
    });
    !cue.is_empty()
        && cue.chars().any(char::is_alphabetic)
        && name_tokens
        && cue.chars().all(|character| {
            character.is_alphanumeric()
                || character.is_whitespace()
                || matches!(character, '.' | ',' | '\'' | '’' | '-' | '(' | ')' | '#')
        })
}

fn format_cues(document: &Document, paragraphs: Vec<Paragraph>) -> (Vec<Paragraph>, bool) {
    let mut changed = false;
    let mut formatted: Vec<Paragraph> = Vec::with_capacity(paragraphs.len());
    let mut introduced = HashSet::new();
    let mut source = paragraphs.into_iter().peekable();
    while let Some(mut paragraph) = source.next() {
        if paragraph.kind == Element::Character && !is_character_cue(&paragraph.text) {
            paragraph.kind = Element::Action;
            formatted.push(paragraph);
            changed = true;
            continue;
        }
        if paragraph.kind == Element::Character {
            let cue_start = formatted.len();
            let dual_partner = if paragraph.dual {
                formatted
                    .iter()
                    .rposition(|line| {
                        !matches!(line.kind, Element::Parenthetical | Element::Dialogue)
                    })
                    .filter(|&index| {
                        formatted[index].kind == Element::Character && index + 1 < cue_start
                    })
            } else {
                None
            };
            if let Some((range, age)) = age_annotation(&paragraph.text) {
                let prefix = paragraph.text[..range.start].trim_end();
                let name = scrupulous_studio_doc::character_name(prefix);
                if introduced.insert((name.clone(), age.to_ascii_lowercase())) {
                    formatted.push(Paragraph::new(
                        paragraph.id,
                        Element::Action,
                        format!("{name}, {age}."),
                    ));
                }
                // Cues carrying inline range metadata retain their ranges for the remaining text.
                let before = prefix.chars().count();
                let suffix = paragraph.text[range.end..].trim_start();
                let suffix_start = paragraph.text[..paragraph.text.len() - suffix.len()]
                    .chars()
                    .count();
                scrupulous_studio_doc::TextStyleRange::replace(
                    &mut paragraph.style_ranges,
                    before,
                    suffix_start,
                    usize::from(!suffix.is_empty()),
                );
                paragraph.text = if suffix.is_empty() {
                    prefix.to_owned()
                } else {
                    format!("{prefix} {suffix}")
                };
                changed = true;
            }
            let mut cue = paragraph;
            let mut pending_cue = true;
            let mut emitted_cue = false;
            let mut leading_delivery = Vec::new();
            while source
                .peek()
                .is_some_and(|line| matches!(line.kind, Element::Parenthetical | Element::Dialogue))
            {
                let Some(line) = source.next() else { break };
                if line.kind == Element::Parenthetical
                    && parenthetical_needs_action(document, &line)
                {
                    if let Some(action) = parenthetical_action(&line) {
                        formatted.push(action);
                    }
                    pending_cue = true;
                    changed = true;
                } else if line.kind == Element::Parenthetical {
                    leading_delivery.push(line);
                } else {
                    if pending_cue {
                        formatted.push(cue.clone());
                        cue.dual = false;
                        pending_cue = false;
                        emitted_cue = true;
                    }
                    formatted.append(&mut leading_delivery);
                    formatted.push(line);
                }
            }
            if !leading_delivery.is_empty() {
                for line in leading_delivery {
                    if let Some(action) = parenthetical_action(&line) {
                        formatted.push(action);
                    }
                }
                changed = true;
            }
            // Retain a cue with no dialogue, as supplied by the model.
            if !emitted_cue {
                formatted.push(cue);
            }
            if let Some(left_cue) = dual_partner
                && let Some(action_count) = formatted[cue_start..]
                    .iter()
                    .position(|line| line.kind == Element::Character)
                && action_count > 0
            {
                // Keep the two speakers adjacent when a leading beat becomes Action.
                formatted[left_cue..cue_start + action_count].rotate_right(action_count);
            }
        } else if paragraph.kind == Element::Parenthetical {
            if let Some(action) = parenthetical_action(&paragraph) {
                formatted.push(action);
            }
            changed = true;
        } else {
            formatted.push(paragraph);
        }
    }
    (formatted, changed)
}

fn age_annotation(text: &str) -> Option<(Range<usize>, &str)> {
    if let Some(annotation) = text.match_indices('(').find_map(|(start, _)| {
        let end = start + text[start..].find(')')?;
        let age = text[start + 1..end].trim();
        (start > 0 && is_age(age)).then_some((start..end + 1, age))
    }) {
        return Some(annotation);
    }
    let (name, suffix) = text.rsplit_once(',')?;
    let age = suffix.split('(').next()?.trim();
    let end = name.len() + 1 + suffix.find('(').unwrap_or(suffix.len());
    (!name.trim().is_empty() && is_age(age)).then_some((name.len()..end, age))
}

fn is_age(text: &str) -> bool {
    let age = text.to_ascii_lowercase();
    let age = [
        "age ", "aged ", "early ", "mid ", "late ", "early-", "mid-", "late-",
    ]
    .into_iter()
    .find_map(|prefix| age.strip_prefix(prefix))
    .unwrap_or(&age);
    let numeric = |value: &str| {
        let value = value.strip_suffix('s').unwrap_or(value);
        (1..=3).contains(&value.len()) && value.bytes().all(|b| b.is_ascii_digit())
    };
    numeric(age)
        || age
            .split_once(['-', '–'])
            .is_some_and(|(low, high)| numeric(low.trim()) && numeric(high.trim()))
}

fn parenthetical_needs_action(document: &Document, paragraph: &Paragraph) -> bool {
    if paragraph_line_ends(document, paragraph).len() > MAX_PARENTHETICAL_LINES {
        return true;
    }
    // Catch common physical beats. The model handles contextual delivery distinctions.
    let direction = paragraph
        .text
        .trim()
        .trim_start_matches('(')
        .trim_end_matches(')')
        .to_ascii_lowercase();
    direction.split([',', ';']).any(|clause| {
        if let Some(location) = clause.trim().strip_prefix("from the ")
            && matches!(
                location,
                "doorway" | "hall" | "hallway" | "next room" | "other room" | "window"
            )
        {
            return true;
        }
        let first = clause
            .split_whitespace()
            .find(|word| !matches!(*word, "while" | "without" | "then" | "she" | "he" | "they"));
        matches!(
            first,
            Some(
                "crossing"
                    | "fingers"
                    | "grabbing"
                    | "kneeling"
                    | "looking"
                    | "opening"
                    | "picking"
                    | "points"
                    | "pointing"
                    | "pulling"
                    | "reaching"
                    | "shuffling"
                    | "sits"
                    | "sitting"
                    | "standing"
                    | "steps"
                    | "stepping"
                    | "taking"
                    | "turning"
                    | "walking"
                    | "wiping"
                    | "writing"
            )
        )
    })
}

fn parenthetical_action(paragraph: &Paragraph) -> Option<Paragraph> {
    let text = paragraph.text.trim();
    let content = text
        .strip_prefix('(')
        .and_then(|inside| inside.strip_suffix(')'))
        .unwrap_or(text);
    let start = paragraph.text[..paragraph.text.find(content)?]
        .chars()
        .count();
    let mut action = paragraph_slice(paragraph, start..start + content.chars().count())?;
    action.kind = Element::Action;
    Some(action)
}

fn paragraph_slice(paragraph: &Paragraph, range: Range<usize>) -> Option<Paragraph> {
    let byte = |offset| {
        paragraph
            .text
            .char_indices()
            .nth(offset)
            .map_or(paragraph.text.len(), |(i, _)| i)
    };
    let raw = &paragraph.text[byte(range.start)..byte(range.end)];
    let visible = raw.trim();
    if visible.is_empty() {
        return None;
    }
    let start = range.start + raw[..raw.len() - raw.trim_start().len()].chars().count();
    let end = start + visible.chars().count();
    let mut block = paragraph.clone();
    block.text = scrupulous_switcher::fountain::selected_text(&paragraph.text, start, end);
    let prefix = block
        .text
        .find(visible)
        .map_or(0, |byte| block.text[..byte].chars().count());
    block.style_ranges = paragraph
        .style_ranges
        .iter()
        .filter_map(|style| style.clipped(start..end, prefix))
        .collect();
    Some(block)
}

pub(super) fn apply(
    document: &mut Document,
    selected: &mut Id,
    edit: SceneDraftEdit,
    source: &str,
) -> Result<()> {
    if !document.kind.is_screenplay() {
        return Err(Error::Invalid("Scene drafts require a screenplay.".into()));
    }
    let format = detect_format(source);
    let smart_quotes = document.writer_preferences.smart_quotes;
    let fountain;
    let source = if format == SceneDraftFormat::Fountain {
        fountain = scrupulous_switcher::typography::smart_apostrophes(source, smart_quotes);
        fountain.as_ref()
    } else {
        source
    };
    let complete_scene = matches!(edit, SceneDraftEdit::InsertAfter(_));
    let mut paragraphs = parse_as(source, complete_scene, format)?;
    let anchor = match edit {
        SceneDraftEdit::InsertAfter(anchor) => anchor,
        SceneDraftEdit::AppendTo(scene) | SceneDraftEdit::ReplaceBody(scene) => Some(scene),
    };
    let range = anchor
        .map(|id| {
            scene_range(document, id).ok_or_else(|| {
                Error::Invalid("The target scene is no longer in the screenplay.".into())
            })
        })
        .transpose()?;
    if !complete_scene
        && range
            .as_ref()
            .is_some_and(|range| document.paragraphs[range.start].omitted)
    {
        return Err(Error::Invalid("The target scene is omitted.".into()));
    }

    let at = match (edit, &range) {
        (SceneDraftEdit::AppendTo(_), Some(range)) => document.paragraphs[range.clone()]
            .iter()
            .rposition(|p| p.kind.is_printed() || p.kind == Element::Synopsis)
            .map_or(range.start + 1, |offset| range.start + 1 + offset),
        (_, Some(range)) => range.end,
        _ => {
            if let [blank] = document.paragraphs.as_slice()
                && *blank == Paragraph::new(blank.id, Element::Action, "")
                && document.notes.is_empty()
                && document.tags.is_empty()
                && document.locked_pages.is_empty()
            {
                document.paragraphs.clear();
            }
            document.paragraphs.len()
        }
    };
    let revision = document.recording_revision();
    for p in &mut paragraphs {
        p.id = document.allocate_id()?;
        if format == SceneDraftFormat::Fountain {
            p.text = scrupulous_switcher::clipboard::clean_formatted_text(&p.text);
        } else if let std::borrow::Cow::Owned(text) =
            scrupulous_switcher::typography::smart_apostrophes(&p.text, smart_quotes)
        {
            p.text = text;
        }
        // Production numbers belong to the receiving script.
        p.scene_number = (p.kind == Element::SceneHeading && document.scene_numbers_locked)
            .then(|| inserted_number(document, at));
        if let Some(revision) = revision {
            p.mark_range(0, p.text.chars().count(), Some(revision));
        }
    }
    if let Some(last) = paragraphs.last() {
        *selected = last.id;
    }
    if let (SceneDraftEdit::ReplaceBody(scene), Some(range)) = (edit, range) {
        replace_body(document, scene, range.start + 1..range.end, paragraphs)?;
    } else {
        document.paragraphs.splice(at..at, paragraphs);
    }
    production_edit::sort_locks(document);
    Ok(())
}

fn replace_body(
    document: &mut Document,
    scene: Id,
    body: Range<usize>,
    mut replacement: Vec<Paragraph>,
) -> Result<()> {
    let items = &document.paragraphs[body.clone()];
    let removed: HashSet<_> = items
        .iter()
        .filter(|p| p.kind.is_printed())
        .map(|p| p.id)
        .collect();
    if items.iter().any(|p| p.subtitle_timing.is_some())
        || document
            .locked_pages
            .iter()
            .any(|lock| removed.contains(&lock.paragraph))
    {
        return Err(Error::Invalid(
            "This scene body contains locked page boundaries or timed dialogue cues. Copy the result to review it alongside the scene.".into(),
        ));
    }
    if let Some(revision) = document.recording_revision()
        && !removed.is_empty()
        && let Some(first) = replacement.first_mut()
    {
        first
            .deletion_marks
            .push(scrupulous_studio_doc::DeletionMark {
                offset: 0,
                revision,
            });
    }
    // Reuse the old body slots so outline summaries and explicit page breaks stay in order.
    let last_printed = items.iter().rposition(|p| p.kind.is_printed());
    let mut updated = Vec::with_capacity(items.len().max(replacement.len()));
    let mut replacement = replacement.into_iter();
    for (index, paragraph) in document.paragraphs.drain(body.clone()).enumerate() {
        if paragraph.kind.is_printed() {
            updated.extend(replacement.next());
        } else {
            updated.push(paragraph);
        }
        if last_printed == Some(index) {
            updated.extend(replacement.by_ref());
        }
    }
    updated.extend(replacement);
    document.paragraphs.splice(body.start..body.start, updated);
    // Preserve editorial annotations on the stable scene heading.
    for note in &mut document.notes {
        if removed.contains(&note.paragraph) {
            note.paragraph = scene;
        }
    }
    for tag in &mut document.tags {
        if removed.contains(&tag.paragraph) {
            tag.paragraph = scene;
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn v1_record(kind: &str, text: &str) -> serde_json::Value {
        serde_json::json!({ "kind": kind, "text": text })
    }

    fn v1_source(records: impl IntoIterator<Item = serde_json::Value>) -> String {
        std::iter::once(scrupulous_switcher::scruple::HEADER.to_owned())
            .chain(records.into_iter().map(|record| record.to_string()))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn recovers_repeated_scene_headings_in_fountain_and_keeps_the_first_number() {
        let document = Document::default();
        let source = concat!(
            "INT. APARTMENT - NIGHT #41#\n\nA matchbox lands on the floor.\n\n",
            "INT. APARTMENT - CONTINUOUS\n\nThe matchbox slides beneath a chair.\n\n",
            "INT. APARTMENT - NIGHT\n\nA hand reaches for it.\n"
        );
        let text = format_generated_scene(&document, source, true, None).unwrap();
        let paragraphs = parse_as(&text, true, SceneDraftFormat::Fountain).unwrap();
        assert_eq!(paragraphs[0].text, "INT. APARTMENT - NIGHT");
        assert_eq!(paragraphs[0].scene_number.as_deref(), Some("41"));
        assert_eq!(paragraphs.len(), 4);
        assert_eq!(paragraphs[1].text, "A matchbox lands on the floor.");
        assert_eq!(paragraphs[2].text, "The matchbox slides beneath a chair.");
        assert_eq!(paragraphs[3].text, "A hand reaches for it.");
    }

    #[test]
    fn refuses_to_merge_different_scene_locations_times_and_assigned_numbers() {
        let document = Document::default();
        for heading in [
            "INT. APARTMENT - LATER",
            "INT. KITCHEN - CONTINUOUS",
            "EXT. APARTMENT - CONTINUOUS",
            "INT. APARTMENT - CONTINUOUS",
        ] {
            let mut extra_heading = v1_record("SceneHeading", heading);
            if heading == "INT. APARTMENT - CONTINUOUS" {
                extra_heading["scene_number"] = serde_json::json!("42");
            }
            let input = v1_source([
                serde_json::json!({"kind":"SceneHeading","text":"INT. APARTMENT - NIGHT","scene_number":"41"}),
                v1_record("Action", "A cup tips."),
                v1_record("SceneHeading", "INT. APARTMENT - CONTINUOUS"),
                v1_record("Action", "Water spills."),
                extra_heading,
                v1_record("Action", "A bell rings."),
            ]);
            assert!(format_generated_scene(&document, &input, true, None).is_none());
            assert!(validate(&input, true).is_err());
        }
    }

    #[test]
    fn generated_action_splits_at_sentences_within_the_wrapped_line_limit() {
        let document = Document::default();
        let text = (1..=8)
            .map(|n| format!("Maya pulls drawer {n} out and checks the envelope on the bottom."))
            .collect::<Vec<_>>()
            .join(" ");
        for (format, input) in [
            (
                SceneDraftFormat::Fountain,
                format!("INT. OFFICE - DAY\n\n{text}"),
            ),
            (
                SceneDraftFormat::Scruple,
                v1_source([
                    v1_record("SceneHeading", "INT. OFFICE - DAY"),
                    v1_record("Action", &text),
                ]),
            ),
        ] {
            let normalized = format_generated_scene(&document, &input, true, Some(format)).unwrap();
            let paragraphs = parse_as(&normalized, true, format).unwrap();
            let actions = &paragraphs[1..];
            assert!(actions.len() > 1);
            assert!(actions.iter().all(|p| {
                p.kind == Element::Action
                    && p.text.ends_with('.')
                    && paragraph_line_ends(&document, p).len() <= MAX_ACTION_LINES
            }));
            assert_eq!(
                actions
                    .iter()
                    .map(|p| p.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" "),
                text
            );
            assert!(format_generated_scene(&document, &normalized, true, Some(format)).is_none());
        }
    }

    #[test]
    fn moves_ages_and_physical_directions_and_keeps_dialogue_attached() {
        let document = Document::default();
        let long_delivery = "without lifting her voice above the hum of the refrigerator even after the kitchen goes quiet";
        let source = v1_source([
            v1_record("SceneHeading", "INT. KITCHEN - DAY"),
            v1_record("Action", "A cup tips — water spills."),
            v1_record("Character", "MAYA (V.O.) (30s)"),
            v1_record("Parenthetical", "(wiping flour from her apron)"),
            v1_record("Parenthetical", "(quietly)"),
            v1_record("Dialogue", "Wait — there."),
            v1_record("Parenthetical", long_delivery),
            v1_record("Dialogue", "Now go."),
            v1_record("Character", "LEON, 42 (O.S.)"),
            v1_record("Dialogue", "Okay."),
        ]);
        let normalized = format_generated_scene(&document, &source, true, None).unwrap();
        let result = scrupulous_switcher::scruple::read(&normalized).unwrap();
        let items: Vec<_> = result.paragraphs[1..]
            .iter()
            .map(|p| (p.kind, p.text.as_str()))
            .collect();
        assert_eq!(
            items,
            [
                (Element::Action, "A cup tips - water spills."),
                (Element::Action, "MAYA, 30s."),
                (Element::Action, "wiping flour from her apron"),
                (Element::Character, "MAYA (V.O.)"),
                (Element::Parenthetical, "(quietly)"),
                (Element::Dialogue, "Wait — there."),
                (Element::Action, long_delivery),
                (Element::Character, "MAYA (V.O.)"),
                (Element::Dialogue, "Now go."),
                (Element::Action, "LEON, 42."),
                (Element::Character, "LEON (O.S.)"),
                (Element::Dialogue, "Okay."),
            ]
        );
        assert!(format_generated_scene(&document, &normalized, true, None).is_none());
    }

    #[test]
    fn keeps_dual_speakers_adjacent_when_the_second_cue_has_an_age() {
        let document = Document::default();
        let mut dual_speaker = v1_record("Character", "LEON (42)");
        dual_speaker["dual"] = serde_json::json!(true);
        let source = v1_source([
            v1_record("SceneHeading", "INT. OFFICE - DAY"),
            v1_record("Character", "MAYA"),
            v1_record("Dialogue", "Wait."),
            dual_speaker,
            v1_record("Parenthetical", "(standing)"),
            v1_record("Dialogue", "Go."),
        ]);
        let normalized = format_generated_scene(&document, &source, true, None).unwrap();
        let result = scrupulous_switcher::scruple::read(&normalized).unwrap();
        assert_eq!(result.paragraphs[1].text, "LEON, 42.");
        assert_eq!(result.paragraphs[2].kind, Element::Action);
        assert_eq!(result.paragraphs[3].text, "MAYA");
        assert_eq!(result.paragraphs[5].text, "LEON");
        assert!(result.paragraphs[5].dual);
    }

    #[test]
    fn applies_a_fenced_scruple_v1_scene() {
        let mut document = Document::default();
        document.writer_preferences.smart_quotes = true;
        let mut selected = document.paragraphs[0].id;
        let source = format!(
            "```scruple\n{}\n```",
            v1_source([
                v1_record("SceneHeading", "INT. STATION - NIGHT"),
                v1_record("Action", "Maya's file: C:\\night.  "),
            ])
        );
        validate(&source, true).unwrap();
        apply(
            &mut document,
            &mut selected,
            SceneDraftEdit::InsertAfter(None),
            &source,
        )
        .unwrap();
        let paragraph = &document.paragraphs[1];
        assert_eq!(paragraph.text, "Maya’s file: C:\\night.  ");
        assert_eq!(selected, paragraph.id);
        document.validate().unwrap();
    }
}
