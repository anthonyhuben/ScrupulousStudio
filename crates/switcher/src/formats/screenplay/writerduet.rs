//! WriterDuet / WriterSolo (.wdz) import and export adapter.
//!
//! WriterDuet does not publish a file-format specification. This adapter follows the
//! reverse-engineered operation-log layout used by OpenDraft: a ZIP archive containing
//! `script.json`, with ordered branches of set/update operations and line text stored as
//! operational-transform insertions. The reader also accepts already-materialized snapshots.
//!
//! The format details below are necessarily best-effort. This adapter reads and writes the
//! main script and title-page branches; it does not claim to preserve WriterDuet collaboration
//! history, comments, revision colors, dual-dialogue pairing, or production scene numbers.
use crate::{Error, Result, zip};
use scrupulous_studio_doc::{
    Document, Element, MAX_FILE_BYTES, Paragraph, TextStyle, TextStyleRange,
};
use serde_json::{Map, Value, json};

const MAIN_BRANCH: &str = "-";
const TITLE_BRANCH: &str = "titlePage";
const MARK_OPEN: [(&str, char); 3] = [
    ("bold", '\u{1}'),
    ("italic", '\u{3}'),
    ("underline", '\u{5}'),
];
const MARK_CLOSE: [(&str, char); 3] = [
    ("bold", '\u{2}'),
    ("italic", '\u{4}'),
    ("underline", '\u{6}'),
];

fn object(value: &Value) -> Option<&Map<String, Value>> {
    value.as_object()
}

