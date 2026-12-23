//! Scruple is a line-oriented screenplay interchange format for language models.
//! Each non-empty line is one JSON object, so element identity never depends on
//! Fountain's blank lines, indentation, or dialogue layout.

use crate::{Document, Error, Result};
use scrupulous_studio_doc::{Element, MAX_FILE_BYTES, MAX_PARAGRAPHS, Paragraph, TextStyle};
use serde::{Deserialize, Serialize};

const FORMAT_NAME: &str = "Scruple";
const FORMAT_VERSION: u32 = 1;
pub const HEADER: &str = r#"{"format":"Scruple","version":1}"#;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    format: String,
    version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title_page: Option<TitlePage>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct TitlePage {
    #[serde(skip_serializing_if = "String::is_empty")]
    title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    credit: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    author: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    source: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    contact: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    draft_date: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    kind: Element,
    text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    scene_number: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    synopsis: String,
    #[serde(default, skip_serializing_if = "is_false")]
    omitted: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    dual: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    style: Option<TextStyle>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Identifies Scruple JSON Lines and text-version headers so unsupported
/// versions reach the Scruple reader and receive a version error.
pub fn looks_like(source: &str) -> bool {
    let first = unfence(source)
        .trim_start_matches('\u{feff}')
        .lines()
        .find(|line| !line.trim().is_empty())
        .map_or("", str::trim);
    text_version(first).is_some()
        || serde_json::from_str::<serde_json::Value>(first)
            .ok()
            .is_some_and(|header| {
                header.get("format").and_then(serde_json::Value::as_str) == Some(FORMAT_NAME)
            })
}

fn text_version(line: &str) -> Option<&str> {
    let version = line.strip_prefix("Scruple ")?;
    (!version.is_empty() && version.bytes().all(|byte| byte.is_ascii_digit())).then_some(version)
}

fn unfence(source: &str) -> &str {
    let source = source.trim_start_matches('\u{feff}');
    let Some((opening, rest)) = source.trim_start().split_once('\n') else {
        return source;
    };
    let Some(language) = opening.trim().strip_prefix("```").map(str::trim) else {
        return source;
    };
    if ["", "scruple", "scrupule", "jsonl", "json"]
        .iter()
        .any(|tag| language.eq_ignore_ascii_case(tag))
        && let Some((body, closing)) = rest.trim_end().rsplit_once('\n')
        && closing.trim() == "```"
    {
        return body.strip_suffix('\r').unwrap_or(body);
    }
    source
}

/// Read a Scruple v1 JSON Lines screenplay, including a fenced model reply.
pub fn read(source: &str) -> Result<Document> {
    if source.len() > MAX_FILE_BYTES {
        return Err(Error::Invalid("Scruple input exceeds 16 MiB".into()));
    }

    let source = unfence(source).trim_start_matches('\u{feff}');
    let mut lines = source
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty());
    let (header_line_number, header_line) = lines
        .next()
        .ok_or_else(|| Error::Invalid("Scruple input is empty".into()))?;
    if let Some(version) = text_version(header_line.trim()) {
        return Err(Error::Invalid(format!(
            "Unsupported Scruple text version {version}; only JSON Lines version {FORMAT_VERSION} is supported"
        )));
    }
    let header: Header = serde_json::from_str(header_line).map_err(|error| {
        Error::Invalid(format!(
            "Invalid Scruple header on line {}: {error}",
            header_line_number + 1
        ))
    })?;
    if header.format != FORMAT_NAME {
        return Err(Error::Invalid(format!(
            "Expected a {FORMAT_NAME} header, found {:?}",
            header.format
        )));
    }
    if header.version != FORMAT_VERSION {
        return Err(Error::Invalid(format!(
            "Unsupported Scruple version {}; only version {FORMAT_VERSION} is supported",
            header.version
        )));
    }

    let mut document = Document::default();
    if let Some(title_page) = header.title_page {
        document.title_page.title = title_page.title;
        document.title_page.credit = title_page.credit;
        document.title_page.author = title_page.author;
        document.title_page.source = title_page.source;
        document.title_page.contact = title_page.contact;
        document.title_page.draft_date = title_page.draft_date;
        document.include_title_page = true;
    } else {
        document.include_title_page = false;
    }

    document.paragraphs.clear();
    for (line_number, line) in lines {
        if document.paragraphs.len() >= MAX_PARAGRAPHS {
            return Err(Error::Invalid(format!(
                "Scruple input exceeds {MAX_PARAGRAPHS} screenplay elements"
            )));
        }
        let record: Record = serde_json::from_str(line).map_err(|error| {
            Error::Invalid(format!(
                "Invalid Scruple record on line {}: {error}",
                line_number + 1
            ))
        })?;
        let id = document.paragraphs.len() as u64 + 1;
        let mut paragraph = Paragraph::new(id, record.kind, record.text);
        paragraph.scene_number = record.scene_number;
        paragraph.synopsis = record.synopsis;
        paragraph.omitted = record.omitted;
        paragraph.dual = record.dual;
        if let Some(style) = record.style {
            paragraph.style = style;
        }
        document.paragraphs.push(paragraph);
    }
    document.next_id = document.paragraphs.len() as u64 + 1;
    document.validate()?;
    Ok(document)
}

