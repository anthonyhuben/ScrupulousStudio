//! Reuses supported screenplay files attached to a PDF when they match the printed script.
use super::super::model::LineFragment;
use super::super::pdf_structure::{extract_stream_limited, find_subsequence};
use super::super::title_page::{decode_pdf_info_string, extract_dict_string};
use crate::decode_text;
use scrupulous_studio_doc::{Document, Element, MAX_FILE_BYTES};
use std::collections::{BTreeMap, BTreeSet};

const MAX_EMBEDDED_SCREENPLAY_CANDIDATES: usize = 16;
const MAX_TOTAL_EMBEDDED_SCREENPLAY_BYTES: usize = 24 * 1024 * 1024;

pub(super) struct EmbeddedScreenplay {
    pub(super) filename: String,
    pub(super) document: Document,
}

/// Reads recognized screenplay attachments from PDF FileSpec dictionaries. The caller still
/// checks the candidate against PDF text and document information before selecting it.
pub(super) fn read_candidates(objects: &BTreeMap<u32, Vec<u8>>) -> Vec<EmbeddedScreenplay> {
    let mut candidates = Vec::new();
    let mut stream_ids = BTreeSet::new();
    let mut decoded_bytes = 0usize;

    for body in objects.values() {
        if candidates.len() >= MAX_EMBEDDED_SCREENPLAY_CANDIDATES || !is_filespec(body) {
            continue;
        }

        let filename = extract_named_string(body, b"/UF")
            .or_else(|| extract_named_string(body, b"/F"))
            .map(|raw| decode_pdf_info_string(&raw))
            .map(|name| filename_only(&name))
            .filter(|name| supported_extension(name));
        let Some(filename) = filename else { continue };
        let Some(stream_id) = embedded_stream_id(body, objects) else {
            continue;
        };
        if !stream_ids.insert(stream_id) {
            continue;
        }
        let Some(stream) = objects.get(&stream_id) else {
            continue;
        };
        let remaining = MAX_TOTAL_EMBEDDED_SCREENPLAY_BYTES.saturating_sub(decoded_bytes);
        if remaining == 0 {
            break;
        }
        let Some(bytes) = extract_stream_limited(stream, objects, MAX_FILE_BYTES.min(remaining))
        else {
            continue;
        };
        decoded_bytes = decoded_bytes.saturating_add(bytes.len());
        let Some(document) = import_supported_attachment(&filename, &bytes) else {
            continue;
        };
        if plausible_screenplay(&filename, &document) {
            candidates.push(EmbeddedScreenplay { filename, document });
        }
    }

    candidates
}

fn embedded_stream_id(body: &[u8], objects: &BTreeMap<u32, Vec<u8>>) -> Option<u32> {
    let position = find_subsequence(body, b"/EF")? + b"/EF".len();
    let mut value_start = position;
    while body.get(value_start).is_some_and(u8::is_ascii_whitespace) {
        value_start += 1;
    }
    if body
        .get(value_start..value_start + 2)
        .is_some_and(|tag| tag == b"<<")
    {
        let end = body[value_start + 2..]
            .windows(b">>".len())
            .position(|window| window == b">>")?
            + value_start
            + 2;
        return file_stream_reference(&body[value_start..end]);
    }

    let dictionary_id = first_indirect_reference(body.get(value_start..value_start + 80)?)?;
    let dictionary = objects.get(&dictionary_id)?;
    file_stream_reference(dictionary)
}

fn file_stream_reference(dictionary: &[u8]) -> Option<u32> {
    reference_after_key(dictionary, b"/F").or_else(|| reference_after_key(dictionary, b"/UF"))
}

