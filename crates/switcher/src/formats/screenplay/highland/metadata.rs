//! Highland settings and character records shared by import and export.
use crate::fountain;
use scrupulous_studio_doc::{Document, Element, Gender, HeaderFooterSettings, character_name};
use serde_json::{Map, Value, json};
use std::collections::{BTreeMap, HashMap};

const HIGHLAND_2: &str = "com.quoteunquoteapps.highland2";

fn settings(info: &Value) -> Option<(&str, &Map<String, Value>)> {
    let info = info.as_object()?;
    if let Some(settings) = info.get(HIGHLAND_2).and_then(Value::as_object) {
        return Some((HIGHLAND_2, settings));
    }
    info.iter()
        .filter(|(key, _)| key.starts_with("com.quoteunquoteapps.highland"))
        .filter_map(|(key, value)| Some((key.as_str(), value.as_object()?)))
        .next()
}

pub(super) fn native_cursor(info: Option<&Value>) -> Option<usize> {
    let (_, settings) = settings(info?)?;
    settings.get("cursorPosition")?.as_u64()?.try_into().ok()
}

pub(super) fn template_name(info: Option<&Value>) -> Option<&str> {
    let (_, settings) = settings(info?)?;
    settings.get("templateName")?.as_str()
}

pub(super) fn set_native_cursor(info: &mut Value, offset: Option<usize>) {
    let Some((namespace, _)) = settings(info) else {
        return;
    };
    let namespace = namespace.to_owned();
    if let Some(native) = info.get_mut(namespace).and_then(Value::as_object_mut) {
        if let Some(offset) = offset {
            native.insert("cursorPosition".into(), json!(offset));
        } else {
            native.remove("cursorPosition");
        }
    }
}

fn is_multicam(doc: &Document) -> bool {
    doc.element_definitions
        .iter()
        .any(|definition| definition.name == "New Act")
        && doc
            .element_definitions
            .iter()
            .any(|definition| definition.kind() == Element::Action && definition.uppercase)
}

pub(super) fn apply(doc: &mut Document, info: Option<&Value>, characters: Option<&Value>) {
    if template_name(info).is_some_and(|template| template.eq_ignore_ascii_case("Multi-Cam")) {
        let template = Document::new_multi_cam_sitcom();
        doc.element_definitions = template.element_definitions;
        doc.writer_preferences = template.writer_preferences;
        doc.page_goal = template.page_goal;
    }

    for record in characters.and_then(Value::as_array).into_iter().flatten() {
        let Some(name) = record
            .get("name")
            .and_then(Value::as_str)
            .map(character_name)
        else {
            continue;
        };
        if name.is_empty() || name.len() > 512 * 1024 || name.contains(['\n', '\r', '\0']) {
            continue;
        }
        let gender = record_gender(record);
        if gender != Gender::Unspecified {
            doc.character_genders.insert(name, gender);
        }
    }
}

fn record_gender(record: &Value) -> Gender {
    let is_true = |field| record.get(field).and_then(Value::as_bool).unwrap_or(false);
    match (is_true("male"), is_true("female"), is_true("unspecified")) {
        (true, false, false) => Gender::Men,
        (false, true, false) => Gender::Women,
        _ => Gender::Unspecified,
    }
}

pub(super) fn write_info(
    doc: &Document,
    baseline: Option<&Document>,
    original: Option<&Value>,
    unchanged_text: bool,
) -> Value {
    let previous = original.and_then(settings);
    let empty = Map::new();
    let (namespace, old_settings) = previous.unwrap_or((HIGHLAND_2, &empty));
    let multicam = is_multicam(doc);
    let original_template = old_settings.get("templateName").and_then(Value::as_str);
    let template = if baseline.is_some_and(|baseline| {
        is_multicam(baseline) == multicam && baseline.element_definitions == doc.element_definitions
    }) && let Some(template) = original_template
    {
        template
    } else if multicam {
        "Multi-Cam"
    } else {
        "Screenplay"
    };
    // Keep unknown Highland options when the screenplay changes. Editor positions
    // point into the old text, but print, navigator, and future-version settings
    // remain useful and are safe to pass through.
    let mut info = original.cloned().unwrap_or_else(|| json!({}));
    let mut native = old_settings.clone();
    if !unchanged_text {
        for key in [
            "cursorPosition",
            "lastScrollPosition",
            "selection",
            "selectionStart",
            "selectionEnd",
            "selectedTextRange",
        ] {
            native.remove(key);
        }
    }
    native.insert("templateName".into(), json!(template));
    info[namespace] = Value::Object(native);
    info["version"] = json!(2);
    info["type"] = json!(super::TextKind::Fountain.identifier());
    info["transient"] = json!(false);
    info
}

