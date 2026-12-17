//! The adapters and outcomes observed during an actual document import.
use crate::{AdaptiveImportStage, Document, ImportFormat, Result};
use serde::Serialize;
use std::{collections::BTreeMap, path::Path};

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ImportFailureStage {
    InputLimit,
    Decode,
    Normalization,
    Validation,
}

#[derive(Debug, Serialize)]
pub struct ClassificationChange {
    pub before: &'static str,
    pub after: &'static str,
    pub count: usize,
}

#[derive(Debug, Default, Serialize)]
pub struct ImportFinalization {
    pub ran_emphasis_recovery: bool,
    pub ran_screenplay_classification: bool,
    pub classification_changes: Vec<ClassificationChange>,
    pub ran_ellipsis_normalization: bool,
    pub removed_redundant_cuts: usize,
    #[serde(skip)]
    pub(super) validation_started: bool,
}

impl ImportFinalization {
    pub(super) fn record_classification(
        &mut self,
        before: Vec<scrupulous_studio_doc::Element>,
        document: &Document,
    ) {
        let mut counts = BTreeMap::new();
        for (old, paragraph) in before.into_iter().zip(&document.paragraphs) {
            if old != paragraph.kind {
                *counts
                    .entry((old.label(), paragraph.kind.label()))
                    .or_default() += 1;
            }
        }
        self.classification_changes = counts
            .into_iter()
            .map(|((before, after), count)| ClassificationChange {
                before,
                after,
                count,
            })
            .collect();
    }
}

#[derive(Debug, Serialize)]
pub struct AdaptiveTextSignals {
    pub markdown: bool,
    pub fountain: bool,
    pub formatted_screenplay: bool,
    pub avid_script: bool,
    pub timed_text: bool,
}

pub struct ImportProbe {
    pub attempts: Vec<ImportAttempt>,
    pub parsed_adapter: Option<ImportAdapter>,
    pub adaptive_stages: Vec<AdaptiveImportStage>,
    pub adaptive_text_signals: Option<AdaptiveTextSignals>,
    pub finalization: Option<ImportFinalization>,
    pub failure_stage: Option<ImportFailureStage>,
    pub result: Result<Document>,
}

/// Runs the chosen import path and records the adapters it tries. An attempt can
/// succeed at parsing before the completed document fails model validation.
pub fn probe(path: &Path, bytes: &[u8], mode: ImportProbeMode) -> ImportProbe {
    use ImportFailureStage::*;
    let limit = match mode {
        ImportProbeMode::Path => Some(crate::max_input_bytes(path)),
        ImportProbeMode::Adaptive => Some(crate::MAX_PDF_IMPORT_BYTES),
        _ => None,
    };
    if let Some(limit) = limit
        && let Err(error) = crate::check_import_size(bytes, limit)
    {
        return ImportProbe {
            attempts: Vec::new(),
            parsed_adapter: None,
            adaptive_stages: Vec::new(),
            adaptive_text_signals: None,
            finalization: None,
            failure_stage: Some(InputLimit),
            result: Err(error),
        };
    }
    let mut attempts = Vec::new();
    let mut adaptive_stages = Vec::new();
    let mut adaptive_text_signals = None;
    let mut trace = ImportTrace {
        attempts: Some(&mut attempts),
        adaptive_text_signals: Some(&mut adaptive_text_signals),
        ..ImportTrace::default()
    };
    let decoded = match mode {
        ImportProbeMode::Path => crate::decode_document(path, bytes, &mut trace),
        ImportProbeMode::Content => crate::sniff_document_traced(bytes, None, &mut trace),
        ImportProbeMode::Adaptive => crate::decode_adaptive_document(
            path,
            bytes,
            true,
            |stage| {
                if adaptive_stages.last() != Some(&stage) {
                    adaptive_stages.push(stage);
                }
                true
            },
            &mut trace,
        ),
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
    };
    let parsed_adapter = trace.selected;
    let mut finalization = None;
    let result = decoded.and_then(|mut document| {
        if matches!(mode, ImportProbeMode::Path | ImportProbeMode::Adaptive)
            && path != Path::new("-")
        {
            crate::markup::set_include_directory(&mut document, path);
        }
        crate::finish_import_traced(
            document,
            bytes,
            parsed_adapter,
            Some(finalization.insert(ImportFinalization::default())),
        )
    });
    let failure_stage = result.as_ref().err().map(|_| match &finalization {
        None => Decode,
        Some(record) if record.validation_started => Validation,
        Some(_) => Normalization,
    });
    ImportProbe {
        attempts,
        parsed_adapter,
        adaptive_stages,
        adaptive_text_signals,
        finalization,
        failure_stage,
        result,
    }
}

#[derive(Default)]
pub(super) struct ImportTrace<'a> {
    attempts: Option<&'a mut Vec<ImportAttempt>>,
    pub(super) adaptive_text_signals: Option<&'a mut Option<AdaptiveTextSignals>>,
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