fn reference_after_key(body: &[u8], key: &[u8]) -> Option<u32> {
    let mut offset = 0;
    while offset + key.len() <= body.len() {
        let relative = body[offset..]
            .windows(key.len())
            .position(|window| window == key)?;
        let position = offset + relative;
        let next = body.get(position + key.len()).copied()?;
        if next.is_ascii_whitespace() {
            let end = (position + key.len() + 96).min(body.len());
            if let Some(reference) = first_indirect_reference(&body[position + key.len()..end]) {
                return Some(reference);
            }
        }
        offset = position + key.len();
    }
    None
}

fn first_indirect_reference(bytes: &[u8]) -> Option<u32> {
    let text = String::from_utf8_lossy(bytes);
    text.split(|character: char| {
        character.is_ascii_whitespace() || matches!(character, '/' | '>' | '<' | '[' | ']')
    })
    .filter(|token| !token.is_empty())
    .collect::<Vec<_>>()
    .windows(3)
    .find_map(|reference| {
        if reference[2] == "R" && reference[1].parse::<u32>().is_ok() {
            reference[0].parse::<u32>().ok()
        } else {
            None
        }
    })
}

/// Returns the best attachment only when it agrees with strong PDF-level evidence.
pub(super) fn matching_candidate(
    candidates: Vec<EmbeddedScreenplay>,
    pdf_title: Option<&str>,
    pdf_author: Option<&str>,
    pdf_keywords: Option<&str>,
    pages: &[Vec<LineFragment>],
    page_count: Option<usize>,
) -> Option<EmbeddedScreenplay> {
    let pdf_words = pages
        .iter()
        .flatten()
        .map(|line| line.text.split_whitespace().count())
        .sum::<usize>();
    let pdf_tokens = pages
        .iter()
        .flatten()
        .flat_map(|line| normalized_tokens(&line.text))
        .collect::<BTreeSet<_>>();
    let cleaned_pdf_title = pdf_title.and_then(super::super::title_page::clean_pdf_info_title);

    candidates
        .into_iter()
        .filter_map(|candidate| {
            let document_words = candidate.document.word_count();
            let document_tokens = candidate
                .document
                .paragraphs
                .iter()
                .filter(|paragraph| paragraph.kind.is_printed())
                .flat_map(|paragraph| normalized_tokens(&paragraph.text))
                .collect::<BTreeSet<_>>();
            let shared = document_tokens.intersection(&pdf_tokens).count();
            let overlap = shared as f32 / document_tokens.len().min(pdf_tokens.len()).max(1) as f32;
            let word_ratio = (pdf_words > 0).then(|| document_words as f32 / pdf_words as f32);
            let plausible_word_ratio = word_ratio.is_none_or(|ratio| (0.30..=3.0).contains(&ratio));
            let title_match = same_metadata_value(
                cleaned_pdf_title.as_deref(),
                Some(candidate.document.title_page.title.as_str()),
            );
            let author_match = same_metadata_value(
                pdf_author,
                Some(candidate.document.title_page.author.as_str()),
            );
            let keyword_match = keyword_matches(
                pdf_keywords,
                Some(candidate.document.title_page.title.as_str()),
            );
            let metadata_match = title_match || author_match || keyword_match;
            let enough_pdf_context = page_count.is_some_and(|count| count > 0);
            let matches = enough_pdf_context
                && ((title_match
                    && (pdf_words < 80
                        || (plausible_word_ratio && (overlap >= 0.20 || author_match))))
                    || (keyword_match
                        && plausible_word_ratio
                        && (pdf_words < 80 || overlap >= 0.20))
                    || (author_match && plausible_word_ratio && overlap >= 0.30)
                    || (!metadata_match && plausible_word_ratio && overlap >= 0.65));
            let native_format_priority = match candidate
                .filename
                .rsplit_once('.')
                .map(|(_, extension)| extension.to_ascii_lowercase())
                .as_deref()
            {
                Some("scrupulous") => 2,
                Some("fdx") => 1,
                _ => 0,
            };
            matches.then_some((
                candidate,
                overlap,
                title_match,
                author_match,
                native_format_priority,
            ))
        })
        .max_by(|left, right| {
            left.2
                .cmp(&right.2)
                .then_with(|| left.3.cmp(&right.3))
                .then_with(|| left.1.total_cmp(&right.1))
                .then_with(|| left.4.cmp(&right.4))
        })
        .map(|(candidate, _, _, _, _)| candidate)
}

