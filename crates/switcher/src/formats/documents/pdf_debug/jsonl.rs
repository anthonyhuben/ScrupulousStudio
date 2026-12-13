use super::common::{evidence_lines, line_provenance};
use super::model::*;
use super::summary::chatgpt_summary;
use crate::pdf_import::{PdfDocumentInfo, PdfScanRowDecision};
use crate::{Error, Result};
use base64::Engine as _;
use scrupulous_studio_doc::{Document, TitlePage};
use serde::{Deserialize, Serialize};

/// Create a ChatGPT-first JSON Lines capture with a summary followed by one record per page.
pub fn write_bundle(
    source_filename: &str,
    source_pdf: &[u8],
    document: &Document,
    pages: &[PdfDebugPage],
) -> Result<Vec<u8>> {
    write_bundle_with_status(
        source_filename,
        source_pdf,
        document,
        pages,
        true,
        None,
        None,
    )
}

/// Create a full screenplay import bundle with detailed evidence limited to selected pages.
pub fn write_bundle_for_pages(
    source_filename: &str,
    source_pdf: &[u8],
    document: &Document,
    pages: &[PdfDebugPage],
    source_page_count: usize,
    selected_page_numbers: &[usize],
) -> Result<Vec<u8>> {
    let selection = validate_page_selection(source_page_count, selected_page_numbers)?;
    write_bundle_with_status(
        source_filename,
        source_pdf,
        document,
        pages,
        true,
        None,
        Some(selection),
    )
}

/// Preserve the source and all evidence collected before an import error.
pub fn write_failure_bundle(
    source_filename: &str,
    source_pdf: &[u8],
    pages: &[PdfDebugPage],
    error: &str,
) -> Result<Vec<u8>> {
    write_bundle_with_status(
        source_filename,
        source_pdf,
        &Document::default(),
        pages,
        false,
        Some(error.to_owned()),
        None,
    )
}

/// Preserve a partial import failure while retaining detailed evidence for selected pages.
pub fn write_failure_bundle_for_pages(
    source_filename: &str,
    source_pdf: &[u8],
    pages: &[PdfDebugPage],
    error: &str,
    source_page_count: usize,
    selected_page_numbers: &[usize],
) -> Result<Vec<u8>> {
    let selection = validate_page_selection(source_page_count, selected_page_numbers)?;
    write_bundle_with_status(
        source_filename,
        source_pdf,
        &Document::default(),
        pages,
        false,
        Some(error.to_owned()),
        Some(selection),
    )
}

fn validate_page_selection(
    source_page_count: usize,
    selected_page_numbers: &[usize],
) -> Result<PdfDebugPageSelection> {
    if source_page_count == 0 || selected_page_numbers.is_empty() {
        return Err(Error::Invalid(
            "PDF page selection needs a nonempty page list and a known source page count".into(),
        ));
    }
    let mut selected = selected_page_numbers.to_vec();
    selected.sort_unstable();
    selected.dedup();
    if let Some(page) = selected
        .iter()
        .find(|page| **page == 0 || **page > source_page_count)
    {
        return Err(Error::Invalid(format!(
            "Selected PDF page {page} is outside the source page range 1-{source_page_count}"
        )));
    }
    Ok(PdfDebugPageSelection {
        source_page_count,
        selected_page_numbers: selected,
    })
}