/// Write a Scruple v1 JSON Lines screenplay.
pub fn write(document: &Document) -> Result<String> {
    let title_page = document.include_title_page.then(|| {
        let page = &document.title_page;
        TitlePage {
            title: page.title.clone(),
            credit: page.credit.clone(),
            author: page.author.clone(),
            source: page.source.clone(),
            contact: page.contact.clone(),
            draft_date: page.draft_date.clone(),
        }
    });
    let header = Header {
        format: FORMAT_NAME.into(),
        version: FORMAT_VERSION,
        title_page,
    };
    let mut output = serde_json::to_string(&header)?;
    for paragraph in &document.paragraphs {
        let default_style = Paragraph::new(1, paragraph.kind, "").style;
        let record = Record {
            kind: paragraph.kind,
            text: paragraph.text.clone(),
            scene_number: paragraph.scene_number.clone(),
            synopsis: paragraph.synopsis.clone(),
            omitted: paragraph.omitted,
            dual: paragraph.dual,
            style: (paragraph.style != default_style).then_some(paragraph.style),
        };
        output.push('\n');
        output.push_str(&serde_json::to_string(&record)?);
        if output.len() > MAX_FILE_BYTES {
            return Err(Error::Invalid("Scruple output exceeds 16 MiB".into()));
        }
    }
    output.push('\n');
    Ok(output)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_element_and_v1_metadata() {
        let mut original = Document {
            paragraphs: Vec::new(),
            include_title_page: false,
            ..Document::default()
        };
        original.include_title_page = true;
        original.title_page.title = "The \"Signal\"".into();
        original.title_page.author = "Maya 雪".into();
        original.title_page.contact = "Line 1\nLine 2".into();
        for kind in Element::EDITABLE {
            original.paragraphs.push(Paragraph::new(
                original.paragraphs.len() as u64 + 1,
                kind,
                format!("{kind:?} — 雪"),
            ));
        }
        original.paragraphs[0].scene_number = Some("41A".into());
        original.paragraphs[0].synopsis = "The signal drops.".into();
        original.paragraphs[1].omitted = true;
        original.paragraphs[2].dual = true;
        original.paragraphs[3].style.underline = true;
        original.next_id = original.paragraphs.len() as u64 + 1;
        original.validate().unwrap();

        let encoded = write(&original).unwrap();
        assert!(encoded.starts_with(
            r#"{"format":"Scruple","version":1,"title_page":{"title":"The \"Signal\"""#
        ));
        assert_eq!(encoded.lines().count(), original.paragraphs.len() + 1);

        let decoded = read(&encoded).unwrap();
        assert_eq!(decoded.paragraphs, original.paragraphs);
        assert_eq!(decoded.title_page, original.title_page);
        assert_eq!(write(&decoded).unwrap(), encoded);
    }

    #[test]
    fn recognizes_scruple_versions_but_reads_only_v1_jsonl() {
        let v1 = concat!(
            r#"{"format":"Scruple","version":1}"#,
            "\n",
            r#"{"kind":"SceneHeading","text":"INT. STATION - NIGHT"}"#,
            "\n",
            r#"{"kind":"Action","text":"Rain taps the glass."}"#,
        );
        assert!(looks_like(v1));
        assert!(looks_like(&format!("```scruple\n{v1}\n```")));
        assert_eq!(read(v1).unwrap().paragraphs.len(), 2);

        for unsupported in [
            r#"{"format":"Scruple","version":2}"#,
            "Scruple 3\nAction: Rain taps the glass.",
        ] {
            assert!(looks_like(unsupported));
            let error = read(unsupported).unwrap_err().to_string();
            assert!(error.contains("version 1"));
        }
    }
}