fn keyword_matches(keywords: Option<&str>, title: Option<&str>) -> bool {
    let Some(title) = title else { return false };
    keywords.is_some_and(|keywords| {
        keywords
            .split([';', ',', '|', '\n'])
            .any(|keyword| same_metadata_value(Some(keyword), Some(title)))
    })
}

fn is_filespec(body: &[u8]) -> bool {
    let Some(type_position) = body
        .windows(b"/Type".len())
        .position(|window| window == b"/Type")
    else {
        return false;
    };
    let after_type = &body[type_position + b"/Type".len()..];
    let Some(filespec_position) = after_type
        .windows(b"/Filespec".len())
        .position(|window| window == b"/Filespec")
    else {
        return false;
    };
    // The type must be the first PDF name after /Type, not a later string or key.
    let between = &after_type[..filespec_position];
    between.iter().all(u8::is_ascii_whitespace)
}

fn extract_named_string(body: &[u8], key: &[u8]) -> Option<Vec<u8>> {
    let mut offset = 0;
    while offset + key.len() <= body.len() {
        let relative = body[offset..]
            .windows(key.len())
            .position(|window| window == key)?;
        let position = offset + relative;
        let next = body.get(position + key.len()).copied()?;
        if next.is_ascii_whitespace() || matches!(next, b'(' | b'<') {
            let value_start = position + key.len();
            let mut value_position = value_start;
            while body
                .get(value_position)
                .is_some_and(u8::is_ascii_whitespace)
            {
                value_position += 1;
            }
            if body.get(value_position) == Some(&b'<')
                && body.get(value_position + 1) != Some(&b'<')
            {
                let end = body[value_position + 1..]
                    .iter()
                    .position(|byte| *byte == b'>')?
                    + value_position
                    + 1;
                let digits = body[value_position + 1..end]
                    .iter()
                    .copied()
                    .filter(|byte| !byte.is_ascii_whitespace())
                    .collect::<Vec<_>>();
                let mut decoded = Vec::with_capacity(digits.len().div_ceil(2));
                for pair in digits.chunks(2) {
                    let high = hex_digit(*pair.first()?)?;
                    let low = match pair.get(1) {
                        Some(byte) => hex_digit(*byte)?,
                        None => 0,
                    };
                    decoded.push((high << 4) | low);
                }
                return Some(decoded);
            }
            return extract_dict_string(&body[position..], key);
        }
        offset = position + key.len();
    }
    None
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn filename_only(name: &str) -> String {
    name.rsplit(['/', '\\'])
        .next()
        .unwrap_or(name)
        .trim()
        .to_owned()
}

fn supported_extension(filename: &str) -> bool {
    matches!(
        filename
            .rsplit_once('.')
            .map(|(_, extension)| extension.to_ascii_lowercase())
            .as_deref(),
        Some(
            "fdx"
                | "fadein"
                | "fountain"
                | "highland"
                | "wdz"
                | "trelby"
                | "scrupulous"
                | "celtx"
                | "cxscript"
                | "astx"
                | "sbx"
                | "docx"
                | "abw"
                | "odt"
                | "rtf"
                | "html"
                | "htm"
                | "xml"
                | "md"
                | "markdown"
                | "txt"
                | "scriv"
        )
    )
}

fn import_supported_attachment(filename: &str, bytes: &[u8]) -> Option<Document> {
    if bytes.len() > MAX_FILE_BYTES {
        return None;
    }
    let extension = filename
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())?;
    match extension.as_str() {
        "fdx" => crate::fdx::read_bytes(bytes)
            .ok()
            .map(|result| result.document),
        "fadein" | "xml" => crate::fadein::read(bytes).ok(),
        "fountain" => crate::fountain::read(&decode_text(bytes)).ok(),
        "highland" => crate::highland::read(bytes).ok(),
        "wdz" => crate::writerduet::read(bytes).ok(),
        "trelby" => crate::trelby::read(&decode_text(bytes)).ok(),
        "celtx" | "cxscript" => crate::celtx::read(bytes).ok(),
        "astx" => crate::adobe_story::read(bytes).ok(),
        "sbx" => crate::studiobinder::read(bytes).ok(),
        "docx" => crate::docx::read(bytes).ok(),
        "abw" => crate::abiword::read_bytes(bytes).ok(),
        "odt" => crate::odt::read(bytes).ok(),
        "rtf" => crate::rtf::read(&decode_text(bytes)).ok(),
        "html" | "htm" => crate::html::read(&decode_text(bytes)).ok(),
        "md" | "markdown" => crate::markdown::read(&decode_text(bytes)).ok(),
        "txt" => {
            let text = decode_text(bytes);
            if crate::fountain::looks_like_fountain(&text) {
                crate::fountain::read(&text).ok()
            } else if crate::text::looks_formatted(&text) {
                crate::text::read_formatted(&text).ok()
            } else {
                crate::text::read_unformatted(&text).ok()
            }
        }
        "scriv" => crate::scrivener::read_bytes(bytes).ok(),
        "scrupulous" => crate::decode_native_document(bytes).ok(),
        _ => None,
    }
}

