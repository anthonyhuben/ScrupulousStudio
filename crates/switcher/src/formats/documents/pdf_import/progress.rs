//! Borrowed import observations. Preview work is skipped unless a caller subscribes.
use super::model::LineFragment;
use crate::{Error, Result};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PdfImportStage {
    #[default]
    ReadingPdf,
    ReadingText,
    PreparingScan,
    RecognizingText,
    CheckingOrientation,
    ReadingLines,
    RefiningText,
    AssemblingScreenplay,
}

impl PdfImportStage {
    pub fn label(self) -> &'static str {
        match self {
            Self::ReadingPdf => "Reading PDF",
            Self::ReadingText => "Extracting page text",
            Self::PreparingScan => "Preparing page scan",
            Self::RecognizingText => "Recognizing text",
            Self::CheckingOrientation => "Checking page orientation",
            Self::ReadingLines => "Reading text lines",
            Self::RefiningText => "Refining extracted text",
            Self::AssemblingScreenplay => "Preparing screenplay",
        }
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PdfPreviewLine {
    pub text: String,
    /// Position in the upright page's PDF-point coordinates.
    pub x: f32,
    pub y: f32,
}

/// Measurements for the OCR pass chosen on a scanned page.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct PdfScanRecognition {
    pub deskew_degrees: f32,
    pub full_page_words: usize,
    pub row_regions: usize,
    pub secondary_words: usize,
    pub refined_regions: usize,
    pub selected_pass: PdfScanPass,
}

/// Word-level alternatives and selection evidence for one OCR row. These deliberately
/// retain rejected text as well as the chosen reading so import defects are diagnosable.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PdfScanRowDecision {
    pub row_index: usize,
    pub selection_stage: String,
    pub candidate_engine: String,
    /// Bounds in pixels of the preprocessed OCR raster.
    pub bounds_pixels: [u32; 4],
    pub primary_words: Vec<PdfScanWordEvidence>,
    pub secondary_words: Vec<PdfScanWordEvidence>,
    pub superseded_unassigned_primary_words: Vec<PdfScanWordEvidence>,
    pub primary_score: usize,
    pub secondary_score: usize,
    pub primary_known_characters: usize,
    pub secondary_known_characters: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_mean_confidence: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub secondary_mean_confidence: Option<f32>,
    pub candidate_same_ink: bool,
    pub candidate_enough_text: bool,
    pub candidate_score_gate: bool,
    #[serde(default)]
    pub candidate_confidence_override: bool,
    pub candidate_selected: bool,
    pub decision_reason: String,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PdfScanWordEvidence {
    pub text: String,
    /// Bounds in upright page PDF-point coordinates.
    pub bounds_points: [f32; 4],
    pub baseline_points: f32,
    /// Tesseract confidence, when the secondary engine provides it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f32>,
}

/// OCR quality measurements for an orientation considered before choosing the page reading frame.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct PdfScanOrientationAttempt {
    pub rotation_degrees: i32,
    pub deskew_degrees: f32,
    pub characters: usize,
    pub known_characters: usize,
    pub known_words: usize,
    pub score: usize,
    pub selected: bool,
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PdfScreenplayPageStatus {
    BeforeBodyStart,
    FrontMatter,
    Body,
}

/// A paragraph emitted by screenplay assembly, tied to its exact source page.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PdfImportOutputElement {
    pub id: u64,
    pub kind: String,
    pub text: String,
    pub scene_number: Option<String>,
    pub omitted: bool,
    pub dual: bool,
    pub continued_from_previous_page: bool,
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PdfScanPass {
    FullPage,
    RefinedRows,
    Tiles,
}