fn write_bundle_with_status(
    source_filename: &str,
    source_pdf: &[u8],
    document: &Document,
    pages: &[PdfDebugPage],
    import_completed: bool,
    import_error: Option<String>,
    page_selection: Option<PdfDebugPageSelection>,
) -> Result<Vec<u8>> {
    let xml = crate::osf::write(document);
    let mut page_records: Vec<PdfDebugPageRecord> = pages
        .iter()
        .filter(|page| {
            page_selection.as_ref().is_none_or(|selection| {
                selection
                    .selected_page_numbers
                    .binary_search(&page.page_number)
                    .is_ok()
            })
        })
        .map(|page| {
            let (page_width_points, page_height_points) = page.page_size_points.unwrap_or_default();
            let (ocr_image_width_px, ocr_image_height_px) =
                page.ocr_image_dimensions.unwrap_or_default();
            PdfDebugPageRecord {
                page_number: page.page_number,
                page_width_points,
                page_height_points,
                ocr_image_width_px,
                ocr_image_height_px,
                declared_rotation_degrees: page.declared_rotation_degrees,
                ocr_rotation_degrees: page.ocr_rotation_degrees,
                removed_margin_punch_holes: page.removed_margin_punch_holes,
                pdf_text_layer_lines: evidence_lines(&page.pdf_text_lines, "PdfText"),
                ocr_recognized_lines: evidence_lines(&page.ocr_lines, "OcrText"),
                extracted_lines: evidence_lines(&page.lines, "PageText"),
                layout_ready_lines: page
                    .layout_ready_lines
                    .as_ref()
                    .map(|lines| evidence_lines(lines, "LayoutReadyText")),
                scan_recognition: page.scan_recognition,
                scan_row_decisions: page.scan_row_decisions.clone(),
                source_image: page.source_image.clone(),
                ocr_image: page.ocr_image.clone(),
                orientation_attempts: page.orientation_attempts.clone(),
                recognition_observations: page
                    .recognition_observations
                    .iter()
                    .map(|observation| PdfDebugTextObservationRecord {
                        stage: observation.stage,
                        region: observation.region,
                        completed: observation.completed,
                        total: observation.total,
                        final_text: observation.final_text,
                        lines: evidence_lines(
                            &observation.lines,
                            &format!("{:?}", observation.stage),
                        ),
                    })
                    .collect(),
                stage_history: page.stage_history.clone(),
                page_finished: page.page_finished,
                capture_errors: page.capture_errors.clone(),
                body_page_status: page.body_page_status,
                imported_elements: page.imported_elements.clone(),
                line_provenance: Vec::new(),
                screenplay_body_start_page: page.screenplay_body_start_page,
                image: None,
            }
        })
        .collect();
    for page in &mut page_records {
        page.line_provenance = line_provenance(page);
    }
    let mut settings = PdfDebugRunSettings::default();
    settings.confidence_by_engine = confidence_by_engine(pages);
    settings.confidence_scores_available = settings
        .confidence_by_engine
        .iter()
        .any(|engine| engine.scores_available);
    let bundle = PdfDebugBundle {
        format: FORMAT_ID.into(),
        version: FORMAT_VERSION,
        source_pdf: PdfDebugSource {
            filename: source_filename.into(),
            size_bytes: source_pdf.len(),
            media_type: "application/pdf".into(),
            path: String::new(),
            payload_omitted: false,
            data_base64: base64::engine::general_purpose::STANDARD.encode(source_pdf),
        },
        screenplay: PdfDebugScreenplay {
            format: "openscreenplayformat+xml".into(),
            xml,
        },
        title_page: PdfDebugTitlePage::from(&document.title_page),
        settings,
        pdf_extraction: crate::pdf_import::extraction_diagnostics(source_pdf)
            .map(|(_, diagnostics)| diagnostics),
        pdf_document_info: crate::pdf_import::pdf_document_info_diagnostics(source_pdf),
        import_completed,
        import_error,
        screenplay_body_start_page: pages
            .iter()
            .find_map(|page| page.screenplay_body_start_page),
        page_selection,
        pages: page_records,
        corrections: Vec::new(),
        change_log: Vec::new(),
    };
    encode_bundle_jsonl(&bundle)
}

