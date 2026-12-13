use super::super::content_stream::extract_literal_string;
use super::super::fonts::decode_pdf_literal;
use super::super::pdf_structure::{
    extract_ref_id, extract_stream_limited, find_root_id, find_subsequence,
};
use super::fields::{
    find_date_in_str, has_readable_title_text, is_partial_month_day_line, is_revision_stamp_line,
    sanitize_title_field,
};
use quick_xml::{Reader, XmlVersion, events::Event};
use scrupulous_studio_doc::Document;
use std::collections::BTreeMap;

const MAX_XMP_BYTES: usize = 2 * 1024 * 1024;
const MAX_XMP_NODES: usize = 100_000;
const MAX_XMP_DEPTH: usize = 64;

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct PdfDocumentInfo {
    pub info_object_number: Option<u32>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    pub creator: Option<String>,
    pub creator_tool: Option<String>,
    pub producer: Option<String>,
    pub creation_date_raw: Option<String>,
    pub creation_date_normalized: Option<String>,
    pub modification_date_raw: Option<String>,
    pub modification_date_normalized: Option<String>,
}

pub(in crate::pdf_import) fn read_pdf_document_info(
    bytes: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
) -> Option<PdfDocumentInfo> {
    let info_object_number = info_object_number(bytes, objects);
    let body = info_object_number.and_then(|id| objects.get(&id));
    let read = |key: &[u8]| {
        body.and_then(|body| extract_dict_string(body, key))
            .map(|raw| decode_pdf_info_string(&raw))
            .filter(|value| !value.trim().is_empty())
    };
    let creation_date_raw = read(b"/CreationDate");
    let modification_date_raw = read(b"/ModDate");
    let mut info = PdfDocumentInfo {
        info_object_number,
        title: read(b"/Title"),
        author: read(b"/Author"),
        subject: read(b"/Subject"),
        keywords: read(b"/Keywords"),
        creator: read(b"/Creator"),
        creator_tool: None,
        producer: read(b"/Producer"),
        creation_date_normalized: creation_date_raw.as_deref().and_then(format_pdf_date),
        modification_date_normalized: modification_date_raw.as_deref().and_then(format_pdf_date),
        creation_date_raw,
        modification_date_raw,
    };
    if let Some(xmp) = read_xmp_info(objects) {
        merge_nonempty(&mut info.title, xmp.title);
        merge_nonempty(&mut info.author, xmp.author);
        merge_nonempty(&mut info.subject, xmp.subject);
        merge_nonempty(&mut info.keywords, xmp.keywords);
        info.creator_tool = nonempty(xmp.creator_tool);
        if info.producer.is_none() {
            info.producer = nonempty(xmp.producer);
        }
    }

    let has_values = info.title.is_some()
        || info.author.is_some()
        || info.subject.is_some()
        || info.keywords.is_some()
        || info.creator.is_some()
        || info.creator_tool.is_some()
        || info.producer.is_some()
        || info.creation_date_raw.is_some()
        || info.modification_date_raw.is_some();
    has_values.then_some(info)
}

fn merge_nonempty(target: &mut Option<String>, candidate: String) {
    if target.is_none() {
        *target = nonempty(candidate);
    }
}

fn nonempty(value: String) -> Option<String> {
    (!value.trim().is_empty()).then_some(value)
}

#[derive(Default)]
struct XmpInfo {
    title: String,
    author: String,
    subject: String,
    keywords: String,
    creator_tool: String,
    producer: String,
}

#[derive(Default)]
struct XmpFrame {
    property: Option<&'static str>,
    text: String,
}

fn read_xmp_info(objects: &BTreeMap<u32, Vec<u8>>) -> Option<XmpInfo> {
    let catalog = objects.get(&find_root_id(objects)?)?;
    let metadata_id = extract_ref_id(catalog, b"/Metadata")?;
    let stream = extract_stream_limited(objects.get(&metadata_id)?, objects, MAX_XMP_BYTES)?;
    parse_xmp_info(&stream)
}