/// Read a WriterDuet archive containing `script.json`.
pub fn read(bytes: &[u8]) -> Result<Document> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid("WriterDuet file exceeds 16 MiB".into()));
    }
    if !bytes.starts_with(b"PK\x03\x04") {
        return Err(Error::Invalid("Not a WriterDuet .wdz ZIP archive".into()));
    }
    let paths = zip::list_entry_paths(bytes)?;
    let script_path = paths
        .iter()
        .find(|path| path.eq_ignore_ascii_case("script.json"))
        .or_else(|| {
            paths
                .iter()
                .find(|path| path.to_ascii_lowercase().ends_with("/script.json"))
        })
        .cloned()
        .ok_or_else(|| {
            Error::Invalid(format!(
                "Not a WriterDuet script: archive has no script.json (entries: {}).",
                paths
                    .iter()
                    .take(12)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        })?;
    let entries = zip::unpack_selected(bytes, MAX_FILE_BYTES, MAX_FILE_BYTES, |path| {
        path.eq_ignore_ascii_case(&script_path)
    })?;
    let script = entries
        .iter()
        .find(|entry| entry.path.eq_ignore_ascii_case(&script_path))
        .ok_or_else(|| Error::Invalid("WriterDuet script.json could not be read".into()))?;
    let parsed: Value = serde_json::from_slice(&script.data).map_err(|error| {
        Error::Invalid(format!(
            "Not a valid WriterDuet file: script.json is not readable JSON ({error})."
        ))
    })?;
    read_json(&parsed)
}

/// Parse the JSON payload, including either the operation-log or snapshot shape.
pub fn read_json(parsed: &Value) -> Result<Document> {
    let root = object(parsed).ok_or_else(|| {
        Error::Invalid("Not a valid WriterDuet file: script.json is not an object".into())
    })?;
    let mut script_lines: Option<Map<String, Value>> = None;
    let mut title_lines: Option<Map<String, Value>> = None;

    // Modern files keep operation branches under `b`; older exports can instead contain a
    // materialized `data` snapshot, which is already a map of lines and needs no replay.
    if let Some(branches) = root.get("b").and_then(object) {
        if let Some(main) = branches.get(MAIN_BRANCH) {
            script_lines = lines_of(&replay_branch(main)).cloned();
        } else {
            for (name, branch) in branches {
                if name == TITLE_BRANCH || branch_is_removed(branch) {
                    continue;
                }
                if object(branch).is_some_and(|branch| branch.contains_key("h")) {
                    script_lines = lines_of(&replay_branch(branch)).cloned();
                    if script_lines.is_some() {
                        break;
                    }
                }
            }
        }
        if let Some(title) = branches.get(TITLE_BRANCH) {
            title_lines = lines_of(&replay_branch(title)).cloned();
        }
    } else if let Some(snapshot) = root.get("data").and_then(object) {
        script_lines = Some(snapshot.clone());
    }

    let script_lines = script_lines.ok_or_else(|| {
        Error::Invalid(
            "Not a valid WriterDuet file: script.json has no script in it. Export the script from WriterDuet as Final Draft (.fdx) or Fountain and import that instead.".into(),
        )
    })?;

    let mut document = Document::default();
    document.paragraphs.clear();
    if let Some(lines) = title_lines.filter(|lines| !lines.is_empty()) {
        apply_title_page(&mut document, ordered_lines(&lines));
        document.include_title_page = true;
    }

    let mut pending_page_break = false;
    for line in ordered_lines(&script_lines) {
        let raw_type = line.get("type").and_then(Value::as_str).unwrap_or("Action");
        let Some(kind) = line_element(raw_type) else {
            if raw_type.trim().eq_ignore_ascii_case("image") {
                continue;
            }
            // Unknown WriterDuet elements are kept as editable action text.
            pending_page_break |= truthy(line.get("pb"));
            let (text, _) = styled_text(&line_text(line), TextStyle::default());
            let text = clean_text(&text);
            if pending_page_break && !text.trim().is_empty() {
                push_paragraph(&mut document, Element::PageBreak, String::new())?;
                pending_page_break = false;
            }
            if !text.is_empty() {
                push_paragraph(&mut document, Element::Action, text)?;
            }
            continue;
        };

        pending_page_break |= truthy(line.get("pb"));
        if kind == Element::PageBreak {
            pending_page_break = true;
            continue;
        }
        if pending_page_break && !matches!(kind, Element::Section | Element::Synopsis) {
            push_paragraph(&mut document, Element::PageBreak, String::new())?;
            pending_page_break = false;
        }

        let mut paragraph = Paragraph::new(0, kind, "");
        let (text, ranges) = styled_text(&line_text(line), paragraph.style);
        if kind == Element::Section && text.trim().is_empty() {
            continue;
        }
        paragraph.id = document.allocate_id()?;
        paragraph.text = text;
        if let [range] = ranges.as_slice()
            && range.start == 0
            && range.end == paragraph.text.chars().count()
        {
            paragraph.style = range.style;
            paragraph.style_override = true;
        } else {
            paragraph.style_ranges = ranges;
        }
        document.paragraphs.push(paragraph);
    }

    if document.paragraphs.is_empty() {
        push_paragraph(&mut document, Element::Action, String::new())?;
    }
    document.validate()?;
    Ok(document)
}

fn branch_is_removed(branch: &Value) -> bool {
    object(branch)
        .and_then(|branch| branch.get("details"))
        .and_then(object)
        .is_some_and(|details| {
            truthy(details.get("removed"))
                || details
                    .get("branchType")
                    .and_then(Value::as_str)
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("empty"))
        })
}

fn lines_of(state: &Value) -> Option<&Map<String, Value>> {
    object(state)?.get("data").and_then(object)
}

fn ordered_lines(lines: &Map<String, Value>) -> Vec<&Value> {
    let mut entries: Vec<_> = lines.iter().collect();
    entries.sort_by(|left, right| left.0.cmp(right.0));
    entries
        .into_iter()
        .filter_map(|(_, line)| {
            let fields = object(line)?;
            if truthy(fields.get("removed")) || truthy(fields.get("deleted")) {
                None
            } else {
                Some(line)
            }
        })
        .collect()
}

fn replay_branch(branch: &Value) -> Value {
    let mut state = Value::Object(Map::new());
    let Some(log) = object(branch)
        .and_then(|branch| branch.get("h"))
        .and_then(object)
    else {
        return branch.clone();
    };
    let mut operations: Vec<_> = log.iter().collect();
    operations.sort_by(|left, right| left.0.cmp(right.0));
    for (_, operation) in operations {
        let Some(operation) = object(operation) else {
            continue;
        };
        let value = operation.get("v").map(decode_value).unwrap_or(Value::Null);
        let path = operation
            .get("l")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim_matches('/')
            .split('/')
            .filter(|part| !part.is_empty())
            .map(str::to_owned)
            .collect::<Vec<_>>();
        match operation.get("a").and_then(Value::as_str) {
            Some("s") => set_path(&mut state, &path, value),
            Some("u") => merge_path(&mut state, &path, value),
            _ => set_path(&mut state, &path, value),
        }
    }
    state
}