/// Encode a loaded bundle as JSON Lines, upgrading its record version when necessary.
pub fn encode_bundle_jsonl(bundle: &PdfDebugBundle) -> Result<Vec<u8>> {
    if bundle.format != FORMAT_ID {
        return Err(Error::Invalid(
            "Not a Scrupulous PDF import debug bundle".into(),
        ));
    }
    let mut enriched_bundle = bundle.clone();
    for page in &mut enriched_bundle.pages {
        if page.line_provenance.is_empty() {
            page.line_provenance = line_provenance(page);
        }
    }
    if enriched_bundle.settings.confidence_by_engine.is_empty() {
        enriched_bundle.settings.confidence_by_engine =
            confidence_by_engine_from_records(&enriched_bundle.pages);
        enriched_bundle.settings.confidence_scores_available = enriched_bundle
            .settings
            .confidence_by_engine
            .iter()
            .any(|engine| engine.scores_available);
    }
    let bundle = &enriched_bundle;
    let mut output = Vec::new();
    let mut source_pdf = bundle.source_pdf.clone();
    source_pdf.payload_omitted = source_pdf.data_base64.is_empty();
    source_pdf.path.clear();
    let header = PdfDebugJsonlHeader {
        kind: "bundle".into(),
        format: bundle.format.clone(),
        version: FORMAT_VERSION,
        source_pdf,
        screenplay: bundle.screenplay.clone(),
        title_page: bundle.title_page.clone(),
        settings: bundle.settings.clone(),
        pdf_extraction: bundle.pdf_extraction.clone(),
        pdf_document_info: bundle.pdf_document_info.clone(),
        import_completed: bundle.import_completed,
        import_error: bundle.import_error.clone(),
        screenplay_body_start_page: bundle.screenplay_body_start_page,
        page_selection: bundle.page_selection.clone(),
    };
    write_jsonl_record(&mut output, &chatgpt_summary(bundle))?;
    write_jsonl_record(&mut output, &header)?;
    for page in &bundle.pages {
        let mut page = page.clone();
        if page.line_provenance.is_empty() {
            page.line_provenance = line_provenance(&page);
        }
        for line in &mut page.pdf_text_layer_lines {
            line.kind = "PdfText".into();
            line.xml_line_numbers.clear();
        }
        for line in &mut page.ocr_recognized_lines {
            line.kind = "OcrText".into();
            line.xml_line_numbers.clear();
        }
        for line in &mut page.extracted_lines {
            // These are cleaned page lines before screenplay classification, not XML element
            // types. Do not infer an element kind from the lossy text-to-XML matcher.
            line.kind = "PageText".into();
            line.xml_line_numbers.clear();
        }
        let mut record = serde_json::to_value(page)?;
        if let Some(object) = record.as_object_mut() {
            object.insert("kind".into(), serde_json::Value::String("page".into()));
        }
        write_jsonl_value(&mut output, &record)?;
    }
    for correction in &bundle.corrections {
        write_jsonl_record(
            &mut output,
            &PdfDebugCorrectionRecord {
                kind: "correction".into(),
                correction: correction.clone(),
            },
        )?;
    }
    for change in &bundle.change_log {
        write_jsonl_record(
            &mut output,
            &PdfDebugChangeRecord {
                kind: "change".into(),
                change: change.clone(),
            },
        )?;
    }
    if output.len() > MAX_PDF_DEBUG_BUNDLE_BYTES {
        return Err(Error::Invalid(format!(
            "PDF import debug bundle exceeds the {} MiB size limit",
            MAX_PDF_DEBUG_BUNDLE_BYTES / (1024 * 1024)
        )));
    }
    Ok(output)
}

fn confidence_by_engine(pages: &[PdfDebugPage]) -> Vec<PdfDebugOcrConfidence> {
    let ocrs_attempted = pages
        .iter()
        .any(|page| page.scan_recognition.is_some() || !page.ocr_lines.is_empty());
    confidence_by_engine_from_decisions(
        ocrs_attempted,
        pages.iter().flat_map(|page| page.scan_row_decisions.iter()),
    )
}

fn confidence_by_engine_from_records(pages: &[PdfDebugPageRecord]) -> Vec<PdfDebugOcrConfidence> {
    let ocrs_attempted = pages
        .iter()
        .any(|page| page.scan_recognition.is_some() || !page.ocr_recognized_lines.is_empty());
    confidence_by_engine_from_decisions(
        ocrs_attempted,
        pages.iter().flat_map(|page| page.scan_row_decisions.iter()),
    )
}