fn parse_xmp_info(bytes: &[u8]) -> Option<XmpInfo> {
    if bytes.len() > MAX_XMP_BYTES {
        return None;
    }
    let mut reader = Reader::from_reader(bytes);
    reader.config_mut().check_comments = true;
    let mut stack: Vec<XmpFrame> = Vec::new();
    let mut info = XmpInfo::default();
    let mut found = false;
    let mut node_count = 0usize;
    loop {
        match reader.read_event().ok()? {
            Event::Start(event) => {
                node_count += 1;
                if node_count > MAX_XMP_NODES || stack.len() >= MAX_XMP_DEPTH {
                    return None;
                }
                let property = property_for_xml_name(event.local_name().as_ref())
                    .or_else(|| stack.last().and_then(|frame| frame.property));
                let frame = XmpFrame {
                    property,
                    text: String::new(),
                };
                for attribute in event.attributes().flatten() {
                    let Some(attribute_property) =
                        property_for_xml_name(attribute.key.local_name().as_ref())
                    else {
                        continue;
                    };
                    let Ok(value) = attribute.normalized_value(XmlVersion::Implicit1_0) else {
                        continue;
                    };
                    set_xmp_value(&mut info, attribute_property, value.as_ref());
                    found = true;
                }
                stack.push(frame);
            }
            Event::Empty(event) => {
                node_count += 1;
                if node_count > MAX_XMP_NODES || stack.len() >= MAX_XMP_DEPTH {
                    return None;
                }
                for attribute in event.attributes().flatten() {
                    let Some(property) = property_for_xml_name(attribute.key.local_name().as_ref())
                    else {
                        continue;
                    };
                    if let Ok(value) = attribute.normalized_value(XmlVersion::Implicit1_0) {
                        set_xmp_value(&mut info, property, value.as_ref());
                        found = true;
                    }
                }
            }
            Event::Text(event) => {
                if let Some(frame) = stack.last_mut() {
                    frame
                        .text
                        .push_str(&event.xml_content(XmlVersion::Implicit1_0));
                }
            }
            Event::CData(event) => {
                if let Some(frame) = stack.last_mut() {
                    frame
                        .text
                        .push_str(&event.xml_content(XmlVersion::Implicit1_0));
                }
            }
            Event::GeneralRef(event) => {
                if let Some(frame) = stack.last_mut() {
                    if let Ok(Some(character)) = event.resolve_char_ref() {
                        frame.text.push(character);
                    } else if let Some(value) =
                        quick_xml::escape::resolve_predefined_entity(event.as_ref())
                    {
                        frame.text.push_str(value);
                    }
                }
            }
            Event::End(_) => {
                let frame = stack.pop()?;
                let parent_property = stack.last().and_then(|parent| parent.property);
                if let Some(parent) = stack.last_mut() {
                    parent.text.push_str(&frame.text);
                }
                if let Some(property) = frame.property
                    && parent_property != Some(property)
                    && !frame.text.trim().is_empty()
                {
                    set_xmp_value(&mut info, property, frame.text.trim());
                    found = true;
                }
            }
            Event::DocType(_) => return None,
            Event::Eof => {
                if !stack.is_empty() {
                    return None;
                }
                break;
            }
            Event::Comment(_) | Event::PI(_) | Event::Decl(_) => {}
        }
    }
    found.then_some(info)
}

fn property_for_xml_name(name: &str) -> Option<&'static str> {
    match name {
        "CreatorTool" => Some("creator_tool"),
        "Producer" => Some("producer"),
        "title" => Some("title"),
        "creator" | "Creator" => Some("author"),
        "subject" | "Subject" => Some("subject"),
        "keywords" | "Keywords" => Some("keywords"),
        _ => None,
    }
}

