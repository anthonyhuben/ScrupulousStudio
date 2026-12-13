use super::{PdfDebugImage, PdfDebugTextObservation};
use super::{PdfDebugLine, PdfDebugPage};
use crate::pdf_import::{PdfImportEvent, PdfImportStage, PdfPreviewLine};
use base64::Engine as _;
use image::ImageEncoder as _;
use std::io::Cursor;

const MAX_CAPTURED_IMAGE_PIXELS: usize = 16 * 1024 * 1024;
const MAX_CAPTURED_IMAGE_PAYLOAD_BYTES: usize = 32 * 1024 * 1024;
const MAX_CAPTURED_PAGES: usize = 4096;
const MAX_CAPTURED_TEXT_BYTES: usize = 16 * 1024 * 1024;
const MAX_CAPTURED_TEXT_OBSERVATIONS: usize = 4096;

/// Collects the same PDF import evidence for the desktop and command-line workflows.
#[derive(Default)]
pub struct PdfDebugCapture {
    pub pages: Vec<PdfDebugPage>,
    current_page: Option<usize>,
    current_stage: PdfImportStage,
    capture_preprocessed_image: bool,
    image_payload_bytes: usize,
    captured_text_bytes: usize,
    text_observations: usize,
    truncation_noted: bool,
}

impl PdfDebugCapture {
    fn note_truncation(&mut self) {
        if self.truncation_noted {
            return;
        }
        self.truncation_noted = true;
        if let Some(page) = self.pages.first_mut() {
            page.capture_errors
                .push("PDF debug evidence was truncated at the capture memory limit".into());
        }
    }

    fn reserve_text_bytes(&mut self, bytes: usize) -> bool {
        if bytes > MAX_CAPTURED_TEXT_BYTES.saturating_sub(self.captured_text_bytes) {
            self.note_truncation();
            return false;
        }
        self.captured_text_bytes += bytes;
        true
    }

    fn capture_lines(&mut self, lines: &[PdfPreviewLine], copies: usize) -> Vec<PdfDebugLine> {
        let copies = copies.max(1);
        let mut remaining =
            MAX_CAPTURED_TEXT_BYTES.saturating_sub(self.captured_text_bytes) / copies;
        let mut captured = Vec::new();
        let mut bytes = 0usize;
        for line in lines {
            let line_bytes = std::mem::size_of::<PdfDebugLine>().saturating_add(line.text.len());
            if line_bytes > remaining {
                self.note_truncation();
                break;
            }
            remaining -= line_bytes;
            bytes = bytes.saturating_add(line_bytes);
            captured.push(PdfDebugLine {
                text: line.text.clone(),
                x: line.x,
                y: line.y,
            });
        }
        self.captured_text_bytes = self
            .captured_text_bytes
            .saturating_add(bytes.saturating_mul(copies));
        captured
    }

