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
    ReplaceParagraph { scene: Id, paragraph: Id },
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

/// Parse and validate a draft for review using the same rules as insertion.
pub fn parse_as(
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
    format_generated(document, source, complete_scene, format, None)
}

/// Models sometimes echo the locked heading in front of a replacement body.
/// Only the actual target heading may be removed.
pub fn format_generated_revision(
    document: &Document,
    source: &str,
    format: SceneDraftFormat,
    heading: &str,
) -> Option<String> {
    format_generated(document, source, false, Some(format), Some(heading))
}

fn format_generated(
    document: &Document,
    source: &str,
    complete_scene: bool,
    format: Option<SceneDraftFormat>,
    fixed_heading: Option<&str>,
) -> Option<String> {
    let unfenced = generated_source(source);
    let format = format.unwrap_or_else(|| {
        if unfenced.starts_with('{')
            || unfenced
                .strip_prefix('[')
                .is_some_and(|s| s.trim_start().starts_with('{'))
        {
            SceneDraftFormat::Scruple
        } else {
            detect_format(source)
        }
    });
    let mut changed = false;
    let mut paragraphs = match read_draft(source, format) {
        Ok(paragraphs) => paragraphs,
        Err(_) if format == SceneDraftFormat::Scruple => {
            let repaired = repair_generated_scruple(unfenced)?;
            changed = true;
            read_draft(&repaired, format).ok()?
        }
        Err(_) => return None,
    };
    if format == SceneDraftFormat::Scruple {
        for paragraph in &mut paragraphs {
            if paragraph.kind == Element::SceneHeading {
                let heading = normalized_heading(&paragraph.text);
                changed |= heading != paragraph.text;
                paragraph.text = heading;
            }
        }
    }
    if let Some(heading) = fixed_heading
        && paragraphs.first().is_some_and(|p| {
            p.kind == Element::SceneHeading
                && normalized_heading(&p.text) == normalized_heading(heading)
        })
    {
        paragraphs.remove(0);
        changed = true;
    }
    let (paragraphs, placeholders_removed) = remove_generated_placeholders(paragraphs);
    let mut paragraphs = paragraphs;
    let duplicate_block_removed = remove_repeated_blocks(&mut paragraphs);
    let recovered = complete_scene && remove_repeated_headings(&mut paragraphs);
    check_scene_shape(&paragraphs, complete_scene).ok()?;
    let (paragraphs, dialogue_changed) = normalize_speech_blocks(paragraphs, format);
    let (paragraphs, cues_changed) = format_cues(document, paragraphs, format);
    changed |= placeholders_removed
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
    check_scene_shape(&formatted, complete_scene).ok()?;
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

fn generated_source(source: &str) -> &str {
    let source = source.trim().trim_start_matches('\u{feff}').trim_start();
    if let Some((tag, body)) = source.split_once('\n')
        && matches!(
            tag.trim().to_ascii_lowercase().as_str(),
            "```" | "```json" | "```jsonl" | "```scruple" | "```scrupule"
        )
        && let Some(body) = body.trim_end().strip_suffix("```")
    {
        return body.trim();
    }
    source
}

// Keep the file reader strict. Only generated output gets this recovery path,
// and every input object must be accounted for before returning a replacement.
fn repair_generated_scruple(source: &str) -> Option<String> {
    use serde_json::Value;
    let mut rest = source;
    if rest.starts_with("Title Page:") {
        rest = rest.split_once('\n')?.1.trim_start();
    }
    if let Some(inner) = rest.strip_prefix('[') {
        rest = inner.strip_suffix(']')?.trim();
    }
    let mut lines = vec![scrupulous_switcher::scruple::HEADER.to_owned()];
    while !rest.is_empty() {
        // Parse complete objects before trying line repair. This preserves nested
        // style objects, braces inside dialogue, and pretty-printed records.
        let mut stream = serde_json::Deserializer::from_str(rest).into_iter::<Value>();
        let mut value = if let Some(Ok(value)) = stream.next() {
            rest = &rest[stream.byte_offset()..];
            value
        } else {
            let (line, tail) = rest.split_once('\n').unwrap_or((rest, ""));
            rest = tail;
            let repaired = repair_json_object(line.trim_end().trim_end_matches(','))?;
            serde_json::from_str(&repaired).ok()?
        };
        rest = rest.trim_start();
        if let Some(tail) = rest.strip_prefix(',').or_else(|| rest.strip_prefix('\\')) {
            rest = tail.trim_start();
        }
        if let Some(format) = value.get("format") {
            if format != "Scruple" || scruple_version(value.get("version")?) != Some(1) {
                return None;
            }
            let fields = value.as_object_mut()?;
            fields.remove("format");
            fields.remove("version");
            fields.remove("title_page");
            if fields.is_empty() {
                continue;
            }
        }
        append_generated_record(value, &mut lines)?;
    }
    Some(lines.join("\n"))
}

fn append_generated_record(mut value: serde_json::Value, lines: &mut Vec<String>) -> Option<()> {
    let fields = value.as_object_mut()?;
    if !fields.contains_key("kind")
        && let Some(kind) = fields.remove("type")
    {
        fields.insert("kind".into(), kind);
    }
    // Some models collapse a whole speech into a single object.
    if let Some(speaker) = fields
        .remove("speaker")
        .or_else(|| fields.remove("character"))
    {
        let speaker = speaker.as_str()?.trim();
        if speaker.is_empty() {
            return None;
        }
        lines.push(serde_json::json!({"kind":"Character","text":speaker}).to_string());
        if let Some(direction) = fields.remove("parenthetical") {
            lines.push(
                serde_json::json!({"kind":"Parenthetical","text":direction.as_str()?}).to_string(),
            );
        }
        if let Some(dialogue) = fields.remove("dialogue") {
            if fields.contains_key("text") {
                return None;
            }
            fields.insert("text".into(), dialogue);
        }
        if fields.is_empty() {
            return Some(());
        }
        if fields
            .get("kind")
            .is_some_and(|kind| kind.as_str().and_then(canonical_element_kind) != Some("Dialogue"))
        {
            return None;
        }
        fields.insert("kind".into(), "Dialogue".into());
    }
    if fields.len() == 1 {
        let (kind, text) = fields.iter().next()?;
        let kind = canonical_element_kind(kind)?;
        lines.push(serde_json::json!({"kind":kind,"text":text.as_str()?}).to_string());
        return Some(());
    }
    let kind = canonical_element_kind(fields.get("kind")?.as_str()?)?;
    fields.insert("kind".into(), kind.into());
    normalize_scene_number(fields);
    lines.push(value.to_string());
    Some(())
}

fn scruple_version(value: &serde_json::Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str()?.parse::<u64>().ok())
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

fn canonical_element_kind(kind: &str) -> Option<&'static str> {
    let compact = kind
        .chars()
        .filter(|character| !character.is_whitespace() && !matches!(character, '_' | '-'))
        .flat_map(char::to_lowercase)
        .collect::<String>();
    match compact.as_str() {
        "sceneheading" | "slugline" => Some("SceneHeading"),
        "action" => Some("Action"),
        "character" | "charactercue" | "speaker" => Some("Character"),
        "dialogue" | "dialog" => Some("Dialogue"),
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
    if let Some(fixed) = escape_generated_quotes(original) {
        candidates.push(fixed);
    }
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

// Only repair unescaped quotation marks inside a final text string. Never
// absorb another field or record into the screenplay to make the JSON parse.
fn escape_generated_quotes(line: &str) -> Option<String> {
    let (_, tail) = line.split_once("\"text\"")?;
    let body = tail
        .trim_start()
        .strip_prefix(':')?
        .trim_start()
        .strip_prefix('"')?;
    let text = body.strip_suffix('}')?.trim_end().strip_suffix('"')?;
    if !text.contains('"') || text.contains(['{', '}', '\\']) {
        return None;
    }
    for (i, _) in text.match_indices('"') {
        let after = text[i + 1..].trim_start();
        if after.starts_with([':', ',']) {
            return None;
        }
    }
    let prefix = &line[..line.len() - body.len() - 1];
    Some(format!("{prefix}{}}}", serde_json::to_string(text).ok()?))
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

fn normalized_heading(text: &str) -> String {
    text.trim()
        .to_uppercase()
        .replace(" — ", " - ")
        .replace(" – ", " - ")
}

fn normalize_speech_blocks(
    paragraphs: Vec<Paragraph>,
    format: SceneDraftFormat,
) -> (Vec<Paragraph>, bool) {
    let mut changed = false;
    let mut formatted = Vec::with_capacity(paragraphs.len());
    for mut paragraph in paragraphs {
        match paragraph.kind {
            Element::Dialogue if is_packed_exchange(&paragraph.text) => {
                for line in paragraph
                    .text
                    .lines()
                    .filter(|line| !line.trim().is_empty())
                {
                    let turn = generated_paragraph(&paragraph, Element::Dialogue, line);
                    format_speech(&turn, format, &mut formatted);
                }
                changed = true;
                continue;
            }
            Element::Character | Element::Dialogue => {
                changed |= format_speech(&paragraph, format, &mut formatted);
                continue;
            }
            Element::Parenthetical if format == SceneDraftFormat::Scruple => {
                let text = paragraph.text.trim();
                if !text.contains(['(', ')']) {
                    paragraph.text = format!("({text})");
                    changed = true;
                }
            }
            _ => {}
        }
        formatted.push(paragraph);
    }
    (formatted, changed)
}

// Preserve ordinary wrapped dialogue. Only split a packed exchange when
// every nonblank line explicitly identifies its speaker.
fn is_packed_exchange(text: &str) -> bool {
    if !text.contains('\n') {
        return false;
    }
    let mut count = 0;
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let Some((name, words)) = line.split_once(':') else {
            return false;
        };
        if words.trim().is_empty()
            || name != name.to_uppercase()
            || !looks_like_dialogue_cue(name.trim())
        {
            return false;
        }
        count += 1;
    }
    count > 1
}

fn format_speech(source: &Paragraph, format: SceneDraftFormat, out: &mut Vec<Paragraph>) -> bool {
    let explicit = source.kind == Element::Character;
    let pending = out
        .iter()
        .rev()
        .find(|line| line.kind != Element::Parenthetical)
        .filter(|line| line.kind == Element::Character);
    let text = source.text.trim();
    // A single word, even in capitals, can be a perfectly good spoken line.
    // With an existing cue, only remove a prefix that repeats that speaker.
    let embedded = text.split_once([':', '\n']).filter(|(prefix, words)| {
        let name = prefix.trim();
        if name.is_empty() || words.trim().is_empty() {
            return false;
        }
        if explicit {
            return true;
        }
        if let Some(cue) = pending {
            return name.eq_ignore_ascii_case(cue.text.trim());
        }
        looks_like_dialogue_cue(name)
            && (text.as_bytes()[prefix.len()] == b':' || name == name.to_uppercase())
    });
    let mut changed = embedded.is_some();
    let mut speech = text;
    if explicit || embedded.is_some() {
        let (name, words) = embedded.unwrap_or((text.trim_end_matches(':'), ""));
        speech = words.trim();
        if explicit || pending.is_none() {
            let mut cue = generated_paragraph(source, Element::Character, name.trim());
            if format == SceneDraftFormat::Scruple {
                let upper = cue.text.to_uppercase();
                // Leave age annotations intact until format_cues moves them to Action.
                if !is_character_cue(name)
                    && age_annotation(name).is_none()
                    && name.split_whitespace().count() <= 3
                    && !name.ends_with('.')
                    && is_character_cue(&upper)
                {
                    cue.text = upper;
                }
            }
            changed |= cue.text != source.text;
            out.push(cue);
        }
    }
    if out
        .last()
        .is_some_and(|p| matches!(p.kind, Element::Character | Element::Parenthetical))
    {
        while let Some((direction, rest)) = leading_parenthetical(speech) {
            if rest.is_empty() {
                break;
            }
            out.push(generated_paragraph(
                source,
                Element::Parenthetical,
                direction,
            ));
            changed = true;
            speech = rest;
        }
    }
    if !speech.is_empty() {
        if changed {
            out.push(generated_paragraph(source, Element::Dialogue, speech));
        } else {
            out.push(source.clone());
        }
    }
    changed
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

fn format_cues(
    document: &Document,
    paragraphs: Vec<Paragraph>,
    format: SceneDraftFormat,
) -> (Vec<Paragraph>, bool) {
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
            if format == SceneDraftFormat::Scruple {
                let upper = paragraph.text.to_uppercase();
                changed |= upper != paragraph.text;
                paragraph.text = upper;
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
        SceneDraftEdit::AppendTo(scene)
        | SceneDraftEdit::ReplaceBody(scene)
        | SceneDraftEdit::ReplaceParagraph { scene, .. } => Some(scene),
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

    if let (SceneDraftEdit::ReplaceParagraph { paragraph, .. }, Some(range)) = (edit, &range) {
        let [replacement] = paragraphs.as_slice() else {
            return Err(Error::Invalid(
                "Keep exactly one replacement paragraph.".into(),
            ));
        };
        let original = document.paragraphs[range.clone()]
            .iter()
            .find(|p| p.id == paragraph);
        if !original.is_some_and(|p| {
            !p.omitted
                && p.kind == replacement.kind
                && matches!(p.kind, Element::Action | Element::Dialogue)
        }) {
            return Err(Error::Invalid(
                "Keep the original Action or Dialogue paragraph type.".into(),
            ));
        }
        // Edit in place so annotations, formatting, revision marks and the ID survive.
        let text =
            scrupulous_switcher::typography::smart_apostrophes(&replacement.text, smart_quotes);
        document.edit_text(paragraph, text.into_owned())?;
        *selected = paragraph;
        return Ok(());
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

    fn repaired_scene(source: &str) -> Vec<Paragraph> {
        let document = Document::default();
        let repaired = format_generated_scene(&document, source, true, None).unwrap();
        let result = parse_as(&repaired, true, SceneDraftFormat::Scruple).unwrap();
        assert!(
            format_generated_scene(&document, &repaired, true, None).is_none(),
            "{repaired}"
        );
        result
    }

    #[test]
    fn recovers_fenced_arrays_and_compact_speeches_without_a_header() {
        let source = r#"```json
[
  {
    "type": "scene_heading",
    "text": "int. café — night",
    "scene_number": 12
  },
  {"Action":"A clock ticks."},
  {"speaker":"élise","parenthetical":"softly","dialogue":"The key says \"{A}\"."},
  {"kind":"character","text":"Ben: (to Élise) Home."},
]
```"#;
        let paragraphs = repaired_scene(source);
        assert_eq!(paragraphs[0].scene_number.as_deref(), Some("12"));
        let items: Vec<_> = paragraphs
            .iter()
            .map(|p| (p.kind, p.text.as_str()))
            .collect();
        assert_eq!(
            items,
            [
                (Element::SceneHeading, "INT. CAFÉ - NIGHT"),
                (Element::Action, "A clock ticks."),
                (Element::Character, "ÉLISE"),
                (Element::Parenthetical, "(softly)"),
                (Element::Dialogue, "The key says \"{A}\"."),
                (Element::Character, "BEN"),
                (Element::Parenthetical, "(to Élise)"),
                (Element::Dialogue, "Home."),
            ]
        );
    }

    #[test]
    fn repairs_mixed_record_boundaries_and_repeated_headers() {
        let source = r#"{"format":"Scruple","version":"1","title_page":{"title":"No"},"kind":"SceneHeading","text":"INT. LAB - DAY"}
{"kind":"Action","text":"A beep."
{"format":"Scruple","version":1}{"kind":"CHARACTER","text":"Mara:"}
{"kind":"dialog","text":"MARA: (quietly) Wait."}"#;
        let p = repaired_scene(source);
        assert_eq!(p.len(), 5);
        assert_eq!(p[1].text, "A beep.");
        assert_eq!(p[2].text, "MARA");
        assert_eq!(p[3].text, "(quietly)");
        assert_eq!(p[4].text, "Wait.");
    }

    #[test]
    fn repairs_unescaped_quotes_and_packed_speaker_turns() {
        let source = r#"{"kind":"SceneHeading","text":"EXT. BAR - NIGHT"}
{"kind":"Action","text":"The sign reads "OPEN"."}
{"kind":"Dialogue","text":"JON: (softly) Home?\nMARA: Not yet."}"#;
        let p = repaired_scene(source);
        assert_eq!(p[1].text, r#"The sign reads "OPEN"."#);
        assert_eq!(p[2].text, "JON");
        assert_eq!(p[3].kind, Element::Parenthetical);
        assert_eq!(p[4].text, "Home?");
        assert_eq!(p[5].text, "MARA");
        assert_eq!(p[6].text, "Not yet.");
    }

    #[test]
    fn preserves_short_dialogue_shouts_and_colons_in_spoken_lines() {
        for line in [
            "Home.",
            "MARA",
            "EVERYBODY DOWN",
            "Fact: you're late.",
            "No.",
        ] {
            let source = v1_source([
                v1_record("SceneHeading", "EXT. STREET - DAY"),
                v1_record("Character", "JON"),
                v1_record("Dialogue", line),
            ]);
            assert!(
                format_generated_scene(&Document::default(), &source, true, None).is_none(),
                "{line}"
            );
        }
    }

    #[test]
    fn generated_recovery_never_skips_bad_records_or_accepts_other_versions() {
        for bad in [
            r#"{"format":"Scruple","version":2}"#,
            "Some commentary",
            r#"{"unknown":"lost"}"#,
            r#"{"speaker":"JON","text":"One","dialogue":"Two"}"#,
            r#"{"kind":"Section","text":"Act II"}"#,
        ] {
            let source = format!(
                "{}\n{bad}\n{}",
                v1_record("SceneHeading", "INT. LAB - DAY"),
                v1_record("Action", "A beep.")
            );
            assert!(
                format_generated_scene(
                    &Document::default(),
                    &source,
                    true,
                    Some(SceneDraftFormat::Scruple)
                )
                .is_none(),
                "{bad}"
            );
        }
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
