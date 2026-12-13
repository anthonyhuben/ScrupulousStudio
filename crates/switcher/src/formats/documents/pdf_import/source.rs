//! PDF application hints used to rank text-layer and visual extraction paths.
use super::pdf_structure::find_subsequence;
use super::title_page::pdf_info::{PdfDocumentInfo, read_pdf_document_info};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PdfSourceKind {
    TextAuthoring,
    ScanOrOcr,
    Unknown,
}

#[derive(Clone, Debug)]
pub(crate) struct PdfSourceProfile {
    pub(crate) creator: Option<String>,
    pub(crate) producer: Option<String>,
    pub(crate) creator_tool: Option<String>,
    pub(crate) detected_application: Option<String>,
    pub(crate) evidence: Vec<String>,
    pub(crate) method_order: Vec<String>,
    pub(crate) kind: PdfSourceKind,
}

impl PdfSourceProfile {
    pub(crate) fn ocr_character_threshold(&self) -> usize {
        match self.kind {
            // Native screenplay exports have a reliable text layer; reserve OCR for pages
            // where extraction is clearly sparse or damaged.
            PdfSourceKind::TextAuthoring => 450,
            // Scan/OCR applications may leave a partial hidden text layer. Ask visual OCR
            // to inspect those image-backed pages at a higher text threshold.
            PdfSourceKind::ScanOrOcr => 850,
            PdfSourceKind::Unknown => 650,
        }
    }
}

pub(crate) fn detect_pdf_source_profile(
    bytes: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
) -> PdfSourceProfile {
    let info = read_pdf_document_info(bytes, objects).unwrap_or_default();
    profile_from_info(&info, objects)
}

pub(crate) fn profile_from_info(
    info: &PdfDocumentInfo,
    objects: &BTreeMap<u32, Vec<u8>>,
) -> PdfSourceProfile {
    let creator = info.creator.clone();
    let producer = info.producer.clone();
    let creator_tool = info.creator_tool.clone();
    let metadata = [
        creator.as_deref(),
        creator_tool.as_deref(),
        producer.as_deref(),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();
    let lower = metadata.join(" ").to_ascii_lowercase();
    let font_signatures = font_names(objects);
    let final_draft_font = font_signatures
        .iter()
        .any(|name| normalize_font_name(name).contains("courierfinaldraft"));

    let detected_application = detect_application(&lower, final_draft_font);
    let scanner_or_ocr = contains_any(
        &lower,
        &[
            "scansnap",
            "scan snap",
            "epson",
            "canoscan",
            "canon scanner",
            "imageclass",
            "hp scan",
            "hewlett-packard scan",
            "brother scanner",
            "vuescan",
            "adobe scan",
            "ocrmypdf",
            "ocrmy pdf",
            "tesseract",
            "abbyy",
            "finereader",
            "omnipage",
            "paperport",
            "ricoh scan",
            "xerox scan",
            "fujitsu scan",
            "kodak scan",
        ],
    );
    let text_authoring = detected_application
        .as_deref()
        .is_some_and(|application| application != "Adobe Acrobat");
    let kind = if scanner_or_ocr {
        PdfSourceKind::ScanOrOcr
    } else if text_authoring || final_draft_font {
        PdfSourceKind::TextAuthoring
    } else {
        PdfSourceKind::Unknown
    };

    let mut evidence = Vec::new();
    if let Some(value) = &creator {
        evidence.push(format!("PDF Creator: {}", value.trim()));
    }
    if let Some(value) = &creator_tool {
        evidence.push(format!("XMP creator tool: {}", value.trim()));
    }
    if let Some(value) = &producer {
        evidence.push(format!("PDF Producer: {}", value.trim()));
    }
    if final_draft_font {
        evidence.push("Embedded font family CourierFinalDraft".into());
    }

    let method_order = match kind {
        PdfSourceKind::TextAuthoring => vec![
            "embedded_text_and_font_geometry".into(),
            "screenplay_layout_reconstruction".into(),
            "visual_ocr_for_sparse_or_damaged_pages".into(),
        ],
        PdfSourceKind::ScanOrOcr => vec![
            "visual_ocr_on_image_backed_pages".into(),
            "embedded_text_layer_as_fallback_and_cross_check".into(),
            "screenplay_layout_reconstruction".into(),
        ],
        PdfSourceKind::Unknown => vec![
            "embedded_text_and_font_geometry".into(),
            "visual_ocr_for_sparse_image_backed_pages".into(),
            "screenplay_layout_reconstruction".into(),
        ],
    };

    PdfSourceProfile {
        creator,
        producer,
        creator_tool,
        detected_application,
        evidence,
        method_order,
        kind,
    }
}

fn detect_application(metadata: &str, final_draft_font: bool) -> Option<String> {
    if contains_any(metadata, &["final draft", "finaldraft"]) || final_draft_font {
        Some("Final Draft".into())
    } else if contains_any(metadata, &["fade in", "fadein screenplay"]) {
        Some("Fade In".into())
    } else if metadata.contains("highland") {
        Some("Highland".into())
    } else if metadata.contains("celtx") {
        Some("Celtx".into())
    } else if metadata.contains("writerduet") {
        Some("WriterDuet".into())
    } else if metadata.contains("studiobinder") {
        Some("StudioBinder".into())
    } else if contains_any(metadata, &["microsoft word", "microsoft office", "msword"]) {
        Some("Microsoft Word".into())
    } else if contains_any(metadata, &["libreoffice", "openoffice"]) {
        Some("LibreOffice or OpenOffice".into())
    } else if contains_any(
        metadata,
        &["apple pages", "keynote", "numbers.app", "com.apple.iwork"],
    ) {
        Some("Apple iWork".into())
    } else if metadata.contains("adobe indesign") {
        Some("Adobe InDesign".into())
    } else if metadata.contains("adobe acrobat") {
        Some("Adobe Acrobat".into())
    } else {
        None
    }
}

fn contains_any(value: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| value.contains(needle))
}

