use crate::pdf_import::{
    PdfDocumentInfo, PdfImportOutputElement, PdfImportStage, PdfScanOrientationAttempt,
    PdfScanRecognition, PdfScanRowDecision, PdfScreenplayPageStatus,
};
use scrupulous_studio_doc::TitlePage;
use serde::{Deserialize, Serialize};

pub const FORMAT_ID: &str = "org.scrupulous.pdf-import-debug";
pub const FORMAT_VERSION: u32 = 13;
pub const MAX_PDF_DEBUG_BUNDLE_BYTES: usize = 1024 * 1024 * 1024;

/// One page of import evidence captured from the OCR pipeline.
#[derive(Clone, Debug, Default)]
pub struct PdfDebugPage {
    /// One-based source PDF page number.
    pub page_number: usize,
    /// Text recovered from the PDF's selectable text layer, before OCR and merging.
    pub pdf_text_lines: Vec<PdfDebugLine>,
    /// Text emitted by scanned-page OCR before it is merged with PDF text.
    pub ocr_lines: Vec<PdfDebugLine>,
    /// Final recognized text lines and positions emitted for the page.
    pub lines: Vec<PdfDebugLine>,
    /// Input to title extraction and screenplay classification, after cross-page cleanup.
    pub layout_ready_lines: Option<Vec<PdfDebugLine>>,
    pub scan_recognition: Option<PdfScanRecognition>,
    /// Primary and secondary word hypotheses plus the row-level choice evidence.
    pub scan_row_decisions: Vec<PdfScanRowDecision>,
    /// Original decoded page raster before contrast, cleanup, orientation, and deskew.
    pub source_image: Option<PdfDebugImage>,
    /// Upright, contrast-normalized raster supplied to OCR row and tile passes.
    pub ocr_image: Option<PdfDebugImage>,
    /// Scores and word-readability measurements for every attempted page orientation.
    pub orientation_attempts: Vec<PdfScanOrientationAttempt>,
    /// Every recognition text snapshot, including cumulative row/tile pass updates.
    pub recognition_observations: Vec<PdfDebugTextObservation>,
    /// Stage transitions in the order observed on this page.
    pub stage_history: Vec<PdfImportStage>,
    /// Whether recognition and text extraction emitted the page-finished event.
    pub page_finished: bool,
    /// Errors encountered while preserving optional debug evidence.
    pub capture_errors: Vec<String>,
    pub body_page_status: Option<PdfScreenplayPageStatus>,
    pub imported_elements: Vec<PdfImportOutputElement>,
    pub screenplay_body_start_page: Option<usize>,
    /// Width and height of the captured image in PDF points.
    pub page_size_points: Option<(f32, f32)>,
    /// OCR raster dimensions and correction selected after scan cleanup.
    pub ocr_image_dimensions: Option<(u32, u32)>,
    pub declared_rotation_degrees: Option<i32>,
    pub ocr_rotation_degrees: i32,
    /// Large, round components removed from the outer page margins before OCR.
    pub removed_margin_punch_holes: usize,
}

#[derive(Clone, Debug)]
pub struct PdfDebugTextObservation {
    pub stage: PdfImportStage,
    /// OCR region in normalized page coordinates, when a row or tile was recognized.
    pub region: Option<[f32; 4]>,
    pub completed: usize,
    pub total: usize,
    pub final_text: bool,
    pub lines: Vec<PdfDebugLine>,
}

/// A final recognized PDF line in page-point coordinates.
#[derive(Clone, Debug)]
pub struct PdfDebugLine {
    pub text: String,
    pub x: f32,
    pub y: f32,
}

/// In-memory model for PDF debug captures. Legacy versions may contain Base64 payloads.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PdfDebugBundle {
    pub format: String,
    pub version: u32,
    pub source_pdf: PdfDebugSource,
    pub screenplay: PdfDebugScreenplay,
    pub title_page: PdfDebugTitlePage,
    #[serde(default)]
    pub settings: PdfDebugRunSettings,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pdf_extraction: Option<crate::pdf_import::PdfExtractionDiagnostics>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pdf_document_info: Option<PdfDocumentInfo>,
    #[serde(default = "default_import_completed")]
    pub import_completed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub import_error: Option<String>,
    /// One-based page where body paragraph assembly began, when the stage was reached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screenplay_body_start_page: Option<usize>,
    /// Present when a CLI request captured only selected pages from a full import.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_selection: Option<PdfDebugPageSelection>,
    pub pages: Vec<PdfDebugPageRecord>,
    /// Human-authored corrections recorded after extraction. These are kept separately from
    /// OCR evidence and the imported screenplay so they never silently rewrite the import.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corrections: Vec<PdfDebugCorrection>,
    /// Append-only history of correction additions, edits, and removals.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub change_log: Vec<PdfDebugChange>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PdfDebugPageSelection {
    /// Total number of pages in the source PDF.
    pub source_page_count: usize,
    /// One-based pages whose detailed OCR and layout evidence is present in this bundle.
    pub selected_page_numbers: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PdfDebugCorrectionCategory {
    TextRecognition,
    LineClassification,
    ParagraphAssembly,
    PageBoundary,
    TitlePageMetadata,
    Other,
}