fn plausible_screenplay(filename: &str, document: &Document) -> bool {
    let scene_headings = document
        .paragraphs
        .iter()
        .filter(|paragraph| {
            paragraph.kind == Element::SceneHeading && !paragraph.text.trim().is_empty()
        })
        .count();
    if scene_headings == 0 || document.word_count() < 60 {
        return false;
    }

    let has_dialogue_structure = document
        .paragraphs
        .iter()
        .filter(|paragraph| paragraph.kind == Element::Character)
        .count()
        > 0
        && document
            .paragraphs
            .iter()
            .filter(|paragraph| paragraph.kind == Element::Dialogue)
            .count()
            >= 2;
    let screenplay_format = filename
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .is_some_and(|extension| {
            matches!(
                extension.as_str(),
                "fdx"
                    | "fadein"
                    | "fountain"
                    | "highland"
                    | "wdz"
                    | "trelby"
                    | "scrupulous"
                    | "celtx"
                    | "cxscript"
                    | "astx"
                    | "sbx"
            )
        });
    screenplay_format || has_dialogue_structure || scene_headings >= 3
}

fn same_metadata_value(left: Option<&str>, right: Option<&str>) -> bool {
    let Some(left) = left
        .map(normalize_identity)
        .filter(|value| value.chars().count() >= 5)
    else {
        return false;
    };
    let Some(right) = right
        .map(normalize_identity)
        .filter(|value| value.chars().count() >= 5)
    else {
        return false;
    };
    left == right
}

fn normalize_identity(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn normalized_tokens(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|character: char| !character.is_alphanumeric())
        .filter(|token| token.chars().count() >= 4)
        .map(str::to_lowercase)
        .filter(|token| {
            !matches!(
                token.as_str(),
                "about"
                    | "after"
                    | "again"
                    | "could"
                    | "every"
                    | "first"
                    | "from"
                    | "have"
                    | "into"
                    | "just"
                    | "more"
                    | "some"
                    | "than"
                    | "that"
                    | "them"
                    | "then"
                    | "there"
                    | "these"
                    | "they"
                    | "this"
                    | "through"
                    | "very"
                    | "were"
                    | "what"
                    | "when"
                    | "where"
                    | "which"
                    | "while"
                    | "with"
                    | "would"
            )
        })
}
