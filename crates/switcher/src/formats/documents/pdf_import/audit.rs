//! Counts the evidence emitted by the live importer without retaining page text or images.
use super::progress::{PdfImportEvent, PdfImportStage, PdfPreviewLine, PdfScreenplayPageStatus};
use super::text_quality::{assess_text, fragment_only_lines};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Default, Serialize)]
pub struct PdfImportAudit {
    pub source_page_count: Option<usize>,
    pub screenplay_body_start_page: Option<usize>,
    pub last_stage: Option<PdfImportStage>,
    pub pages: Vec<PdfAuditedPage>,
}

#[derive(Default, Serialize)]
pub struct PdfAuditedPage {
    pub page: usize,
    pub declared_rotation_degrees: i32,
    pub native_text: Option<PdfAuditedText>,
    pub ocr_text: Option<PdfAuditedText>,
    pub selected_text: Option<PdfAuditedText>,
    pub layout_text: Option<PdfAuditedText>,
    pub ocr_attempted: bool,
    pub extraction_completed: bool,
    pub screenplay_status: Option<PdfScreenplayPageStatus>,
    pub output_elements: BTreeMap<String, usize>,
    pub continued_elements: usize,
    pub scene_heading_candidates: usize,
    pub findings: Vec<&'static str>,
}

#[derive(Serialize)]
pub struct PdfAuditedText {
    pub lines: usize,
    pub non_whitespace_characters: usize,
    pub replacement_characters: usize,
    pub suspicious: bool,
    pub only_short_fragments: bool,
}

impl PdfAuditedText {
    fn from_lines(lines: &[PdfPreviewLine]) -> Self {
        let text = lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let mut result = Self {
            lines: lines.len(),
            non_whitespace_characters: 0,
            replacement_characters: 0,
            suspicious: assess_text(&text).is_suspicious(),
            only_short_fragments: fragment_only_lines(lines.iter().map(|line| line.text.as_str())),
        };
        for character in text.chars() {
            result.non_whitespace_characters += usize::from(!character.is_whitespace());
            result.replacement_characters += usize::from(character == '\u{fffd}');
        }
        result
    }
}

impl PdfImportAudit {
    /// Run the normal PDF import and retain observations even when it fails.
    pub fn read(bytes: &[u8]) -> (Self, crate::Result<scrupulous_studio_doc::Document>) {
        let mut audit = Self::default();
        let result = super::read_with_updates(bytes, |event| {
            audit.observe(event);
            true
        })
        .and_then(|(document, page_count)| {
            audit.source_page_count = page_count;
            crate::finish_import(document, bytes)
        });
        (audit, result)
    }

    fn observe(&mut self, event: PdfImportEvent<'_>) {
        match event {
            PdfImportEvent::PageStarted {
                index,
                total,
                declared_rotation_degrees,
                ..
            } => {
                self.source_page_count = Some(total);
                self.pages.push(PdfAuditedPage {
                    page: index + 1,
                    declared_rotation_degrees,
                    ..Default::default()
                });
            }
            PdfImportEvent::Stage(stage) => {
                self.last_stage = Some(stage);
                if matches!(
                    stage,
                    PdfImportStage::PreparingScan | PdfImportStage::RecognizingText
                ) && let Some(page) = self.pages.last_mut()
                {
                    page.ocr_attempted = true;
                }
            }
            PdfImportEvent::Text {
                lines,
                region: None,
                final_text,
                ..
            } => {
                if let Some(page) = self.pages.last_mut() {
                    if final_text {
                        page.selected_text = Some(PdfAuditedText::from_lines(lines));
                    } else if self.last_stage == Some(PdfImportStage::ReadingText) {
                        page.native_text = Some(PdfAuditedText::from_lines(lines));
                    } else if self.last_stage == Some(PdfImportStage::RefiningText) {
                        page.ocr_text = Some(PdfAuditedText::from_lines(lines));
                    }
                }
            }
            PdfImportEvent::PageFinished => {
                if let Some(page) = self.pages.last_mut() {
                    page.extraction_completed = true;
                }
            }
            PdfImportEvent::LayoutReady { index, lines } => {
                if let Some(page) = self.pages.get_mut(index) {
                    page.layout_text = Some(PdfAuditedText::from_lines(lines));
                    page.scene_heading_candidates = lines
                        .iter()
                        .filter(|line| super::screenplay::is_scene_heading(&line.text))
                        .count();
                }
            }
            PdfImportEvent::ScreenplayBodyStart { page_index } => {
                self.screenplay_body_start_page = Some(page_index + 1);
            }
            PdfImportEvent::ScreenplayPage {
                index,
                status,
                elements,
            } => {
                if let Some(page) = self.pages.get_mut(index) {
                    page.screenplay_status = Some(status);
                    for item in elements {
                        *page.output_elements.entry(item.kind.clone()).or_default() += 1;
                        page.continued_elements += usize::from(item.continued_from_previous_page);
                    }
                }
            }
            _ => {}
        }
    }

    /// Summarize discrepancies after a full or failed import. Some findings, such as
    /// an empty text layer on a blank cover, are useful evidence without implying lost text.
    pub fn summarize(&mut self) -> BTreeMap<&'static str, usize> {
        let mut totals = BTreeMap::new();
        for page in &mut self.pages {
            page.findings = [
                (
                    "no_native_text",
                    page.native_text
                        .as_ref()
                        .is_some_and(|text| text.lines == 0),
                ),
                (
                    "suspect_native_text",
                    page.native_text
                        .as_ref()
                        .is_some_and(|text| text.suspicious),
                ),
                (
                    "suspect_selected_text",
                    page.selected_text
                        .as_ref()
                        .is_some_and(|text| text.suspicious),
                ),
                (
                    "ocr_returned_no_text",
                    page.ocr_attempted && page.ocr_text.is_none() && page.extraction_completed,
                ),
                (
                    "fragmented_ocr_candidate",
                    page.ocr_text
                        .as_ref()
                        .is_some_and(|text| text.only_short_fragments),
                ),
                (
                    "no_selected_text",
                    page.extraction_completed
                        && page
                            .selected_text
                            .as_ref()
                            .is_none_or(|text| text.lines == 0),
                ),
                (
                    "body_text_without_elements",
                    matches!(page.screenplay_status, Some(PdfScreenplayPageStatus::Body))
                        && page.output_elements.is_empty()
                        && page
                            .layout_text
                            .as_ref()
                            .is_some_and(|text| text.non_whitespace_characters >= 80),
                ),
                (
                    "scene_candidates_without_scene_headings",
                    matches!(page.screenplay_status, Some(PdfScreenplayPageStatus::Body))
                        && page.scene_heading_candidates != 0
                        && !page.output_elements.contains_key("Scene Heading"),
                ),
                ("extraction_incomplete", !page.extraction_completed),
            ]
            .into_iter()
            .filter_map(|(finding, matched)| matched.then_some(finding))
            .collect();
            for &finding in &page.findings {
                *totals.entry(finding).or_default() += 1;
            }
        }
        totals
    }
}