fn confidence_by_engine_from_decisions<'a>(
    ocrs_attempted: bool,
    decisions: impl Iterator<Item = &'a PdfScanRowDecision>,
) -> Vec<PdfDebugOcrConfidence> {
    let tesseract_decisions = decisions
        .filter(|decision| {
            decision
                .candidate_engine
                .to_ascii_lowercase()
                .contains("tesseract")
        })
        .collect::<Vec<_>>();
    let tesseract_attempted = !tesseract_decisions.is_empty();
    let tesseract_scores_available = tesseract_decisions.iter().any(|decision| {
        decision.primary_mean_confidence.is_some()
            || decision.secondary_mean_confidence.is_some()
            || decision
                .primary_words
                .iter()
                .chain(&decision.secondary_words)
                .any(|word| word.confidence.is_some())
    });
    vec![
        PdfDebugOcrConfidence {
            engine: "ocrs".into(),
            attempted: ocrs_attempted,
            scores_available: false,
        },
        PdfDebugOcrConfidence {
            engine: "tesseract".into(),
            attempted: tesseract_attempted,
            scores_available: tesseract_scores_available,
        },
    ]
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PdfDebugJsonlHeader {
    kind: String,
    format: String,
    version: u32,
    source_pdf: PdfDebugSource,
    screenplay: PdfDebugScreenplay,
    title_page: PdfDebugTitlePage,
    #[serde(default)]
    settings: PdfDebugRunSettings,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pdf_extraction: Option<crate::pdf_import::PdfExtractionDiagnostics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pdf_document_info: Option<PdfDocumentInfo>,
    #[serde(default = "default_import_completed")]
    import_completed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    import_error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    screenplay_body_start_page: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    page_selection: Option<PdfDebugPageSelection>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PdfDebugCorrectionRecord {
    kind: String,
    correction: PdfDebugCorrection,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct PdfDebugChangeRecord {
    kind: String,
    change: PdfDebugChange,
}

fn write_jsonl_record<T: Serialize>(output: &mut Vec<u8>, record: &T) -> Result<()> {
    serde_json::to_writer(&mut *output, record)?;
    output.push(b'\n');
    Ok(())
}

fn write_jsonl_value(output: &mut Vec<u8>, value: &serde_json::Value) -> Result<()> {
    serde_json::to_writer(&mut *output, value)?;
    output.push(b'\n');
    Ok(())
}

/// Parse a debugging bundle as data without compiling or executing its contents.
pub fn read_bundle(bytes: &[u8]) -> Result<PdfDebugBundle> {
    if bytes.len() > MAX_PDF_DEBUG_BUNDLE_BYTES {
        return Err(Error::Invalid(
            "PDF import debug bundle is too large".into(),
        ));
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|error| Error::Invalid(format!("PDF debug bundle is not UTF-8: {error}")))?;
    let first = text.trim_start().chars().next();
    let mut bundle = if first == Some('{') {
        if let Ok(legacy) = serde_json::from_str::<PdfDebugBundle>(text) {
            legacy
        } else {
            read_jsonl_bundle(text)?
        }
    } else {
        return Err(Error::Invalid(
            "PDF import debug bundles must be JSON or JSON Lines".into(),
        ));
    };
    if bundle.format != FORMAT_ID {
        return Err(Error::Invalid(
            "Not a Scrupulous PDF import debug bundle".into(),
        ));
    }
    if !(1..=FORMAT_VERSION).contains(&bundle.version) {
        return Err(Error::Invalid(format!(
            "Unsupported PDF import debug bundle version {}",
            bundle.version
        )));
    }
    if bundle.source_pdf.media_type != "application/pdf" {
        return Err(Error::Invalid("Debug bundle source is not a PDF".into()));
    }
    if bundle.version == 1 {
        bundle.settings = PdfDebugRunSettings::default();
    }
    for page in &mut bundle.pages {
        if page.line_provenance.is_empty() {
            page.line_provenance = line_provenance(page);
        }
    }
    if bundle.settings.confidence_by_engine.is_empty() {
        bundle.settings.confidence_by_engine = confidence_by_engine_from_records(&bundle.pages);
        bundle.settings.confidence_scores_available = bundle
            .settings
            .confidence_by_engine
            .iter()
            .any(|engine| engine.scores_available);
    }
    Ok(bundle)
}

fn read_jsonl_bundle(text: &str) -> Result<PdfDebugBundle> {
    let mut records = text.lines().filter(|line| !line.trim().is_empty());
    let first_line = records
        .next()
        .ok_or_else(|| Error::Invalid("PDF debug JSON Lines file is empty".into()))?;
    let first_value: serde_json::Value = serde_json::from_str(first_line)?;
    let first_kind = first_value
        .get("kind")
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default();
    let mut summary_version = None;
    let header_line = if first_kind == "summary" {
        let summary_format = first_value
            .get("format")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        let version = first_value
            .get("version")
            .and_then(serde_json::Value::as_u64)
            .and_then(|version| u32::try_from(version).ok());
        if summary_format != FORMAT_ID || version.is_none() {
            return Err(Error::Invalid("Invalid PDF debug summary record".into()));
        }
        summary_version = version;
        records.next().ok_or_else(|| {
            Error::Invalid("PDF debug summary is missing its bundle header".into())
        })?
    } else {
        first_line
    };
    let header_value: serde_json::Value = serde_json::from_str(header_line)?;
    let header: PdfDebugJsonlHeader = serde_json::from_value(header_value)?;
    if header.kind != "bundle" {
        return Err(Error::Invalid(
            "PDF debug JSON Lines file is missing its bundle header".into(),
        ));
    }
    if summary_version.is_some_and(|version| version != header.version) {
        return Err(Error::Invalid(
            "PDF debug summary and bundle versions do not match".into(),
        ));
    }
    let mut pages: Vec<PdfDebugPageRecord> = Vec::new();
    let mut corrections: Vec<PdfDebugCorrection> = Vec::new();
    let mut change_log: Vec<PdfDebugChange> = Vec::new();
    let record_number_offset = if summary_version.is_some() { 3 } else { 2 };
    for (record_index, line) in records.enumerate() {
        let mut value: serde_json::Value = serde_json::from_str(line)?;
        let kind = value
            .get("kind")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default();
        match kind {
            "page" => {
                if let Some(object) = value.as_object_mut() {
                    object.remove("kind");
                }
                pages.push(serde_json::from_value(value)?);
            }
            "correction" => {
                let record: PdfDebugCorrectionRecord = serde_json::from_value(value)?;
                corrections.push(record.correction);
            }
            "change" => {
                let record: PdfDebugChangeRecord = serde_json::from_value(value)?;
                change_log.push(record.change);
            }
            _ => {
                return Err(Error::Invalid(format!(
                    "JSON Lines record {} has unexpected kind {kind:?}",
                    record_index + record_number_offset
                )));
            }
        }
    }
    Ok(PdfDebugBundle {
        format: header.format,
        version: header.version,
        source_pdf: header.source_pdf,
        screenplay: header.screenplay,
        title_page: header.title_page,
        settings: header.settings,
        pdf_extraction: header.pdf_extraction,
        pdf_document_info: header.pdf_document_info,
        import_completed: header.import_completed,
        import_error: header.import_error,
        screenplay_body_start_page: header.screenplay_body_start_page,
        page_selection: header.page_selection,
        pages,
        corrections,
        change_log,
    })
}

/// Reopen the screenplay captured in a PDF debugging bundle, including title-page fields.
pub fn read_bundle_document(bytes: &[u8]) -> Result<Document> {
    let bundle = read_bundle(bytes)?;
    let mut document = crate::osf::read(&bundle.screenplay.xml)?;
    document.title_page = TitlePage {
        title: bundle.title_page.title,
        credit: bundle.title_page.credit,
        author: bundle.title_page.author,
        source: bundle.title_page.source,
        draft_date: bundle.title_page.draft_date,
        contact: bundle.title_page.contact,
        ..document.title_page
    };
    Ok(document)
}

/// Decode the original PDF when a legacy bundle includes its source payload.
pub fn decode_source_pdf(bundle: &PdfDebugBundle) -> Result<Vec<u8>> {
    if bundle.source_pdf.payload_omitted {
        return Err(Error::Invalid(
            "This ChatGPT-first debug bundle omits the source PDF bytes; re-import the original PDF to replay it.".into(),
        ));
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(bundle.source_pdf.data_base64.as_bytes())
        .map_err(|error| Error::Invalid(format!("Invalid embedded PDF data: {error}")))?;
    if bytes.len() != bundle.source_pdf.size_bytes {
        return Err(Error::Invalid(
            "Embedded PDF size does not match bundle metadata".into(),
        ));
    }
    Ok(bytes)
}

/// Decode an embedded page image.
pub fn decode_page_image(image: &PdfDebugImage) -> Result<Vec<u8>> {
    if image.media_type != "image/png" {
        return Err(Error::Invalid("Unsupported PDF debug image type".into()));
    }
    if image.payload_omitted {
        return Err(Error::Invalid(
            "This ChatGPT-first debug bundle omits page image bytes; use the original PDF for visual evidence.".into(),
        ));
    }
    base64::engine::general_purpose::STANDARD
        .decode(image.data_base64.as_bytes())
        .map_err(|error| Error::Invalid(format!("Invalid embedded page image data: {error}")))
}