impl PdfDebugCorrectionCategory {
    pub const ALL: [Self; 6] = [
        Self::TextRecognition,
        Self::LineClassification,
        Self::ParagraphAssembly,
        Self::PageBoundary,
        Self::TitlePageMetadata,
        Self::Other,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::TextRecognition => "Text recognition / OCR",
            Self::LineClassification => "Line classification",
            Self::ParagraphAssembly => "Paragraph assembly",
            Self::PageBoundary => "Page boundary / page number",
            Self::TitlePageMetadata => "Title-page metadata",
            Self::Other => "Other",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PdfDebugCorrection {
    pub id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_number: Option<usize>,
    pub category: PdfDebugCorrectionCategory,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub incorrect_import: String,
    pub expected_result: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub details: String,
    pub created_at_unix_ms: u64,
    pub updated_at_unix_ms: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub created_at_utc: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub updated_at_utc: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PdfDebugChangeAction {
    CorrectionAdded,
    CorrectionUpdated,
    CorrectionRemoved,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PdfDebugChange {
    pub sequence: u64,
    pub recorded_at_unix_ms: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub recorded_at_utc: String,
    pub action: PdfDebugChangeAction,
    pub correction_id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<PdfDebugCorrection>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<PdfDebugCorrection>,
}

pub(super) fn default_import_completed() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PdfDebugRunSettings {
    pub formats_package_version: String,
    pub architecture: String,
    pub operating_system: String,
    pub primary_ocr_engine: String,
    pub optional_secondary_ocr_engine: String,
    pub language: String,
    pub maximum_dpi: u32,
    pub maximum_source_pdf_bytes: usize,
    pub maximum_debug_bundle_bytes: usize,
    pub maximum_ocr_pixels: u64,
    pub maximum_image_dimension: u32,
    /// True when at least one attempted OCR engine exposes confidence scores.
    pub confidence_scores_available: bool,
    /// Confidence availability by OCR engine. Some runs score only the secondary engine.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub confidence_by_engine: Vec<PdfDebugOcrConfidence>,
    pub preprocessing_steps: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PdfDebugOcrConfidence {
    pub engine: String,
    pub attempted: bool,
    pub scores_available: bool,
}

impl Default for PdfDebugRunSettings {
    fn default() -> Self {
        Self {
            formats_package_version: env!("CARGO_PKG_VERSION").into(),
            architecture: std::env::consts::ARCH.into(),
            operating_system: std::env::consts::OS.into(),
            primary_ocr_engine: "ocrs 0.14 with rten and bundled ONNX models".into(),
            optional_secondary_ocr_engine: "Tesseract, when available on desktop".into(),
            language: "English".into(),
            maximum_dpi: 300,
            maximum_source_pdf_bytes: crate::MAX_PDF_IMPORT_BYTES,
            maximum_debug_bundle_bytes: MAX_PDF_DEBUG_BUNDLE_BYTES,
            maximum_ocr_pixels: 12_000_000,
            maximum_image_dimension: 7_000,
            confidence_scores_available: false,
            confidence_by_engine: Vec::new(),
            preprocessing_steps: vec![
                "contrast improvement".into(),
                "margin punch-hole removal".into(),
                "speck removal".into(),
                "deskew".into(),
                "orientation selection".into(),
                "OCR line and mark cleanup".into(),
            ],
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PdfDebugSource {
    pub filename: String,
    pub size_bytes: usize,
    pub media_type: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub path: String,
    /// True only for legacy/debug bundles that omit the original PDF payload.
    #[serde(default)]
    pub payload_omitted: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub data_base64: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PdfDebugScreenplay {
    pub format: String,
    pub xml: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PdfDebugTitlePage {
    pub title: String,
    pub credit: String,
    pub author: String,
    pub source: String,
    pub draft_date: String,
    pub contact: String,
}

impl From<&TitlePage> for PdfDebugTitlePage {
    fn from(title_page: &TitlePage) -> Self {
        Self {
            title: title_page.title.clone(),
            credit: title_page.credit.clone(),
            author: title_page.author.clone(),
            source: title_page.source.clone(),
            draft_date: title_page.draft_date.clone(),
            contact: title_page.contact.clone(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PdfDebugPageRecord {
    pub page_number: usize,
    pub page_width_points: f32,
    pub page_height_points: f32,
    pub ocr_image_width_px: u32,
    pub ocr_image_height_px: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub declared_rotation_degrees: Option<i32>,
    pub ocr_rotation_degrees: i32,
    pub removed_margin_punch_holes: usize,
    pub pdf_text_layer_lines: Vec<PdfDebugEvidenceLine>,
    pub ocr_recognized_lines: Vec<PdfDebugEvidenceLine>,
    pub extracted_lines: Vec<PdfDebugEvidenceLine>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout_ready_lines: Option<Vec<PdfDebugEvidenceLine>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scan_recognition: Option<PdfScanRecognition>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scan_row_decisions: Vec<PdfScanRowDecision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_image: Option<PdfDebugImage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ocr_image: Option<PdfDebugImage>,
    #[serde(default)]
    pub orientation_attempts: Vec<PdfScanOrientationAttempt>,
    #[serde(default)]
    pub recognition_observations: Vec<PdfDebugTextObservationRecord>,
    #[serde(default)]
    pub stage_history: Vec<PdfImportStage>,
    #[serde(default)]
    pub page_finished: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capture_errors: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_page_status: Option<PdfScreenplayPageStatus>,
    #[serde(default)]
    pub imported_elements: Vec<PdfImportOutputElement>,
    /// Links the captured text at each stage to matching text at the next stage.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub line_provenance: Vec<PdfDebugLineProvenance>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screenplay_body_start_page: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<PdfDebugImage>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PdfDebugLineStage {
    PdfTextLayer,
    OcrRecognized,
    Extracted,
    LayoutReady,
    ScreenplayElements,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PdfDebugLineDisposition {
    ExactTextMatch,
    NormalizedTextMatch,
    MergedOrRewritten,
    MissingAtNextStage,
    OutsideScreenplayBody,
}

/// Best-effort text and position match between adjacent captured import stages.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PdfDebugLineProvenance {
    pub source_stage: PdfDebugLineStage,
    /// One-based index in the source stage array.
    pub source_line_index: usize,
    pub target_stage: PdfDebugLineStage,
    /// One-based indices in the target stage array, when the target is a line stage.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub target_line_indices: Vec<usize>,
    /// Paragraph IDs in the screenplay output when the target is screenplay assembly.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub target_element_ids: Vec<u64>,
    pub disposition: PdfDebugLineDisposition,
    /// Stage-boundary explanation when no corresponding text was found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PdfDebugEvidenceLine {
    /// Capture stage; this is not the final screenplay element classification.
    #[serde(default)]
    pub kind: String,
    pub text: String,
    #[serde(serialize_with = "serialize_rounded_coordinate")]
    pub x: f32,
    #[serde(serialize_with = "serialize_rounded_coordinate")]
    pub y: f32,
    /// The current primary OCR engine does not expose line-level confidence values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f32>,
    /// One-based physical lines in `screenplay.xml`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub xml_line_numbers: Vec<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PdfDebugImage {
    /// Suggested extraction path for tools that materialize the embedded PNG bytes.
    #[serde(default)]
    pub path: String,
    pub media_type: String,
    #[serde(default)]
    pub stage: String,
    #[serde(default)]
    pub width_px: u32,
    #[serde(default)]
    pub height_px: u32,
    pub page_width_points: f32,
    pub page_height_points: f32,
    /// One-based physical lines in `screenplay.xml` associated with this page.
    pub xml_line_numbers: Vec<usize>,
    /// True when image metadata is kept but the PNG payload is omitted.
    #[serde(default)]
    pub payload_omitted: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub data_base64: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PdfDebugTextObservationRecord {
    pub stage: PdfImportStage,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<[f32; 4]>,
    pub completed: usize,
    pub total: usize,
    pub final_text: bool,
    pub lines: Vec<PdfDebugEvidenceLine>,
}

fn serialize_rounded_coordinate<S>(
    value: &f32,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error>
where
    S: serde::Serializer,
{
    let rounded = (*value as f64 * 10.0).round() / 10.0;
    serializer.serialize_f64(rounded)
}