fn normalize_font_name(name: &str) -> String {
    let name = name.rsplit_once('+').map_or(name, |(_, family)| family);
    decode_pdf_name(name)
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn decode_pdf_name(name: &str) -> String {
    let bytes = name.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'#'
            && index + 2 < bytes.len()
            && let (Some(high), Some(low)) =
                (hex_digit(bytes[index + 1]), hex_digit(bytes[index + 2]))
        {
            decoded.push((high << 4) | low);
            index += 3;
        } else {
            decoded.push(bytes[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn font_names(objects: &BTreeMap<u32, Vec<u8>>) -> Vec<String> {
    let mut names = Vec::new();
    for body in objects.values() {
        let is_font = pdf_name_value(body, b"/Type").is_some_and(|name| name == "Font");
        let is_font_descriptor =
            pdf_name_value(body, b"/Type").is_some_and(|name| name == "FontDescriptor");
        if is_font {
            if let Some(name) = pdf_name_value(body, b"/BaseFont") {
                names.push(name);
            }
        } else if is_font_descriptor && let Some(name) = pdf_name_value(body, b"/FontName") {
            names.push(name);
        }
    }
    names
}

fn pdf_name_value(body: &[u8], key: &[u8]) -> Option<String> {
    let start = find_subsequence(body, key)?.checked_add(key.len())?;
    let mut position = start;
    while body.get(position).is_some_and(u8::is_ascii_whitespace) {
        position += 1;
    }
    if body.get(position) != Some(&b'/') {
        return None;
    }
    position += 1;
    let name_start = position;
    while body.get(position).is_some_and(|byte| {
        !byte.is_ascii_whitespace()
            && !matches!(*byte, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'/' | b'%')
    }) {
        position += 1;
    }
    (position > name_start)
        .then(|| decode_pdf_name(&String::from_utf8_lossy(&body[name_start..position])))
}