pub(super) fn write_characters(doc: &Document, previous: Option<&Value>) -> Value {
    let originals: HashMap<_, _> = previous
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|record| {
            Some((
                character_name(record.get("name")?.as_str()?),
                record.as_object()?,
            ))
        })
        .collect();
    let mut characters: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();
    let mut speaker = None;
    for p in &doc.paragraphs {
        match p.kind {
            Element::Character => {
                let name = character_name(&fountain::plain_text(&p.text));
                speaker = (!name.is_empty()).then_some(name);
                if let Some(name) = &speaker {
                    let order = characters.len();
                    characters.entry(name.clone()).or_insert((order, 0, 0));
                }
            }
            Element::Dialogue | Element::Lyrics => {
                if let Some(counts) = speaker.as_ref().and_then(|name| characters.get_mut(name)) {
                    counts.1 += p.text.lines().count();
                    counts.2 += fountain::plain_text(&p.text).split_whitespace().count();
                }
            }
            Element::Parenthetical => {}
            _ => speaker = None,
        }
    }

    let mut records: Vec<_> = characters.into_iter().collect();
    records.sort_by_key(|(_, (order, _, _))| *order);
    Value::Array(
        records
            .into_iter()
            .map(|(name, (order, lines, words))| {
                let gender = doc
                    .character_genders
                    .get(&name)
                    .copied()
                    .unwrap_or_default();
                let mut record = originals
                    .get(&name)
                    .map_or_else(Map::new, |record| (*record).clone());
                record.extend([
                    ("name".into(), json!(name)),
                    ("male".into(), json!(gender == Gender::Men)),
                    ("female".into(), json!(gender == Gender::Women)),
                    ("unspecified".into(), json!(gender == Gender::Unspecified)),
                    ("order".into(), json!(order)),
                    ("numberOfLines".into(), json!(lines)),
                    ("wordCount".into(), json!(words)),
                ]);
                Value::Object(record)
            })
            .collect(),
    )
}

pub(crate) fn apply_directive(settings: &mut HeaderFooterSettings, line: &str) -> bool {
    let Some((name, value)) = line
        .trim()
        .strip_prefix("{{")
        .and_then(|line| line.strip_suffix("}}"))
        .and_then(|line| line.split_once(':'))
    else {
        return false;
    };
    let value = value.trim();
    match name.trim().to_ascii_uppercase().as_str() {
        "PAGENUMBER" => {
            let Ok(page) = value.parse::<u32>() else {
                return false;
            };
            if page == 0 {
                return false;
            }
            settings.starting_page = page;
        }
        "HEADER" | "FOOTER" => {
            let header = name.trim().eq_ignore_ascii_case("header");
            let disabled = value.eq_ignore_ascii_case("%none");
            let template = if disabled {
                String::new()
            } else {
                let mut columns = value.split('|').map(str::trim);
                let first = columns.next().unwrap_or_default();
                let (left, center, right) = match (columns.next(), columns.next()) {
                    (None, _) if header => ("", "", first),
                    (None, _) => ("", first, ""),
                    (Some(right), None) => (first, "", right),
                    (Some(center), Some(right)) => (first, center, right),
                };
                format!("{left}\t{center}\t{right}")
            };
            let template = template
                .replace("%pp", "{{Pages}}")
                .replace("%p", "{{Page}}")
                .replace("%#", "{{Section}}");
            if header {
                settings.show_header = !disabled;
                settings.header = template;
                settings.header_first_page = true;
            } else {
                settings.show_footer = !disabled;
                settings.footer = template;
            }
        }
        _ => return false,
    }
    true
}

pub(crate) fn write_directives(doc: &Document, out: &mut String) {
    use std::fmt::Write as _;
    let settings = &doc.header_footer;
    let defaults = HeaderFooterSettings::default();
    for (name, enabled, text, default_enabled, default_text) in [
        (
            "HEADER",
            settings.show_header,
            &settings.header,
            defaults.show_header,
            &defaults.header,
        ),
        (
            "FOOTER",
            settings.show_footer,
            &settings.footer,
            defaults.show_footer,
            &defaults.footer,
        ),
    ] {
        if enabled == default_enabled && text == default_text {
            continue;
        }
        if !enabled || text.trim().is_empty() {
            let _ = writeln!(out, "{{{{{name}: %none}}}}");
            continue;
        }
        let columns: Vec<_> = text.split('\t').collect();
        let (left, center, right) = match columns.as_slice() {
            [single] if single.contains("{{Page") => ("", "", *single),
            [single] => (*single, "", ""),
            [left, second] if second.contains("{{Page") => (*left, "", *second),
            [left, center] => (*left, *center, ""),
            [left, center, right] => (*left, *center, *right),
            [left, rest @ ..] => (*left, rest[rest.len() / 2], rest[rest.len() - 1]),
            [] => ("", "", ""),
        };
        let value = format!("{left} | {center} | {right}")
            .replace("{{Pages}}", "%pp")
            .replace("{{Section}}", "%#")
            .replace("{{Page}}", "%p")
            .replace("{{Page #}}", "%p")
            .replace("{{Label}}", "%p")
            .replace("{{Title}}", &doc.title_page.title)
            .replace("{{Author}}", &doc.title_page.author)
            .replace("{{Date}}", &doc.title_page.draft_date)
            .replace("{{Collated Revisions}}", "")
            .replace("{{Active Revision}}", "")
            .replace("{{Recipient}}", "")
            .replace(['\r', '\n'], " ");
        let _ = writeln!(out, "{{{{{name}: {value}}}}}");
    }
    if settings.starting_page != 1 {
        let _ = writeln!(out, "{{{{PAGENUMBER: {}}}}}", settings.starting_page);
    }
    if !out.ends_with("\n\n") && !out.is_empty() {
        out.push('\n');
    }
}