fn set_xmp_value(info: &mut XmpInfo, property: &str, value: &str) {
    let target = match property {
        "title" => &mut info.title,
        "author" => &mut info.author,
        "subject" => &mut info.subject,
        "keywords" => &mut info.keywords,
        "creator_tool" => &mut info.creator_tool,
        "producer" => &mut info.producer,
        _ => return,
    };
    if target.is_empty() {
        *target = value.trim().to_owned();
    }
}

pub(in crate::pdf_import) fn extract_info_metadata(
    bytes: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
    doc: &mut Document,
) {
    let Some(info) = read_pdf_document_info(bytes, objects) else {
        return;
    };

    if let Some(decoded) = info.title {
        let trimmed = decoded.trim();
        if !trimmed.is_empty() {
            let (clean_title, date_part) = split_title_and_date(trimmed);
            let date_part = date_part.or_else(|| {
                cover_matched_partial_date(trimmed, &doc.title_page.title).map(str::to_owned)
            });
            if doc.title_page.title.is_empty()
                || doc.title_page.title == "Untitled Screenplay"
                || !has_readable_title_text(&doc.title_page.title)
            {
                if let Some(metadata_title) = clean_pdf_info_title(clean_title) {
                    doc.title_page.title = metadata_title;
                    doc.include_title_page = true;
                }
            }
            if let Some(date) = date_part {
                merge_draft_date(&mut doc.title_page.draft_date, &sanitize_title_field(&date));
            }
        }
    }

    if let Some(decoded) = info.author {
        let trimmed = decoded.trim();
        if !trimmed.is_empty() {
            let metadata_author = sanitize_title_field(trimmed);
            if doc.title_page.author.is_empty() {
                doc.title_page.author.clone_from(&metadata_author);
            }
            if let Some(title) =
                remove_duplicate_author_line(&doc.title_page.title, &metadata_author)
            {
                doc.title_page.title = title;
            }
            doc.include_title_page = true;
        }
    }

    if doc.title_page.source.is_empty()
        && let Some(subject) = info.subject.as_deref()
        && let Some(source) = clean_pdf_info_source(subject)
    {
        doc.title_page.source = source;
        doc.include_title_page = true;
    }

    // CreationDate and ModDate describe the PDF file, not necessarily the screenplay
    // revision. Keep them in PDF diagnostics instead of inferring a cover draft date.
}

/// PDF cover pages often place an unlabelled writer name directly under the title. The PDF
/// Info author field supplies the missing role; once matched, keep the name only in Fountain's
/// Author field instead of duplicating it as the final title line.
fn remove_duplicate_author_line(title: &str, author: &str) -> Option<String> {
    let author = author.trim();
    if author.is_empty() {
        return None;
    }
    let mut lines = title.lines().map(str::trim_end).collect::<Vec<_>>();
    while lines.last().is_some_and(|line| line.trim().is_empty()) {
        lines.pop();
    }
    if lines.len() < 2 || !lines.last()?.trim().eq_ignore_ascii_case(author) {
        return None;
    }
    lines.pop();
    let candidate = lines.join("\n").trim().to_owned();
    has_readable_title_text(&candidate).then_some(candidate)
}

fn cover_matched_partial_date<'a>(metadata_title: &'a str, cover_title: &str) -> Option<&'a str> {
    let cover_title = cover_title.trim();
    if cover_title == "Untitled Screenplay" || !has_readable_title_text(cover_title) {
        return None;
    }
    let (prefix, suffix) = metadata_title.split_at_checked(cover_title.len())?;
    // With no year or separator, a date might be part of the actual title. Use it
    // only when an independently recognized cover identifies the title's boundary.
    let date = suffix.strip_prefix(char::is_whitespace)?.trim();
    (prefix.eq_ignore_ascii_case(cover_title) && is_partial_month_day_line(date)).then_some(date)
}

fn info_object_number(bytes: &[u8], objects: &BTreeMap<u32, Vec<u8>>) -> Option<u32> {
    if let Some(trailer_pos) = find_subsequence(bytes, b"trailer") {
        let trailer_slice = &bytes[trailer_pos..];
        if let Some(info_id) = extract_ref_id(trailer_slice, b"/Info") {
            return Some(info_id);
        }
    }
    objects
        .values()
        .find_map(|body| extract_ref_id(body, b"/Info"))
}