fn decode_value(value: &Value) -> Value {
    let Some(text) = value.as_str() else {
        return value.clone();
    };
    serde_json::from_str(text).unwrap_or_else(|_| Value::String(text.to_owned()))
}

fn set_path(target: &mut Value, path: &[String], value: Value) {
    let Some((head, rest)) = path.split_first() else {
        *target = value;
        return;
    };
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }
    let Some(map) = target.as_object_mut() else {
        return;
    };
    if rest.is_empty() {
        if value.is_null() {
            map.remove(head);
        } else {
            map.insert(head.clone(), value);
        }
    } else {
        set_path(
            map.entry(head.clone())
                .or_insert_with(|| Value::Object(Map::new())),
            rest,
            value,
        );
    }
}

fn merge_path(target: &mut Value, path: &[String], value: Value) {
    let Some((head, rest)) = path.split_first() else {
        if let (Some(target), Some(value)) = (target.as_object_mut(), value.as_object()) {
            for (key, child) in value {
                if child.is_null() {
                    target.remove(key);
                } else {
                    target.insert(key.clone(), child.clone());
                }
            }
        }
        return;
    };
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }
    let Some(map) = target.as_object_mut() else {
        return;
    };
    let child = map
        .entry(head.clone())
        .or_insert_with(|| Value::Object(Map::new()));
    if rest.is_empty() {
        if let (Some(target), Some(value)) = (child.as_object_mut(), value.as_object()) {
            for (key, child_value) in value {
                if child_value.is_null() {
                    target.remove(key);
                } else {
                    target.insert(key.clone(), child_value.clone());
                }
            }
        } else {
            *child = value;
        }
    } else {
        merge_path(child, rest, value);
    }
}

fn line_element(raw_type: &str) -> Option<Element> {
    Some(match raw_type.trim().to_ascii_lowercase().as_str() {
        "slugline" | "scene heading" | "sceneheading" => Element::SceneHeading,
        "action" => Element::Action,
        "character" | "editdialogname" => Element::Character,
        "dialogue" | "dialog" | "editdialogcontent" => Element::Dialogue,
        "parenthetical" | "editdialogparen" => Element::Parenthetical,
        "transition" => Element::Transition,
        "shot" => Element::Shot,
        "text" | "general" => Element::General,
        "centered" | "centre" => Element::Centered,
        "lyrics" | "lyric" => Element::Lyrics,
        "note" | "notes" | "synopsis" => Element::Synopsis,
        "outline" | "sequence" | "act" | "new act" | "endact" | "end of act" => Element::Section,
        "pagebreak" | "page break" => Element::PageBreak,
        _ => return None,
    })
}

fn truthy(value: Option<&Value>) -> bool {
    value.is_some_and(|value| match value {
        Value::Bool(value) => *value,
        Value::Number(value) => value.as_i64().is_some_and(|number| number != 0),
        Value::String(value) => !value.is_empty(),
        _ => false,
    })
}