    pub fn observe(&mut self, event: &PdfImportEvent<'_>) {
        if let PdfImportEvent::PageStarted {
            index,
            width,
            height,
            declared_rotation_degrees,
            ..
        } = event
        {
            let page_count = self
                .pages
                .len()
                .max(index.saturating_add(1).min(MAX_CAPTURED_PAGES));
            self.pages.resize_with(page_count, PdfDebugPage::default);
            self.current_page = Some(*index);
            self.current_stage = PdfImportStage::ReadingText;
            self.capture_preprocessed_image = false;
            if let Some(page) = self.pages.get_mut(*index) {
                page.page_number = index + 1;
                page.page_size_points = Some((*width, *height));
                page.declared_rotation_degrees = Some(*declared_rotation_degrees);
                page.stage_history.push(PdfImportStage::ReadingText);
            } else {
                self.note_truncation();
            }
            return;
        }
        if let PdfImportEvent::Stage(stage) = event {
            self.current_stage = *stage;
            if let Some(page) = self
                .current_page
                .and_then(|index| self.pages.get_mut(index))
            {
                page.stage_history.push(*stage);
            }
            return;
        }
        if let PdfImportEvent::LayoutReady { index, lines } = event {
            if *index < self.pages.len() {
                let lines = self.capture_lines(lines, 1);
                if let Some(page) = self.pages.get_mut(*index) {
                    page.layout_ready_lines = Some(lines);
                }
            } else {
                self.note_truncation();
            }
            return;
        }
        if let PdfImportEvent::ScreenplayBodyStart { page_index } = event {
            for page in &mut self.pages {
                page.screenplay_body_start_page = Some(page_index + 1);
            }
            return;
        }
        if let PdfImportEvent::ScreenplayPage {
            index,
            status,
            elements,
        } = event
        {
            if *index >= self.pages.len() {
                self.note_truncation();
                return;
            }
            let mut captured_elements = Vec::new();
            for element in *elements {
                let bytes = std::mem::size_of_val(element)
                    .saturating_add(element.kind.len())
                    .saturating_add(element.text.len())
                    .saturating_add(element.scene_number.as_ref().map_or(0, String::len));
                if !self.reserve_text_bytes(bytes) {
                    break;
                }
                captured_elements.push(element.clone());
            }
            if let Some(page) = self.pages.get_mut(*index) {
                page.body_page_status = Some(*status);
                page.imported_elements = captured_elements;
            }
            return;
        }
        if let PdfImportEvent::PageImage {
            pixels,
            width,
            height,
            page_width,
            page_height,
        } = event
        {
            let Some(index) = self.current_page else {
                return;
            };
            if index >= self.pages.len() {
                self.note_truncation();
                return;
            }
            let page_number = index + 1;
            let stage = if self.capture_preprocessed_image {
                "preprocessed_ocr_raster"
            } else {
                "source_decoded_raster"
            };
            let image = if pixels.len() > MAX_CAPTURED_IMAGE_PIXELS
                || self.image_payload_bytes >= MAX_CAPTURED_IMAGE_PAYLOAD_BYTES
            {
                Ok(omitted_image(
                    *width,
                    *height,
                    *page_width,
                    *page_height,
                    page_number,
                    stage,
                ))
            } else {
                capture_image(
                    pixels,
                    *width,
                    *height,
                    *page_width,
                    *page_height,
                    page_number,
                    stage,
                )
            };
            match image {
                Ok(mut image) => {
                    let payload_bytes = image.data_base64.len();
                    if self.image_payload_bytes.saturating_add(payload_bytes)
                        > MAX_CAPTURED_IMAGE_PAYLOAD_BYTES
                    {
                        image.payload_omitted = true;
                        image.data_base64 = String::new();
                    } else {
                        self.image_payload_bytes += payload_bytes;
                    }
                    if let Some(page) = self.pages.get_mut(index) {
                        if self.capture_preprocessed_image {
                            page.ocr_image = Some(image);
                        } else {
                            page.source_image = Some(image);
                        }
                    }
                }
                Err(error) => {
                    if let Some(page) = self.pages.get_mut(index) {
                        page.capture_errors.push(error);
                    }
                }
            }
            return;
        }
        if let PdfImportEvent::ScanRowDecisions(decisions) = event {
            let Some(index) = self.current_page.filter(|index| *index < self.pages.len()) else {
                self.note_truncation();
                return;
            };
            let mut captured = Vec::new();
            for decision in *decisions {
                if !self.reserve_text_bytes(scan_decision_bytes(decision)) {
                    break;
                }
                captured.push(decision.clone());
            }
            if let Some(page) = self.pages.get_mut(index) {
                page.scan_row_decisions.extend(captured);
            }
            return;
        }
        if let PdfImportEvent::Text {
            lines,
            region,
            completed,
            total,
            final_text,
        } = event
        {
            let Some(index) = self.current_page.filter(|index| *index < self.pages.len()) else {
                self.note_truncation();
                return;
            };
            let stage = self.current_stage;
            let captured_lines = self.capture_lines(lines, 2);
            let store_observation = self.text_observations < MAX_CAPTURED_TEXT_OBSERVATIONS;
            if store_observation {
                self.text_observations += 1;
            } else {
                self.note_truncation();
            }
            let observation = store_observation.then(|| PdfDebugTextObservation {
                stage,
                region: *region,
                completed: *completed,
                total: *total,
                final_text: *final_text,
                lines: captured_lines.clone(),
            });
            if let Some(page) = self.pages.get_mut(index) {
                if let Some(observation) = observation {
                    page.recognition_observations.push(observation);
                }
                if *final_text {
                    page.lines = captured_lines;
                } else if region.is_none() {
                    match stage {
                        PdfImportStage::ReadingText => page.pdf_text_lines = captured_lines,
                        PdfImportStage::RefiningText => page.ocr_lines = captured_lines,
                        _ => {}
                    }
                }
            }
            return;
        }
        let Some(page) = self
            .current_page
            .and_then(|index| self.pages.get_mut(index))
        else {
            return;
        };
        match event {
            PdfImportEvent::ScanPrepared {
                width,
                height,
                rotation_degrees,
                removed_margin_punch_holes,
            } => {
                self.capture_preprocessed_image = true;
                page.ocr_image_dimensions = Some((*width, *height));
                page.ocr_rotation_degrees = *rotation_degrees;
                page.removed_margin_punch_holes = *removed_margin_punch_holes;
            }
            PdfImportEvent::ScanRecognition(recognition) => {
                page.scan_recognition = Some(*recognition)
            }
            PdfImportEvent::OrientationAttempts(attempts) => {
                page.orientation_attempts = attempts.to_vec()
            }
            PdfImportEvent::PageFinished => page.page_finished = true,
            _ => {}
        }
    }
}