pub(in crate::pdf_import) fn clean_pdf_info_title(title: &str) -> Option<String> {
    let (title, _) = split_title_and_date(title);
    let mut candidate = title.trim();
    for extension in [
        ".fdx",
        ".pdf",
        ".fountain",
        ".scrupulous",
        ".fadein",
        ".highland",
        ".wdz",
        ".trelby",
    ] {
        if candidate.to_ascii_lowercase().ends_with(extension) {
            candidate = &candidate[..candidate.len() - extension.len()];
            break;
        }
    }
    candidate = candidate.trim();

    if let Some(open) = candidate.rfind(" (")
        && candidate.ends_with(')')
        && looks_like_date_suffix(&candidate[open + 2..candidate.len() - 1])
    {
        candidate = candidate[..open].trim_end();
    }

    let lowercase = candidate.to_ascii_lowercase();
    if lowercase == "print"
        || lowercase == "watermark pdf"
        || lowercase == "untitled"
        || lowercase == "untitled screenplay"
        || lowercase == "document"
        || is_merged_filename(&lowercase)
    {
        return None;
    }

    let cleaned = sanitize_title_field(candidate);
    has_readable_title_text(&cleaned).then_some(cleaned)
}

fn clean_pdf_info_source(subject: &str) -> Option<String> {
    let subject = subject.trim();
    if subject.chars().count() > 500 {
        return None;
    }
    let lower = subject.to_ascii_lowercase();
    if ![
        "based on",
        "based upon",
        "adapted from",
        "inspired by",
        "from the novel",
        "from the book",
    ]
    .iter()
    .any(|prefix| lower.starts_with(prefix))
    {
        return None;
    }
    let source = sanitize_title_field(subject);
    has_readable_title_text(&source).then_some(source)
}

fn looks_like_date_suffix(suffix: &str) -> bool {
    suffix.chars().filter(char::is_ascii_digit).count() >= 4
        && suffix
            .chars()
            .all(|character| character.is_ascii_digit() || matches!(character, '/' | '-' | '.'))
        && suffix
            .chars()
            .any(|character| matches!(character, '/' | '-' | '.'))
}

fn is_merged_filename(title: &str) -> bool {
    title.strip_prefix("merged").is_some_and(|suffix| {
        suffix.is_empty()
            || suffix.strip_prefix('-').is_some_and(|number| {
                !number.is_empty() && number.chars().all(|c| c.is_ascii_digit())
            })
    })
}

fn split_title_and_date(title: &str) -> (&str, Option<String>) {
    for separator in [" — ", " – ", "  - ", " - "] {
        if let Some((candidate_title, candidate_date)) = title.split_once(separator)
            && let Some(date) = find_date_in_str(candidate_date)
        {
            return (candidate_title.trim(), Some(date));
        }
    }
    (title, None)
}

pub(in crate::pdf_import) fn merge_draft_date(current: &mut String, candidate: &str) {
    if current.is_empty() {
        current.push_str(candidate);
    } else if is_revision_stamp_line(current) {
        *current = format!("{current} — {candidate}");
    }
}