fn line_text(line: &Value) -> String {
    if let Some(text) = object(line)
        .and_then(|line| line.get("text"))
        .and_then(Value::as_str)
    {
        return text.to_owned();
    }
    let Some(line) = object(line) else {
        return String::new();
    };
    let mut changes = Vec::<(f64, &Vec<Value>)>::new();
    for field_name in ["content", ".c"] {
        let Some(field) = line.get(field_name).and_then(object) else {
            continue;
        };
        for change in field.values() {
            let Some(change) = change.as_array() else {
                continue;
            };
            let time = change.get(2).and_then(Value::as_f64).unwrap_or(0.0);
            changes.push((time, change));
        }
    }
    changes.sort_by(|left, right| left.0.total_cmp(&right.0));

    let mut text = String::new();
    for (_, change) in changes {
        let Some(operations) = change.get(1).and_then(Value::as_array) else {
            continue;
        };
        for operation in operations {
            let Some(operation) = operation.as_array() else {
                continue;
            };
            let Some(args) = operation.get(1).and_then(Value::as_array) else {
                continue;
            };
            let position = args
                .get(2)
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .min(text.encode_utf16().count() as u64) as usize;
            match operation.first().and_then(Value::as_str) {
                Some("i") => {
                    if let Some(inserted) = args.get(3).and_then(Value::as_str) {
                        let byte_at = byte_offset_for_utf16(&text, position);
                        text.insert_str(byte_at, inserted);
                    }
                }
                Some("d") => {
                    let length = args.get(3).and_then(Value::as_u64).unwrap_or(0) as usize;
                    let start = byte_offset_for_utf16(&text, position);
                    let end = byte_offset_for_utf16(&text, position.saturating_add(length));
                    text.replace_range(start..end, "");
                }
                _ => {}
            }
        }
    }
    text
}

fn byte_offset_for_utf16(text: &str, offset: usize) -> usize {
    let mut utf16 = 0;
    for (byte, ch) in text.char_indices() {
        if utf16 >= offset {
            return byte;
        }
        utf16 += ch.len_utf16();
        if utf16 >= offset {
            return byte + ch.len_utf8();
        }
    }
    text.len()
}

fn clean_text(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\t', "    ")
        .replace('\n', " ")
}

fn styled_text(source: &str, base: TextStyle) -> (String, Vec<TextStyleRange>) {
    let mut output = String::new();
    let mut active = [false; 3];
    let mut offset = 0;
    let mut ranges = Vec::new();
    for ch in source.chars() {
        if let Some(index) = MARK_OPEN.iter().position(|(_, marker)| *marker == ch) {
            active[index] = true;
            continue;
        }
        if let Some(index) = MARK_CLOSE.iter().position(|(_, marker)| *marker == ch) {
            active[index] = false;
            continue;
        }
        if ch.is_control() && !matches!(ch, '\n' | '\r' | '\t') {
            continue;
        }
        let ch = match ch {
            '\r' | '\n' => ' ',
            '\t' => ' ',
            other => other,
        };
        output.push(ch);
        let style = TextStyle {
            bold: base.bold || active[0],
            italic: active[1],
            underline: active[2],
            ..base
        };
        if style != base {
            TextStyleRange::push(&mut ranges, offset, offset + 1, style);
        }
        offset += 1;
    }
    (output, ranges)
}

fn push_paragraph(document: &mut Document, kind: Element, text: String) -> Result<()> {
    let id = document.allocate_id()?;
    document.paragraphs.push(Paragraph::new(id, kind, text));
    Ok(())
}

fn apply_title_page(document: &mut Document, lines: Vec<&Value>) {
    let entries: Vec<_> = lines
        .into_iter()
        .filter_map(|line| {
            let kind = object(line)?
                .get("type")
                .and_then(Value::as_str)
                .unwrap_or("");
            let (text, _) = styled_text(&line_text(line), TextStyle::default());
            let text = text.trim().to_owned();
            (!text.is_empty()).then_some((kind.to_ascii_lowercase(), text))
        })
        .collect();
    if entries.is_empty() {
        return;
    }

    let title = entries
        .iter()
        .position(|(kind, _)| kind == "title")
        .or_else(|| entries.iter().position(|(_, text)| !text.is_empty()))
        .unwrap_or(0);
    document.title_page.title = entries[title].1.clone();

    let mut free_lines = Vec::new();
    for (index, (kind, text)) in entries.iter().enumerate() {
        if index == title {
            continue;
        }
        match kind.as_str() {
            "credit" | "byline" => document.title_page.credit = text.clone(),
            "author" | "writtenby" | "writer" => document.title_page.author = text.clone(),
            "source" | "basedon" => document.title_page.source = text.clone(),
            "date" | "draftdate" => document.title_page.draft_date = text.clone(),
            "contact" => free_lines.push(text.clone()),
            _ => free_lines.push(text.clone()),
        }
    }

    let mut contact = Vec::new();
    let mut index = 0;
    while index < free_lines.len() {
        let text = &free_lines[index];
        if credit_only(text) {
            document.title_page.credit = text.clone();
            if document.title_page.author.is_empty() && index + 1 < free_lines.len() {
                document.title_page.author = free_lines[index + 1].clone();
                index += 2;
            } else {
                index += 1;
            }
            continue;
        }
        if let Some((credit, author)) = credit_with_name(text) {
            document.title_page.credit = credit;
            if document.title_page.author.is_empty() {
                document.title_page.author = author;
            }
        } else if document.title_page.source.is_empty()
            && text.to_ascii_lowercase().starts_with("based on ")
        {
            document.title_page.source = text.clone();
        } else if document.title_page.draft_date.is_empty() && looks_like_date(text) {
            document.title_page.draft_date = text.clone();
        } else {
            contact.push(text.clone());
        }
        index += 1;
    }
    if !contact.is_empty() {
        document.title_page.contact = contact.join("\n");
    }
}