fn omitted_image(
    width: u32,
    height: u32,
    page_width_points: f32,
    page_height_points: f32,
    page_number: usize,
    stage: &str,
) -> PdfDebugImage {
    PdfDebugImage {
        path: format!("page-{page_number:04}-{stage}.png"),
        media_type: "image/png".into(),
        stage: stage.into(),
        width_px: width,
        height_px: height,
        page_width_points,
        page_height_points,
        xml_line_numbers: Vec::new(),
        payload_omitted: true,
        data_base64: String::new(),
    }
}

fn capture_image(
    pixels: &[u8],
    width: u32,
    height: u32,
    page_width_points: f32,
    page_height_points: f32,
    page_number: usize,
    stage: &str,
) -> std::result::Result<PdfDebugImage, String> {
    let mut encoded = Cursor::new(Vec::new());
    image::codecs::png::PngEncoder::new(&mut encoded)
        .write_image(pixels, width, height, image::ExtendedColorType::L8)
        .map_err(|error| format!("could not encode {stage}: {error}"))?;
    Ok(PdfDebugImage {
        path: format!("page-{page_number:04}-{stage}.png"),
        media_type: "image/png".into(),
        stage: stage.into(),
        width_px: width,
        height_px: height,
        page_width_points,
        page_height_points,
        xml_line_numbers: Vec::new(),
        payload_omitted: false,
        data_base64: base64::engine::general_purpose::STANDARD.encode(encoded.into_inner()),
    })
}

fn scan_decision_bytes(decision: &crate::pdf_import::PdfScanRowDecision) -> usize {
    std::mem::size_of_val(decision)
        .saturating_add(decision.selection_stage.len())
        .saturating_add(decision.candidate_engine.len())
        .saturating_add(decision.decision_reason.len())
        .saturating_add(
            decision
                .primary_words
                .iter()
                .chain(&decision.secondary_words)
                .chain(&decision.superseded_unassigned_primary_words)
                .map(|word| std::mem::size_of_val(word).saturating_add(word.text.len()))
                .sum::<usize>(),
        )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::pdf_debug::{read_bundle, read_bundle_document, write_bundle};

    #[test]
    fn bundle_distinguishes_page_merge_from_later_layout_cleanup() {
        let mut capture = PdfDebugCapture::default();
        capture.observe(&PdfImportEvent::PageStarted {
            index: 0,
            total: 1,
            declared_rotation_degrees: 180,
            width: 612.0,
            height: 792.0,
        });
        let title = PdfPreviewLine {
            text: "Repeated header".into(),
            x: 120.0,
            y: 36.0,
        };
        let scene = PdfPreviewLine {
            text: "INT. LAB - DAY".into(),
            x: 120.0,
            y: 72.0,
        };
        let merged = [title, scene.clone()];
        capture.observe(&PdfImportEvent::Stage(PdfImportStage::RefiningText));
        for final_text in [false, true] {
            capture.observe(&PdfImportEvent::Text {
                lines: &merged,
                region: None,
                completed: 2,
                total: 2,
                final_text,
            });
        }
        capture.observe(&PdfImportEvent::LayoutReady {
            index: 0,
            lines: &[scene],
        });

        let document = crate::fountain::read("INT. LAB - DAY\n\nThe door opens.").unwrap();
        let bytes = write_bundle("test.pdf", b"%PDF", &document, &capture.pages).unwrap();
        let bundle = read_bundle(&bytes).unwrap();
        let page = &bundle.pages[0];
        assert_eq!(page.declared_rotation_degrees, Some(180));
        assert_eq!(page.ocr_recognized_lines.len(), 2);
        assert_eq!(page.extracted_lines.len(), 2);
        assert_eq!(
            page.layout_ready_lines.as_ref().unwrap()[0].text,
            "INT. LAB - DAY"
        );
        assert!(read_bundle_document(&bytes).is_ok());

        let summary: serde_json::Value =
            serde_json::from_slice(bytes.split(|byte| *byte == b'\n').next().unwrap()).unwrap();
        let comparison = &summary["summary"]["stage_comparison"];
        assert_eq!(comparison["pages_with_identical_ocr_and_extracted_text"], 1);
        assert_eq!(comparison["pages_changed_during_page_cleanup"], 1);
    }
}
