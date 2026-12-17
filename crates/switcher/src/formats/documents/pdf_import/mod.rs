//! Screenplay PDF text extraction and import adapter.
mod audit;
mod content_stream;
mod diagnostics;
mod fonts;
mod import;
mod line_layout;
mod model;
mod ocr;
mod pdf_structure;
mod progress;
mod screenplay;
mod source;
mod text_quality;
mod title_page;

pub use audit::{PdfAuditedPage, PdfAuditedText, PdfImportAudit};
pub use diagnostics::{PdfExtractionDiagnostics, extraction_diagnostics, page_count};
pub use import::{
    read, read_text_layer, read_with_page_count, read_with_progress, read_with_updates,
};
pub use progress::{
    PdfImportEvent, PdfImportOutputElement, PdfImportStage, PdfPreviewLine,
    PdfScanOrientationAttempt, PdfScanPass, PdfScanRecognition, PdfScanRowDecision,
    PdfScanWordEvidence, PdfScreenplayPageStatus,
};
pub(crate) use title_page::pdf_info::PdfDocumentInfo;

/// Initialize the bundled OCR engine before importing scanned pages.
pub fn prepare_ocr_engine() -> crate::Result<()> {
    ocr::prepare_engine()
}

pub(crate) fn pdf_document_info_diagnostics(bytes: &[u8]) -> Option<PdfDocumentInfo> {
    let payload = pdf_structure::pdf_payload(bytes)?;
    let objects = pdf_structure::index_objects(payload);
    title_page::read_pdf_document_info(payload, &objects)
}

#[cfg(test)]
use content_stream::*;
#[cfg(test)]
use fonts::*;
#[cfg(test)]
use line_layout::*;
#[cfg(test)]
use model::*;
#[cfg(test)]
use pdf_structure::*;
#[cfg(test)]
use screenplay::*;
#[cfg(test)]
use scrupulous_studio_doc::{Document, Element, TextStyle};
#[cfg(test)]
use std::collections::BTreeMap;
#[cfg(test)]
use title_page::*;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