pub(in crate::pdf_import) fn extract_dict_string(body: &[u8], key: &[u8]) -> Option<Vec<u8>> {
    let pos = find_subsequence(body, key)?;
    let slice = &body[pos + key.len()..];
    let mut i = 0;
    while i < slice.len() && slice[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= slice.len() {
        return None;
    }
    if slice[i] == b'(' {
        let (raw, _) = extract_literal_string(slice, i);
        Some(raw)
    } else if slice[i] == b'<' && i + 1 < slice.len() && slice[i + 1] != b'<' {
        let mut hex = Vec::new();
        i += 1;
        while i < slice.len() && slice[i] != b'>' {
            if !slice[i].is_ascii_whitespace() {
                hex.push(slice[i]);
            }
            i += 1;
        }
        Some(hex)
    } else {
        None
    }
}

pub(in crate::pdf_import) fn decode_pdf_info_string(raw: &[u8]) -> String {
    let unescaped = decode_literal_escapes(raw);
    if unescaped.len() >= 2 && unescaped[0] == 0xFE && unescaped[1] == 0xFF {
        let (chunks, _) = unescaped[2..].as_chunks::<2>();
        let u16_chars: Vec<u16> = chunks
            .iter()
            .map(|&[b0, b1]| u16::from_be_bytes([b0, b1]))
            .collect();
        return String::from_utf16_lossy(&u16_chars);
    }
    if let Ok(s) = std::str::from_utf8(&unescaped) {
        return s.to_string();
    }
    decode_pdf_literal(&unescaped, None, None)
}

pub(in crate::pdf_import) fn decode_literal_escapes(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'\\' {
            i += 1;
            if i >= raw.len() {
                break;
            }
            let b = raw[i];
            if (b'0'..=b'7').contains(&b) {
                let mut oct = (b - b'0') as u32;
                i += 1;
                let mut digits = 1;
                while i < raw.len() && digits < 3 && (b'0'..=b'7').contains(&raw[i]) {
                    oct = oct * 8 + (raw[i] - b'0') as u32;
                    i += 1;
                    digits += 1;
                }
                out.push((oct & 0xFF) as u8);
                continue;
            } else {
                let unescaped_byte = match b {
                    b'n' => b'\n',
                    b'r' => b'\r',
                    b't' => b'\t',
                    b'b' => 0x08,
                    b'f' => 0x0C,
                    b'(' => b'(',
                    b')' => b')',
                    b'\\' => b'\\',
                    other => other,
                };
                out.push(unescaped_byte);
                i += 1;
                continue;
            }
        } else {
            out.push(raw[i]);
            i += 1;
        }
    }
    out
}

pub(in crate::pdf_import) fn format_pdf_date(s: &str) -> Option<String> {
    let raw = s.strip_prefix("D:").unwrap_or(s);
    if raw.len() >= 8 && raw.as_bytes()[..8].iter().all(u8::is_ascii_digit) {
        return format_year_month_day(&raw[..4], &raw[4..6], &raw[6..8]);
    }

    // Some PDF producers store dates as `YYYY/MM/DD HH:mm` instead of the PDF
    // `D:YYYYMMDD...` form. Do not slice that string as though it were compact.
    let date = raw.split([' ', 'T']).next()?;
    let separator = date
        .chars()
        .find(|character| matches!(character, '/' | '-' | '.'))?;
    let parts = date.split(separator).collect::<Vec<_>>();
    if parts.len() != 3 || parts.iter().any(|part| part.is_empty()) {
        return None;
    }
    if parts[0].len() == 4 {
        format_year_month_day(parts[0], parts[1], parts[2])
    } else {
        format_month_day_year(parts[0], parts[1], parts[2])
    }
}

fn format_year_month_day(year: &str, month: &str, day: &str) -> Option<String> {
    let year_number = year.parse::<u16>().ok()?;
    let month_number = month.parse::<u8>().ok()?;
    let day_number = day.parse::<u8>().ok()?;
    format_month_day_year_numbers(month_number, day_number, year_number)
}

fn format_month_day_year(month: &str, day: &str, year: &str) -> Option<String> {
    let mut year_number = year.parse::<u16>().ok()?;
    if year.len() == 2 {
        year_number += if year_number >= 70 { 1900 } else { 2000 };
    }
    format_month_day_year_numbers(
        month.parse::<u8>().ok()?,
        day.parse::<u8>().ok()?,
        year_number,
    )
}

fn format_month_day_year_numbers(month: u8, day: u8, year: u16) -> Option<String> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || year == 0 {
        return None;
    }
    Some(format!("{month:02}/{day:02}/{year}"))
}