fn credit_only(text: &str) -> bool {
    let text = text.trim().to_ascii_lowercase();
    matches!(
        text.as_str(),
        "by" | "written by" | "screenplay by" | "story by" | "teleplay by"
    )
}

fn credit_with_name(text: &str) -> Option<(String, String)> {
    let lower = text.to_ascii_lowercase();
    for credit in [
        "written by",
        "screenplay by",
        "teleplay by",
        "story by",
        "by",
    ] {
        if lower
            .strip_prefix(credit)
            .is_some_and(|remainder| remainder.starts_with(char::is_whitespace))
            && let Some(name) = text.get(credit.len()..)
            && !name.trim().is_empty()
        {
            return Some((credit.to_owned(), name.trim().to_owned()));
        }
    }
    None
}

fn looks_like_date(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let numeric = text.chars().filter(|ch| ch.is_ascii_digit()).count() >= 4
        && text
            .chars()
            .all(|ch| ch.is_ascii_digit() || "/.- ".contains(ch));
    let month = [
        "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
    ]
    .iter()
    .any(|month| lower.contains(month));
    numeric || month
}

/// Write a small WriterDuet operation-log archive for the main screenplay and title page.
pub fn write(document: &Document) -> Result<Vec<u8>> {
    document.validate()?;
    let document = crate::project_export_emphasis(document);
    let mut script = Map::new();
    let mut title = Map::new();
    let mut pending_page_break = false;
    let mut script_index = 0usize;

    // The export writes a compact operation log rather than a snapshot because that is the
    // archive shape observed in WriterDuet files; it intentionally starts fresh history.
    for paragraph in &document.paragraphs {
        if paragraph.kind == Element::PageBreak {
            pending_page_break = true;
            continue;
        }
        let Some(kind) = line_type(paragraph.kind) else {
            continue;
        };
        let mut line = json!({
            "type": kind,
            "content": content_log(&styled_output(paragraph, document.paragraph_style(paragraph))),
        });
        if pending_page_break {
            line["pb"] = Value::Bool(true);
            pending_page_break = false;
        }
        script.insert(line_id(script_index), line);
        script_index += 1;
    }
    if script.is_empty() {
        script.insert(
            line_id(0),
            json!({"type": "Action", "content": content_log("")}),
        );
    }

    if document.include_title_page {
        let mut index = 0usize;
        if !document.title_page.title.trim().is_empty() {
            add_title_line(&mut title, &mut index, "Title", &document.title_page.title);
        }
        if !document.title_page.credit.trim().is_empty() {
            add_title_line(&mut title, &mut index, "Text", &document.title_page.credit);
        }
        if !document.title_page.author.trim().is_empty() {
            add_title_line(&mut title, &mut index, "Text", &document.title_page.author);
        }
        if !document.title_page.source.trim().is_empty() {
            add_title_line(&mut title, &mut index, "Text", &document.title_page.source);
        }
        if !document.title_page.draft_date.trim().is_empty() {
            add_title_line(
                &mut title,
                &mut index,
                "Text",
                &document.title_page.draft_date,
            );
        }
        if !document.title_page.contact.trim().is_empty() {
            add_title_line(&mut title, &mut index, "Text", &document.title_page.contact);
        }
    }

    let mut branches = Map::new();
    branches.insert(MAIN_BRANCH.into(), operation_branch(script)?);
    if !title.is_empty() {
        branches.insert(TITLE_BRANCH.into(), operation_branch(title)?);
    }
    let script_json = serde_json::to_vec(&json!({"b": branches}))
        .map_err(|error| Error::Invalid(format!("Cannot serialize WriterDuet script: {error}")))?;
    let archive = zip::pack(&[("script.json", &script_json, true)])?;
    if archive.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid("WriterDuet export exceeds 16 MiB".into()));
    }
    Ok(archive)
}

