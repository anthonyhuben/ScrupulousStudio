//! The adapters and outcomes observed during an actual document import.
use crate::{Document, ImportFormat, Result};
use serde::Serialize;
use std::path::Path;

/// Document readers that do not have a matching ImportFormat menu choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum OtherImportAdapter {
    Native,
    AvidScript,
    Scheduling,
    ImageScan,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum ImportAdapter {
    Format(ImportFormat),
    Other(OtherImportAdapter),
}

impl From<ImportFormat> for ImportAdapter {
    fn from(format: ImportFormat) -> Self {
        Self::Format(format)
    }
}

impl From<OtherImportAdapter> for ImportAdapter {
    fn from(adapter: OtherImportAdapter) -> Self {
        Self::Other(adapter)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportBasis {
    Extension,
    Content,
    Fallback,
    Explicit,
}

#[derive(Debug, Serialize)]
pub struct ImportAttempt {
    pub adapter: ImportAdapter,
    pub basis: ImportBasis,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportProbeMode {
    Path,
    Content,
    Adaptive,
    Explicit(ImportAdapter),
}

pub struct ImportProbe {
    pub attempts: Vec<ImportAttempt>,
    pub result: Result<Document>,
}

/// Runs the chosen import path and records the adapters it tries. An attempt can
/// succeed at parsing before the completed document fails model validation.
pub fn probe(path: &Path, bytes: &[u8], mode: ImportProbeMode) -> ImportProbe {
    let mut attempts = Vec::new();
    let mut trace = ImportTrace {
        attempts: Some(&mut attempts),
        ..ImportTrace::default()
    };
    let result = match mode {
        ImportProbeMode::Path => crate::check_import_size(bytes, crate::max_input_bytes(path))
            .and_then(|()| crate::decode_document(path, bytes, &mut trace)),
        ImportProbeMode::Content => crate::sniff_document_traced(bytes, None, &mut trace),
        ImportProbeMode::Adaptive => crate::check_import_size(bytes, crate::MAX_PDF_IMPORT_BYTES)
            .and_then(|()| {
                crate::decode_adaptive_document(path, bytes, true, |_| true, &mut trace)
            }),
        ImportProbeMode::Explicit(adapter) => {
            let result = match adapter {
                ImportAdapter::Format(format) => crate::read_selected_format(format, bytes, false),
                ImportAdapter::Other(adapter) => {
                    use OtherImportAdapter::*;
                    let read_text = |read: fn(&str) -> Result<Document>| {
                        crate::check_import_size(bytes, crate::MAX_FILE_BYTES)?;
                        read(&crate::decode_text(bytes))
                    };
                    match adapter {
                        ImageScan => crate::png_import::read_adaptive_image(bytes),
                        Native => crate::decode_native_document(bytes),
                        AvidScript => read_text(crate::avid::read),
                        Scheduling => read_text(crate::scheduling::read),
                    }
                }
            };
            trace.attempt(ImportBasis::Explicit, adapter, result)
        }
    }
    .and_then(|document| crate::finish_import_selected(document, bytes, trace.selected));
    ImportProbe { attempts, result }
}

#[derive(Default)]
pub(super) struct ImportTrace<'a> {
    attempts: Option<&'a mut Vec<ImportAttempt>>,
    pub(super) selected: Option<ImportAdapter>,
}

impl ImportTrace<'_> {
    pub(super) fn attempt<T>(
        &mut self,
        basis: ImportBasis,
        adapter: impl Into<ImportAdapter>,
        result: Result<T>,
    ) -> Result<T> {
        let adapter = adapter.into();
        if result.is_ok() {
            self.selected = Some(adapter);
        }
        if let Some(attempts) = &mut self.attempts {
            attempts.push(ImportAttempt {
                adapter,
                basis,
                error: result.as_ref().err().map(ToString::to_string),
            });
        }
        result
    }
}