/// Returning false from an observer stops import at the next observation. Images and
/// lines are borrowed only for this call; subscribers choose their own bounded storage.
pub enum PdfImportEvent<'a> {
    PageStarted {
        index: usize,
        total: usize,
        declared_rotation_degrees: i32,
        width: f32,
        height: f32,
    },
    Stage(PdfImportStage),
    PageImage {
        pixels: &'a [u8],
        width: u32,
        height: u32,
        page_width: f32,
        page_height: f32,
    },
    ScanPrepared {
        width: u32,
        height: u32,
        rotation_degrees: i32,
        removed_margin_punch_holes: usize,
    },
    Text {
        lines: &'a [PdfPreviewLine],
        /// Current recognition region in normalized page coordinates.
        region: Option<[f32; 4]>,
        completed: usize,
        total: usize,
        final_text: bool,
    },
    ScanRecognition(PdfScanRecognition),
    ScanRowDecisions(&'a [PdfScanRowDecision]),
    OrientationAttempts(&'a [PdfScanOrientationAttempt]),
    ScreenplayBodyStart {
        page_index: usize,
    },
    ScreenplayPage {
        index: usize,
        status: PdfScreenplayPageStatus,
        elements: &'a [PdfImportOutputElement],
    },
    /// Text after document-wide cleanup, in source page order, before classification.
    LayoutReady {
        index: usize,
        lines: &'a [PdfPreviewLine],
    },
    PageFinished,
}

type Observer<'a> = dyn for<'event> FnMut(PdfImportEvent<'event>) -> bool + 'a;

#[derive(Default)]
pub(super) struct ImportProgress<'a> {
    pub(super) pages: Option<&'a mut dyn FnMut(usize, usize)>,
    pub(super) observer: Option<&'a mut Observer<'a>>,
}

impl ImportProgress<'_> {
    pub(super) fn enabled(&self) -> bool {
        self.observer.is_some()
    }

    pub(super) fn emit(&mut self, event: PdfImportEvent<'_>) -> Result<()> {
        if self
            .observer
            .as_mut()
            .is_some_and(|observer| !observer(event))
        {
            return Err(Error::Invalid("PDF import cancelled".into()));
        }
        Ok(())
    }

    pub(super) fn page(
        &mut self,
        index: usize,
        total: usize,
        width: f32,
        height: f32,
        declared_rotation_degrees: i32,
    ) -> Result<()> {
        if let Some(pages) = &mut self.pages {
            pages(index, total);
        }
        self.emit(PdfImportEvent::PageStarted {
            index,
            total,
            declared_rotation_degrees,
            width,
            height,
        })
    }

    pub(super) fn stage(&mut self, stage: PdfImportStage) -> Result<()> {
        self.emit(PdfImportEvent::Stage(stage))
    }

    pub(super) fn image(&mut self, image: &image::GrayImage, points: (f32, f32)) -> Result<()> {
        self.emit(PdfImportEvent::PageImage {
            pixels: image.as_raw(),
            width: image.width(),
            height: image.height(),
            page_width: points.0,
            page_height: points.1,
        })
    }

    pub(super) fn scan_prepared(
        &mut self,
        image: &image::GrayImage,
        rotation_degrees: i32,
        removed_margin_punch_holes: usize,
    ) -> Result<()> {
        self.emit(PdfImportEvent::ScanPrepared {
            width: image.width(),
            height: image.height(),
            rotation_degrees,
            removed_margin_punch_holes,
        })
    }

    pub(super) fn orientation_attempts(
        &mut self,
        attempts: &[PdfScanOrientationAttempt],
    ) -> Result<()> {
        self.emit(PdfImportEvent::OrientationAttempts(attempts))
    }

    pub(super) fn screenplay_body_start(&mut self, page_index: usize) -> Result<()> {
        self.emit(PdfImportEvent::ScreenplayBodyStart { page_index })
    }

    pub(super) fn screenplay_page(
        &mut self,
        index: usize,
        status: PdfScreenplayPageStatus,
        elements: &[PdfImportOutputElement],
    ) -> Result<()> {
        self.emit(PdfImportEvent::ScreenplayPage {
            index,
            status,
            elements,
        })
    }

    pub(super) fn text(
        &mut self,
        lines: &[LineFragment],
        region: Option<[f32; 4]>,
        completed: usize,
        total: usize,
        final_text: bool,
    ) -> Result<()> {
        if !self.enabled() {
            return Ok(());
        }
        let preview = preview_lines(lines);
        self.emit(PdfImportEvent::Text {
            lines: &preview,
            region,
            completed,
            total,
            final_text,
        })
    }

    pub(super) fn layout_ready(&mut self, pages: &[Vec<LineFragment>]) -> Result<()> {
        if self.enabled() {
            for (index, lines) in pages.iter().enumerate() {
                self.emit(PdfImportEvent::LayoutReady {
                    index,
                    lines: &preview_lines(lines),
                })?;
            }
        }
        Ok(())
    }

    pub(super) fn extracted(&mut self, total: usize) -> Result<()> {
        if let Some(pages) = &mut self.pages {
            pages(total, total);
        }
        self.stage(PdfImportStage::AssemblingScreenplay)
    }
}

fn preview_lines(lines: &[LineFragment]) -> Vec<PdfPreviewLine> {
    lines
        .iter()
        .map(|line| PdfPreviewLine {
            text: line.text.clone(),
            x: line.min_x,
            y: line.y,
        })
        .collect()
}