fn line_type(kind: Element) -> Option<&'static str> {
    Some(match kind {
        Element::SceneHeading => "Slugline",
        Element::Action => "Action",
        Element::Character => "EditDialogName",
        Element::Dialogue => "EditDialogContent",
        Element::Parenthetical => "EditDialogParen",
        Element::Transition => "Transition",
        Element::Shot => "Shot",
        Element::General | Element::Centered => "Text",
        Element::Lyrics => "Lyrics",
        Element::Section => "Outline",
        Element::Synopsis => "Note",
        Element::PageBreak => return None,
    })
}

fn styled_output(paragraph: &Paragraph, base: TextStyle) -> String {
    let mut output = String::new();
    let mut active = [false; 3];
    for (offset, character) in paragraph.text.chars().enumerate() {
        let style = TextStyleRange::at(&paragraph.style_ranges, offset).unwrap_or(base);
        let next = [style.bold, style.italic, style.underline];
        for (index, (_, marker)) in MARK_CLOSE.iter().enumerate().rev() {
            if active[index] && !next[index] {
                output.push(*marker);
            }
        }
        for (index, (_, marker)) in MARK_OPEN.iter().enumerate() {
            if !active[index] && next[index] {
                output.push(*marker);
            }
        }
        active = next;
        output.push(match character {
            '\r' | '\n' => ' ',
            character => character,
        });
    }
    for (index, (_, marker)) in MARK_CLOSE.iter().enumerate().rev() {
        if active[index] {
            output.push(*marker);
        }
    }
    output
}

fn content_log(text: &str) -> Value {
    if text.is_empty() {
        return json!({});
    }
    // WriterDuet stores line text as an insert operation at offset zero. A single insertion
    // keeps the exported paragraph self-contained without inventing an edit history.
    json!({
        "sc1": [0, [["i", [1, "", 0, text]]], 1]
    })
}

fn line_id(index: usize) -> String {
    format!("line-{index:08}")
}

fn operation_branch(lines: Map<String, Value>) -> Result<Value> {
    let initial = json!({"data": {}});
    let content = Value::Object(lines);
    let initial = serde_json::to_string(&initial)
        .map_err(|error| Error::Invalid(format!("Cannot serialize WriterDuet branch: {error}")))?;
    let content = serde_json::to_string(&content)
        .map_err(|error| Error::Invalid(format!("Cannot serialize WriterDuet branch: {error}")))?;
    Ok(json!({
        "h": {
            "-": {"a": "s", "l": "", "v": initial},
            "-M001": {"a": "u", "l": "data", "v": content}
        }
    }))
}

fn add_title_line(lines: &mut Map<String, Value>, index: &mut usize, kind: &str, text: &str) {
    lines.insert(
        line_id(*index),
        json!({"type": kind, "content": content_log(text)}),
    );
    *index += 1;
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn mixed_inline_styles_survive_wdz_export_and_import() {
        let mut document = Document::default();
        document.paragraphs[0].text = "**Éclat** and _*echo*_".into();

        let imported = read(&write(&document).unwrap()).unwrap();
        let reopened = read(&write(&imported).unwrap()).unwrap();
        for document in [&imported, &reopened] {
            let paragraph = &document.paragraphs[0];
            assert_eq!(paragraph.text, "Éclat and echo");
            let style = |offset| {
                TextStyleRange::at(&paragraph.style_ranges, offset)
                    .unwrap_or_else(|| document.paragraph_style(paragraph))
            };
            assert!(style(0).bold);
            assert_eq!(style(6), TextStyle::default());
            assert!(style(10).italic && style(10).underline);
        }
    }
}
