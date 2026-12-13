//! Recognition, orientation recovery and word geometry for screenplay reconstruction.
use super::preprocess::{
    improve_contrast, remove_margin_punch_holes, remove_specks, rotate_gray, skew_angle, text_rows,
};
use super::{MAX_IMAGE_DIMENSION, MAX_OCR_PIXELS, MAX_SOURCE_IMAGE_PIXELS};
use crate::pdf_import::line_layout::{
    group_tokens_into_lines, is_continuation_marker, normalize_import_text,
};
use crate::pdf_import::model::{LineFragment, TextToken};
use crate::pdf_import::progress::{
    ImportProgress, PdfImportEvent, PdfImportStage, PdfScanOrientationAttempt, PdfScanPass,
    PdfScanRecognition, PdfScanRowDecision, PdfScanWordEvidence,
};
use crate::pdf_import::screenplay::{
    is_character_cue_line, is_numbered_location_line, is_scene_heading, is_scene_number_token,
};
use crate::{Error, Result};
use image::GrayImage;
use ocrs::{ImageSource, OcrEngine, OcrEngineParams, TextItem};
use rten::Model;
use rten_imageproc::{Rect, RotatedRect};
use std::sync::{Mutex, OnceLock};

#[path = "marks.rs"]
mod marks;

#[cfg(not(target_arch = "wasm32"))]
#[path = "tesseract.rs"]
mod tesseract;

const DETECTION_MODEL: &[u8] = include_bytes!("../../../../../assets/ocrs/text-detection.onnx");
const RECOGNITION_MODEL: &[u8] = include_bytes!("../../../../../assets/ocrs/text-recognition.onnx");
// Match the training alphabet, including the euro class that ocrs 0.14 defaults to `E`.
const ALPHABET: &str = " 0123456789!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~€ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

static OCR_ENGINE: OnceLock<std::result::Result<Mutex<OcrEngine>, String>> = OnceLock::new();

pub(super) fn prepare_engine() -> Result<()> {
    engine().map(|_| ())
}

fn engine() -> Result<&'static Mutex<OcrEngine>> {
    match OCR_ENGINE.get_or_init(|| {
        let detection_model = Model::load_static_slice(DETECTION_MODEL)
            .map_err(|error| format!("could not load OCR detection model: {error}"))?;
        let recognition_model = Model::load_static_slice(RECOGNITION_MODEL)
            .map_err(|error| format!("could not load OCR recognition model: {error}"))?;
        OcrEngine::new(OcrEngineParams {
            detection_model: Some(detection_model),
            recognition_model: Some(recognition_model),
            alphabet: Some(ALPHABET.into()),
            ..Default::default()
        })
        .map(Mutex::new)
        .map_err(|error| format!("could not initialize OCR engine: {error}"))
    }) {
        Ok(engine) => Ok(engine),
        Err(error) => Err(Error::Invalid(format!(
            "Scanned-page OCR is unavailable: {error}"
        ))),
    }
}

#[derive(Clone, Debug)]
struct Word {
    text: String,
    rect: [f32; 4],
    baseline: f32,
    confidence: Option<f32>,
}

#[derive(Default)]
pub(in crate::pdf_import) struct ScannedPage {
    pub(in crate::pdf_import) lines: Vec<LineFragment>,
    /// Clockwise correction beyond the PDF's declared rotation. Both OCR and existing text
    /// must be merged in this reading frame, never mapped back onto a sideways scan.
    pub(in crate::pdf_import) rotation: i32,
}

#[derive(Default)]
struct Quality {
    characters: usize,
    known_characters: usize,
    known_words: usize,
}

impl Quality {
    fn score(&self) -> usize {
        self.characters
            .saturating_add(self.known_characters.saturating_mul(6))
    }

    fn confident(&self) -> bool {
        self.characters >= 120
            && self.known_words >= 5
            && self.known_characters.saturating_mul(100) >= self.characters.saturating_mul(60)
    }
}

fn quality(words: &[Word]) -> Quality {
    let mut quality = Quality::default();
    for word in words {
        let text = normalize_dictionary_word(&word.text);
        let characters = word.text.chars().filter(|c| c.is_alphanumeric()).count();
        quality.characters += characters;
        // Rank orientations and complete row hypotheses, without changing recognised
        // spellings or filtering out individual names and invented words.
        if text.len() >= 2
            && (scrupulous_suggest::dict::moby_contains(&text)
                || scrupulous_suggest::dict::screenplay_terms().contains(text.as_str()))
        {
            quality.known_characters += characters;
            quality.known_words += 1;
        }
    }
    quality
}

fn normalize_dictionary_word(word: &str) -> String {
    word.chars()
        .map(|character| match character {
            '’' | '‘' | 'ʼ' | '＇' => '\'',
            _ => character,
        })
        .collect::<String>()
        .trim_matches(|character: char| !character.is_alphabetic())
        .to_ascii_lowercase()
}

fn normalize_word_for_comparison(word: &str) -> String {
    word.chars()
        .map(|character| match character {
            '’' | '‘' | 'ʼ' | '＇' => '\'',
            _ => character,
        })
        .collect::<String>()
        .trim_matches(|character: char| !character.is_alphanumeric() && character != '\'')
        .to_ascii_lowercase()
}

#[cfg(test)]
fn recognize_pixels(
    pixels: &[u8],
    dimensions: (u32, u32),
    page_width: f32,
    page_height: f32,
) -> Result<ScannedPage> {
    recognize_pixels_with_progress(
        pixels,
        dimensions,
        page_width,
        page_height,
        &mut ImportProgress::default(),
    )
}

pub(super) fn recognize_pixels_with_progress(
    pixels: &[u8],
    dimensions: (u32, u32),
    page_width: f32,
    page_height: f32,
    progress: &mut ImportProgress<'_>,
) -> Result<ScannedPage> {
    let (width, height) = dimensions;
    let pixel_count = u64::from(width) * u64::from(height);
    if !page_width.is_finite()
        || !page_height.is_finite()
        || page_width <= 0.0
        || page_height <= 0.0
        || width == 0
        || height == 0
        || width > MAX_IMAGE_DIMENSION
        || height > MAX_IMAGE_DIMENSION
        || pixel_count > MAX_SOURCE_IMAGE_PIXELS
        || pixel_count > MAX_OCR_PIXELS
    {
        return Ok(ScannedPage::default());
    }
    let mut image = GrayImage::from_raw(width, height, pixels.to_vec())
        .ok_or_else(|| Error::Invalid("Scanned image has an unsupported pixel layout".into()))?;
    progress.image(&image, (page_width, page_height))?;
    progress.stage(PdfImportStage::RecognizingText)?;
    improve_contrast(&mut image);
    let removed_punch_holes = remove_margin_punch_holes(&mut image, page_height);
    if image.as_raw().iter().all(|&pixel| pixel > 250) {
        return Ok(ScannedPage::default());
    }
    remove_specks(&mut image, page_height);
    let (mut upright, mut deskew_degrees) = deskew(&image);
    let mut best = recognize_region(&upright, (page_width, page_height), (0, 0))?;
    let mut best_quality = quality(&best);
    let mut best_rotation = 0;
    let mut orientation_attempts = vec![orientation_attempt(0, deskew_degrees, &best_quality)];
    // Character count alone accepts long upside-down gibberish. Readability provides an
    // additional signal; a confident upright body page still takes only one orientation pass.
    if !best_quality.confident() {
        for rotation in [180, 90, 270] {
            progress.stage(PdfImportStage::CheckingOrientation)?;
            let rotated = match rotation {
                90 => image::imageops::rotate90(&image),
                180 => image::imageops::rotate180(&image),
                _ => image::imageops::rotate270(&image),
            };
            let (candidate_image, candidate_deskew) = deskew(&rotated);
            let points = if rotation == 180 {
                (page_width, page_height)
            } else {
                (page_height, page_width)
            };
            let candidate = recognize_region(&candidate_image, points, (0, 0))?;
            let candidate_quality = quality(&candidate);
            orientation_attempts.push(orientation_attempt(
                rotation,
                candidate_deskew,
                &candidate_quality,
            ));
            if candidate_quality.score() > best_quality.score().saturating_mul(115) / 100 + 8 {
                best = candidate;
                best_quality = candidate_quality;
                best_rotation = rotation;
                upright = candidate_image;
                deskew_degrees = candidate_deskew;
                if best_quality.confident() {
                    break;
                }
            }
        }
    }
    for attempt in &mut orientation_attempts {
        attempt.selected = attempt.rotation_degrees == best_rotation;
    }
    progress.orientation_attempts(&orientation_attempts)?;
    let points = if matches!(best_rotation, 90 | 270) {
        (page_height, page_width)
    } else {
        (page_width, page_height)
    };
    progress.scan_prepared(&upright, best_rotation, removed_punch_holes)?;
    progress.image(&upright, points)?;

    // The detector reduces a whole page to a fixed-size model input. Dense 12pt text can
    // become too small there even though the source is sharp. Four overlapping regions keep
    // more detail. This is bounded to one extra pass per region after orientation selection.
    let rows = text_rows(&upright, points.1);
    let mut recognition = PdfScanRecognition {
        deskew_degrees,
        full_page_words: best.len(),
        row_regions: rows.len(),
        secondary_words: 0,
        refined_regions: 0,
        selected_pass: PdfScanPass::FullPage,
    };
    if !rows.is_empty() {
        progress.stage(PdfImportStage::ReadingLines)?;
        let row_words = recognize_rows(&upright, points, &rows, progress)?;
        progress.stage(PdfImportStage::RefiningText)?;
        #[cfg(not(target_arch = "wasm32"))]
        let row_words = {
            // Keep page context for Tesseract on screenplay pages too. Row-atlas recognition
            // can silently merge adjacent dialogue rows when a scan's typewriter baselines
            // are close; the page layout model often reads those lines correctly. The row
            // detector still limits which page-level words can replace the primary OCR.
            let alternative = tesseract::recognize_page(&upright, points, &rows)
                .map(|words| (words, "tesseract_full_page"))
                .or_else(|| {
                    tesseract::recognize_rows(&upright, points, &rows)
                        .map(|words| (words, "tesseract_row_atlas_fallback"))
                });
            if let Some((alternative, candidate_engine)) = alternative {
                recognition.secondary_words = alternative.len();
                let (selected, decisions) = select_rows_with_decisions(
                    row_words,
                    alternative,
                    &rows,
                    points.0 / upright.width() as f32,
                    points.1 / upright.height() as f32,
                    candidate_engine,
                );
                progress.emit(PdfImportEvent::ScanRowDecisions(&decisions))?;
                selected
            } else {
                row_words
            }
        };
        let (refined, refined_regions, merge_decisions) = merge_rows(
            best.clone(),
            row_words,
            &rows,
            points.0 / upright.width() as f32,
            points.1 / upright.height() as f32,
        );
        progress.emit(PdfImportEvent::ScanRowDecisions(&merge_decisions))?;
        if quality(&refined).score() >= best_quality.score().saturating_mul(85) / 100 {
            best = refined;
            recognition.selected_pass = PdfScanPass::RefinedRows;
            recognition.refined_regions = refined_regions;
        }
    }
    if matches!(recognition.selected_pass, PdfScanPass::FullPage)
        && needs_detail_pass(&upright, &best, points.1)
    {
        progress.stage(PdfImportStage::RecognizingText)?;
        let mut detailed = recognize_tiles(&upright, points, progress)?;
        if quality(&detailed).score() >= best_quality.score() {
            // Keep full-page words only where the detail pass did not cover them.
            for word in best {
                if !detailed.iter().any(|existing| overlaps(existing, &word)) {
                    detailed.push(word);
                }
            }
            best = detailed;
            recognition.selected_pass = PdfScanPass::Tiles;
        }
    }
    progress.emit(PdfImportEvent::ScanRecognition(recognition))?;
    marks::clean_scan_marks(&mut best, &upright, points);
    Ok(ScannedPage {
        lines: words_to_lines(best, points.1),
        rotation: best_rotation,
    })
}

fn orientation_attempt(
    rotation_degrees: i32,
    deskew_degrees: f32,
    quality: &Quality,
) -> PdfScanOrientationAttempt {
    PdfScanOrientationAttempt {
        rotation_degrees,
        deskew_degrees,
        characters: quality.characters,
        known_characters: quality.known_characters,
        known_words: quality.known_words,
        score: quality.score(),
        selected: false,
    }
}

/// Compare complete readings of each physical row. Never splice competing words into a
/// sentence: slightly different word boxes otherwise duplicate or silently omit letters.
#[cfg(test)]
fn select_rows(
    primary: Vec<Word>,
    alternative: Vec<Word>,
    rows: &[[u32; 4]],
    sx: f32,
    sy: f32,
) -> Vec<Word> {
    select_rows_with_decisions(primary, alternative, rows, sx, sy, "unknown").0
}

#[cfg(any(test, not(target_arch = "wasm32")))]
fn select_rows_with_decisions(
    primary: Vec<Word>,
    alternative: Vec<Word>,
    rows: &[[u32; 4]],
    sx: f32,
    sy: f32,
    candidate_engine: &str,
) -> (Vec<Word>, Vec<PdfScanRowDecision>) {
    let mut selected = Vec::new();
    let mut decisions = Vec::with_capacity(rows.len());
    for (row_index, &[left, top, right, bottom]) in rows.iter().enumerate() {
        let in_row = |word: &&Word| {
            (word.baseline - bottom as f32 * sy).abs() < 0.01
                // Regions on one baseline can be separate dual-dialogue columns.
                && (word.rect[0] + word.rect[2]) * 0.5 >= left as f32 * sx
                && (word.rect[0] + word.rect[2]) * 0.5 <= right as f32 * sx
        };
        let original = primary.iter().filter(in_row).cloned().collect::<Vec<_>>();
        let candidate = alternative
            .iter()
            .filter(in_row)
            .cloned()
            .collect::<Vec<_>>();
        let evaluation = evaluate_row_candidate(
            &original,
            &candidate,
            left as f32 * sx,
            right as f32 * sx,
            (bottom - top) as f32 * sy,
        );
        decisions.push(PdfScanRowDecision {
            row_index,
            selection_stage: "secondary_engine_selection".into(),
            candidate_engine: candidate_engine.to_owned(),
            bounds_pixels: [left, top, right, bottom],
            primary_words: word_evidence(&original),
            secondary_words: word_evidence(&candidate),
            superseded_unassigned_primary_words: Vec::new(),
            primary_score: evaluation.primary_score,
            secondary_score: evaluation.secondary_score,
            primary_known_characters: evaluation.primary_known_characters,
            secondary_known_characters: evaluation.secondary_known_characters,
            primary_mean_confidence: evaluation.primary_mean_confidence,
            secondary_mean_confidence: evaluation.secondary_mean_confidence,
            candidate_same_ink: evaluation.same_ink,
            candidate_enough_text: evaluation.enough_text,
            candidate_score_gate: evaluation.score_gate,
            candidate_confidence_override: evaluation.confidence_override,
            candidate_selected: evaluation.selected,
            decision_reason: evaluation.reason.to_owned(),
        });
        if evaluation.selected {
            selected.extend(candidate);
        } else {
            selected.extend(original);
        }
    }
    (selected, decisions)
}

fn word_evidence(words: &[Word]) -> Vec<PdfScanWordEvidence> {
    words.iter().map(word_evidence_for).collect()
}

fn word_evidence_for(word: &Word) -> PdfScanWordEvidence {
    PdfScanWordEvidence {
        text: word.text.clone(),
        bounds_points: word.rect,
        baseline_points: word.baseline,
        confidence: word.confidence,
    }
}

/// Keep full-page words outside the row regions, then choose the better reading independently
/// for each detected row. This prevents one weak row from discarding useful refinements on the
/// rest of a scanned page.
fn merge_rows(
    primary: Vec<Word>,
    candidate: Vec<Word>,
    rows: &[[u32; 4]],
    sx: f32,
    sy: f32,
) -> (Vec<Word>, usize, Vec<PdfScanRowDecision>) {
    let mut primary_used = vec![false; primary.len()];
    let mut candidate_used = vec![false; candidate.len()];
    let mut selected = Vec::new();
    let mut refined_regions = 0;
    let mut decisions = Vec::with_capacity(rows.len());
    for (row_index, &[left, top, right, bottom]) in rows.iter().enumerate() {
        let left_points = left as f32 * sx;
        let right_points = right as f32 * sx;
        let top_points = top as f32 * sy;
        let bottom_points = bottom as f32 * sy;
        let original_indices = primary
            .iter()
            .enumerate()
            .filter(|(index, word)| {
                !primary_used[*index]
                    && (word.rect[0] + word.rect[2]) * 0.5 >= left_points
                    && (word.rect[0] + word.rect[2]) * 0.5 <= right_points
                    // Some neural word boxes span both sides of a close line gap. The
                    // recognizer's baseline and box center together identify the printed
                    // row; either measurement alone can pull a word from its neighbor.
                    && (word.rect[1] + word.rect[3]) * 0.5 >= top_points - 2.8
                    && (word.rect[1] + word.rect[3]) * 0.5 <= bottom_points + 2.8
                    && word.baseline >= top_points - 2.8
                    && word.baseline <= bottom_points + 2.8
            })
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        let candidate_indices = candidate
            .iter()
            .enumerate()
            .filter(|(index, word)| {
                !candidate_used[*index]
                    && (word.baseline - bottom_points).abs() < 0.01
                    && (word.rect[0] + word.rect[2]) * 0.5 >= left_points
                    && (word.rect[0] + word.rect[2]) * 0.5 <= right_points
            })
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        let original = original_indices
            .iter()
            .map(|&index| primary[index].clone())
            .collect::<Vec<_>>();
        let row_candidate = candidate_indices
            .iter()
            .map(|&index| candidate[index].clone())
            .collect::<Vec<_>>();
        let evaluation = evaluate_row_candidate(
            &original,
            &row_candidate,
            left_points,
            right_points,
            bottom_points - top_points,
        );
        decisions.push(PdfScanRowDecision {
            row_index,
            selection_stage: "row_refinement_vs_full_page_merge".into(),
            candidate_engine: if row_candidate.iter().any(|word| word.confidence.is_some()) {
                "row_refinement_tesseract"
            } else {
                "row_refinement_ocrs"
            }
            .into(),
            bounds_pixels: [left, top, right, bottom],
            primary_words: word_evidence(&original),
            secondary_words: word_evidence(&row_candidate),
            superseded_unassigned_primary_words: Vec::new(),
            primary_score: evaluation.primary_score,
            secondary_score: evaluation.secondary_score,
            primary_known_characters: evaluation.primary_known_characters,
            secondary_known_characters: evaluation.secondary_known_characters,
            primary_mean_confidence: evaluation.primary_mean_confidence,
            secondary_mean_confidence: evaluation.secondary_mean_confidence,
            candidate_same_ink: evaluation.same_ink,
            candidate_enough_text: evaluation.enough_text,
            candidate_score_gate: evaluation.score_gate,
            candidate_confidence_override: evaluation.confidence_override,
            candidate_selected: evaluation.selected,
            decision_reason: evaluation.reason.to_owned(),
        });
        let use_candidate = evaluation.selected;
        for index in original_indices {
            primary_used[index] = true;
        }
        for index in candidate_indices {
            candidate_used[index] = true;
        }
        if use_candidate {
            refined_regions += 1;
            selected.extend(row_candidate);
        } else {
            selected.extend(original);
        }
    }
    for (word, used) in primary.into_iter().zip(primary_used) {
        if used {
            continue;
        }
        let center_x = (word.rect[0] + word.rect[2]) * 0.5;
        let center_y = (word.rect[1] + word.rect[3]) * 0.5;
        let replacement_row = decisions.iter().position(|decision| {
            if !decision.candidate_selected {
                return false;
            }
            let [left, top, right, bottom] = decision.bounds_pixels;
            center_x >= left as f32 * sx
                && center_x <= right as f32 * sx
                && center_y >= top as f32 * sy - 2.8
                && center_y <= bottom as f32 * sy + 2.8
        });
        if let Some(index) = replacement_row {
            decisions[index]
                .superseded_unassigned_primary_words
                .push(word_evidence_for(&word));
        } else {
            selected.push(word);
        }
    }
    (selected, refined_regions, decisions)
}

struct RowCandidateEvaluation {
    selected: bool,
    primary_score: usize,
    secondary_score: usize,
    primary_known_characters: usize,
    secondary_known_characters: usize,
    primary_mean_confidence: Option<f32>,
    secondary_mean_confidence: Option<f32>,
    same_ink: bool,
    enough_text: bool,
    score_gate: bool,
    confidence_override: bool,
    reason: &'static str,
}

fn mean_confidence(words: &[Word]) -> Option<f32> {
    let (sum, count) = words
        .iter()
        .filter_map(|word| word.confidence)
        .fold((0.0_f32, 0_usize), |(sum, count), confidence| {
            (sum + confidence, count + 1)
        });
    (count > 0).then_some(sum / count as f32)
}

/// Tesseract confidence can break a close tie against the primary engine's language-based
/// score. Require nearly all candidate words to be high-confidence and keep an ink-overlap
/// and text-quantity gate; this only bypasses the score comparison, never geometric evidence.
fn high_confidence_supports_candidate(
    original: &[Word],
    candidate: &[Word],
    original_quality: &Quality,
    candidate_quality: &Quality,
) -> bool {
    if candidate.is_empty() || original.iter().any(|word| word.confidence.is_some()) {
        return false;
    }
    if candidate_quality.known_characters < original_quality.known_characters {
        return false;
    }
    let confident = candidate
        .iter()
        .filter_map(|word| word.confidence)
        .collect::<Vec<_>>();
    let high_confidence = confident.iter().filter(|&&value| value >= 60.0).count();
    if confident.is_empty()
        || confident.len() * 100 < candidate.len() * 80
        || high_confidence * 100 < confident.len() * 80
        || confident.iter().sum::<f32>() / (confident.len() as f32) < 90.0
    {
        return false;
    }

    let mut matched_original = vec![false; original.len()];
    let mut changed_high_confidence_words = 0;
    for candidate_word in candidate {
        let candidate_text = normalize_word_for_comparison(&candidate_word.text);
        if candidate_text.is_empty() {
            continue;
        }
        if let Some((index, _)) = original.iter().enumerate().find(|(index, word)| {
            !matched_original[*index] && normalize_word_for_comparison(&word.text) == candidate_text
        }) {
            matched_original[index] = true;
            continue;
        }
        if candidate_word
            .confidence
            .is_some_and(|confidence| confidence >= 85.0)
        {
            changed_high_confidence_words += 1;
        } else {
            return false;
        }
    }

    changed_high_confidence_words > 0
}

fn evaluate_row_candidate(
    original: &[Word],
    candidate: &[Word],
    left: f32,
    right: f32,
    row_height: f32,
) -> RowCandidateEvaluation {
    let original_quality = quality(original);
    let candidate_quality = quality(candidate);
    // A detached production label is a complete region. The language model can favor a
    // dictionary letter (4 -> h/u) over a correctly recognized number. Prefer the numeric
    // reading only in a narrow outer-margin region.
    if original.len() == 1
        && right - left <= 24.0
        && (right < 90.0 || left > 500.0)
        && !original[0].text.is_empty()
        && original[0].text.bytes().all(|c| c.is_ascii_digit())
        && !candidate
            .iter()
            .any(|word| !word.text.is_empty() && word.text.bytes().all(|c| c.is_ascii_digit()))
    {
        return RowCandidateEvaluation {
            selected: false,
            primary_score: original_quality.score(),
            secondary_score: candidate_quality.score(),
            primary_known_characters: original_quality.known_characters,
            secondary_known_characters: candidate_quality.known_characters,
            primary_mean_confidence: mean_confidence(original),
            secondary_mean_confidence: mean_confidence(candidate),
            same_ink: false,
            enough_text: false,
            score_gate: false,
            confidence_override: false,
            reason: "preserved_numeric_margin_label",
        };
    }
    let span = |words: &[Word]| {
        let left = words.iter().map(|w| w.rect[0]).reduce(f32::min)?;
        let right = words.iter().map(|w| w.rect[2]).reduce(f32::max)?;
        Some((left, right))
    };
    // Quotation marks can be read as letters, e.g. nWeek endn versus a quoted title.
    // A character-count gate alone rejects the better, shorter reading. Accept a small
    // difference when its boxes still cover the original ink, including both ends.
    let same_ink = span(original).zip(span(candidate)).is_some_and(
        |((left, right), (candidate_left, candidate_right))| {
            // Bound box jitter by glyph height rather than sentence width: ten percent of a
            // long line can hide an entire word.
            let tolerance = (row_height * 0.35).clamp(1.5, 4.0);
            candidate_left <= left + tolerance && candidate_right >= right - tolerance
        },
    );
    let enough_text = candidate_quality.characters * 100 >= original_quality.characters * 80
        || (same_ink
            && candidate_quality.characters + 2 >= original_quality.characters
            && candidate_quality.known_characters > original_quality.known_characters);
    let base_score_gate = candidate_quality.score() * 100 >= original_quality.score() * 95;
    let confidence_override = !base_score_gate
        && candidate_quality.score() * 100 >= original_quality.score() * 75
        && high_confidence_supports_candidate(
            original,
            candidate,
            &original_quality,
            &candidate_quality,
        );
    let score_gate = base_score_gate || confidence_override;
    let selected =
        !candidate.is_empty() && enough_text && (original.is_empty() || same_ink) && score_gate;
    let reason = if selected {
        if confidence_override {
            "candidate_selected_with_high_confidence"
        } else {
            "candidate_selected"
        }
    } else if candidate.is_empty() {
        "candidate_empty"
    } else if !enough_text {
        "candidate_has_too_little_text"
    } else if !original.is_empty() && !same_ink {
        "candidate_does_not_cover_original_ink"
    } else {
        "candidate_quality_score_too_low"
    };
    RowCandidateEvaluation {
        selected,
        primary_score: original_quality.score(),
        secondary_score: candidate_quality.score(),
        primary_known_characters: original_quality.known_characters,
        secondary_known_characters: candidate_quality.known_characters,
        primary_mean_confidence: mean_confidence(original),
        secondary_mean_confidence: mean_confidence(candidate),
        same_ink,
        enough_text,
        score_gate,
        confidence_override,
        reason,
    }
}

fn deskew(image: &GrayImage) -> (GrayImage, f32) {
    let angle = skew_angle(image);
    if angle == 0.0 {
        (image.clone(), 0.0)
    } else {
        (rotate_gray(image, -angle), -angle)
    }
}

fn recognize_region(
    image: &GrayImage,
    points: (f32, f32),
    offset: (u32, u32),
) -> Result<Vec<Word>> {
    let engine = engine()?
        .lock()
        .map_err(|_| Error::Invalid("Scanned-page OCR engine lock was poisoned".into()))?;
    let source = ImageSource::from_bytes(image.as_raw(), image.dimensions()).map_err(|error| {
        Error::Invalid(format!("Could not prepare scanned page for OCR: {error}"))
    })?;
    let input = engine.prepare_input(source).map_err(|error| {
        Error::Invalid(format!("Could not prepare scanned page for OCR: {error}"))
    })?;
    let words = engine.detect_words(&input).map_err(|error| {
        Error::Invalid(format!("Could not detect text on scanned page: {error}"))
    })?;
    let lines = engine.find_text_lines(&input, &words);
    let recognized = engine.recognize_text(&input, &lines).map_err(|error| {
        Error::Invalid(format!("Could not recognize text on scanned page: {error}"))
    })?;
    let sx = points.0 / image.width() as f32;
    let sy = points.1 / image.height() as f32;
    Ok(recognized
        .into_iter()
        .flatten()
        .flat_map(|line| {
            let baseline = (line.bounding_rect().bottom() as f32 + offset.1 as f32) * sy;
            line.words()
                .map(|word| {
                    let rect = word.bounding_rect();
                    Word {
                        text: word.to_string(),
                        rect: [
                            (rect.left() as f32 + offset.0 as f32) * sx,
                            (rect.top() as f32 + offset.1 as f32) * sy,
                            (rect.right() as f32 + offset.0 as f32) * sx,
                            (rect.bottom() as f32 + offset.1 as f32) * sy,
                        ],
                        baseline,
                        confidence: None,
                    }
                })
                .collect::<Vec<_>>()
        })
        .collect())
}

fn recognize_rows(
    image: &GrayImage,
    points: (f32, f32),
    rows: &[[u32; 4]],
    progress: &mut ImportProgress<'_>,
) -> Result<Vec<Word>> {
    let engine = engine()?
        .lock()
        .map_err(|_| Error::Invalid("Scanned-page OCR engine lock was poisoned".into()))?;
    let source = ImageSource::from_bytes(image.as_raw(), image.dimensions()).map_err(|error| {
        Error::Invalid(format!("Could not prepare scanned page for OCR: {error}"))
    })?;
    let input = engine.prepare_input(source).map_err(|error| {
        Error::Invalid(format!("Could not prepare scanned page for OCR: {error}"))
    })?;
    let regions = rows
        .iter()
        .map(|&[left, top, right, bottom]| {
            vec![RotatedRect::from_rect(Rect::from_tlhw(
                top as f32,
                left as f32,
                (bottom - top) as f32,
                (right - left) as f32,
            ))]
        })
        .collect::<Vec<_>>();
    let sx = points.0 / image.width() as f32;
    let sy = points.1 / image.height() as f32;
    let mut words = Vec::new();
    // The unobserved path retains its existing single-batch behavior. Live imports
    // use small batches of independent rows so text and cancellation can advance.
    let batch_size = if progress.enabled() {
        6
    } else {
        regions.len().max(1)
    };
    for (batch_index, batch) in regions.chunks(batch_size).enumerate() {
        progress.stage(PdfImportStage::ReadingLines)?;
        let start = batch_index * batch_size;
        let recognized = engine.recognize_text(&input, batch).map_err(|error| {
            Error::Invalid(format!(
                "Could not recognize text rows on scanned page: {error}"
            ))
        })?;
        words.extend(
            recognized
                .into_iter()
                .zip(&rows[start..start + batch.len()])
                .filter_map(|(line, row)| line.map(|line| (line, row)))
                .flat_map(|(line, row)| {
                    let baseline = row[3] as f32 * sy;
                    line.words()
                        .map(|word| {
                            let rect = word.bounding_rect();
                            Word {
                                text: word.to_string(),
                                rect: [
                                    rect.left() as f32 * sx,
                                    rect.top() as f32 * sy,
                                    rect.right() as f32 * sx,
                                    rect.bottom() as f32 * sy,
                                ],
                                baseline,
                                confidence: None,
                            }
                        })
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>(),
        );
        if progress.enabled() {
            let line_preview = words_to_lines(words.clone(), points.1);
            let row = rows[start + batch.len() - 1];
            let region = [
                row[0] as f32 / image.width() as f32,
                row[1] as f32 / image.height() as f32,
                row[2] as f32 / image.width() as f32,
                row[3] as f32 / image.height() as f32,
            ];
            progress.text(
                &line_preview,
                Some(region),
                start + batch.len(),
                rows.len(),
                false,
            )?;
        }
    }
    Ok(words)
}

fn needs_detail_pass(image: &GrayImage, words: &[Word], page_height: f32) -> bool {
    if u64::from(image.width()) * u64::from(image.height()) < 1_500_000 {
        return false;
    }
    let mut baselines = words.iter().map(|w| w.baseline).collect::<Vec<_>>();
    baselines.sort_by(f32::total_cmp);
    baselines.dedup_by(|a, b| (*a - *b).abs() < 3.0);
    if baselines.len() >= 18 {
        return true;
    }
    // Recover a detection failure too: many ink-bearing rows but few recognised lines.
    let stride = (image.width() / 600).max(1) as usize;
    let mut ink_rows = 0;
    let mut in_line = false;
    for y in (0..image.height()).step_by(3) {
        let dark = (image.width() / 12..image.width() * 11 / 12)
            .step_by(stride)
            .filter(|&x| image.get_pixel(x, y)[0] < 150)
            .count();
        let ink = dark >= 12;
        if ink && !in_line {
            ink_rows += 1;
        }
        in_line = ink;
    }
    ink_rows >= 18 && (baselines.len() as f32) < page_height / 25.0
}

fn recognize_tiles(
    image: &GrayImage,
    points: (f32, f32),
    progress: &mut ImportProgress<'_>,
) -> Result<Vec<Word>> {
    let mut words = Vec::new();
    for row in 0..2 {
        for column in 0..2 {
            progress.stage(PdfImportStage::RecognizingText)?;
            let left = image.width() * column / 2;
            let right = image.width() * (column + 1) / 2;
            let top = image.height() * row / 2;
            let bottom = image.height() * (row + 1) / 2;
            let x0 = left.saturating_sub(256);
            let y0 = top.saturating_sub(128);
            let x1 = right.saturating_add(256).min(image.width());
            let y1 = bottom.saturating_add(128).min(image.height());
            let tile = image::imageops::crop_imm(image, x0, y0, x1 - x0, y1 - y0).to_image();
            let tile_points = (
                points.0 * tile.width() as f32 / image.width() as f32,
                points.1 * tile.height() as f32 / image.height() as f32,
            );
            for word in recognize_region(&tile, tile_points, (x0, y0))? {
                let cx = (word.rect[0] + word.rect[2]) * 0.5 * image.width() as f32 / points.0;
                let cy = (word.rect[1] + word.rect[3]) * 0.5 * image.height() as f32 / points.1;
                if cx >= left as f32 && cx < right as f32 && cy >= top as f32 && cy < bottom as f32
                {
                    words.push(word);
                }
            }
            if progress.enabled() {
                let preview = words_to_lines(words.clone(), points.1);
                progress.text(
                    &preview,
                    Some([
                        left as f32 / image.width() as f32,
                        top as f32 / image.height() as f32,
                        right as f32 / image.width() as f32,
                        bottom as f32 / image.height() as f32,
                    ]),
                    (row * 2 + column + 1) as usize,
                    4,
                    false,
                )?;
            }
        }
    }
    Ok(words)
}

fn overlaps(a: &Word, b: &Word) -> bool {
    let area = |r: [f32; 4]| (r[2] - r[0]).max(0.0) * (r[3] - r[1]).max(0.0);
    let overlap = area([
        a.rect[0].max(b.rect[0]),
        a.rect[1].max(b.rect[1]),
        a.rect[2].min(b.rect[2]),
        a.rect[3].min(b.rect[3]),
    ]);
    let smaller = area(a.rect).min(area(b.rect));
    smaller > 0.0 && overlap >= smaller * 0.55
}

fn words_to_lines(mut words: Vec<Word>, page_height: f32) -> Vec<LineFragment> {
    words.sort_by(|a, b| {
        a.baseline
            .total_cmp(&b.baseline)
            .then(a.rect[0].total_cmp(&b.rect[0]))
    });
    let mut discard = vec![false; words.len()];
    // Some production scripts put revision stars to the left of speech. Require
    // a repeated column and a detached gap, so printed asterisks in text survive.
    let stars = words
        .iter()
        .enumerate()
        .filter_map(|(index, word)| {
            (word.text.trim() == "*"
                && (72.0..=130.0).contains(&word.rect[0])
                && (75.0..=page_height - 67.0).contains(&word.baseline))
            .then_some(index)
        })
        .take(129)
        .collect::<Vec<_>>();
    if stars.len() <= 128 {
        let following_word = |mark: &Word| {
            words
                .iter()
                .filter(|word| {
                    (word.baseline - mark.baseline).abs() <= 2.8 && word.rect[0] > mark.rect[0]
                })
                .min_by(|a, b| a.rect[0].total_cmp(&b.rect[0]))
        };
        for &index in &stars {
            let star = &words[index];
            let peers = stars
                .iter()
                .filter(|&&other| (words[other].rect[0] - star.rect[0]).abs() <= 8.0)
                .collect::<Vec<_>>();
            if peers.len() < 2 {
                continue;
            }
            let has_detached_text = peers.iter().any(|&&other| {
                let mark = &words[other];
                following_word(mark).is_some_and(|word| {
                    word.rect[0] - mark.rect[2] >= 12.0
                        && (140.0..=225.0).contains(&word.rect[0])
                        && word.text.chars().any(char::is_alphabetic)
                })
            });
            let has_left_text = words.iter().any(|word| {
                (word.baseline - star.baseline).abs() <= 2.8 && word.rect[0] < star.rect[0]
            });
            let detached =
                following_word(star).is_none_or(|word| word.rect[0] - star.rect[2] >= 12.0);
            if has_detached_text && !has_left_text && detached {
                discard[index] = true;
            }
        }
    }
    let mut start = 0;
    let mut last_heading_y = None;
    let mut scene_labels = Vec::new();
    let mut scene_label_prefixes = Vec::new();
    while let Some(first) = words.get(start) {
        let end = start
            + words[start..]
                .iter()
                .take_while(|w| (w.baseline - first.baseline).abs() <= 2.8)
                .count();
        let row = &words[start..end];
        let mut corrected_scene_number = None;
        let marker = |text: &str| {
            text.trim_matches(['*', '#', '.', ',', ':', '(', ')'])
                .to_ascii_uppercase()
        };
        if let Some(last) = row.last()
            && first.rect[0] < 90.0
            && last.rect[0] > 500.0
            && row.len() >= 3
        {
            let left = marker(&first.text);
            let right = marker(&last.text);
            let scene_label_number = |label: &str| {
                if label.is_empty() || label.len() > 4 {
                    return None;
                }
                label
                    .chars()
                    .map(|character| match character.to_ascii_uppercase() {
                        '0'..='9' => Some(character.to_ascii_uppercase()),
                        'O' => Some('0'),
                        'I' | 'L' | '|' => Some('1'),
                        'M' => Some('1'),
                        'Z' => Some('2'),
                        'S' => Some('5'),
                        'G' => Some('6'),
                        'B' => Some('8'),
                        'H' => Some('4'),
                        _ => None,
                    })
                    .collect::<Option<String>>()
            };
            let same_scene_number = scene_label_number(&left)
                .zip(scene_label_number(&right))
                .filter(|(left, right)| left == right)
                .map(|(number, _)| number);
            if let Some(number) = same_scene_number.as_ref()
                && first
                    .text
                    .chars()
                    .filter(|character| character.is_alphanumeric())
                    .count()
                    == 1
                && !left.chars().all(|character| character.is_ascii_digit())
                && right.chars().all(|character| character.is_ascii_digit())
            {
                corrected_scene_number = Some(number.clone());
                scene_label_prefixes.push((start, number.clone()));
                discard[end - 1] = true;
            }
            if let Some(number) = same_scene_number
                && is_scene_number_token(&number)
                && last_heading_y.is_some_and(|y| (0.0..=40.0).contains(&(first.baseline - y)))
            {
                discard[start] = true;
                discard[end - 1] = true;
                scene_labels.push((last_heading_y.unwrap_or(first.baseline), number));
            }
        }
        let heading = normalize_import_text(
            &row.iter()
                .enumerate()
                .map(|(index, word)| {
                    if index == 0 {
                        corrected_scene_number.as_deref().unwrap_or(&word.text)
                    } else {
                        &word.text
                    }
                })
                .collect::<Vec<_>>()
                .join(" "),
        );
        let is_heading_row =
            is_scene_heading(&heading.to_uppercase()) || is_numbered_location_line(&heading);
        if is_heading_row {
            last_heading_y = Some(first.baseline);
        }
        // Scanned scripts can produce a short, detached OCR token in the left
        // margin on the same baseline as dialogue (`O You mind...`, `co Yo...`)
        // or a character cue (`T DAWSON`). If that token is retained, its x
        // coordinate can move the entire line into the action column. Remove only
        // compact prefix tokens separated from the next word by a visibly large gap;
        // normal short words in action text remain joined at ordinary word spacing.
        if !is_heading_row {
            for (offset, pair) in row.windows(2).enumerate() {
                let prefix = &pair[0];
                let next = &pair[1];
                let compact = prefix
                    .text
                    .chars()
                    .filter(|character| character.is_alphanumeric())
                    .count();
                let detached_prefix = prefix.rect[0] < 140.0
                    && (1..=2).contains(&compact)
                    && next.rect[0] >= 90.0
                    && next.rect[0] - prefix.rect[2] >= 24.0;
                if detached_prefix {
                    discard[start + offset] = true;
                } else {
                    // Only inspect the compact prefix of a row. Later short words
                    // may be legitimate prose or dialogue.
                    break;
                }
            }
        }
        if first.rect[0] < 140.0 && is_scene_heading(&heading.to_uppercase()) {
            for (offset, pair) in row.windows(2).enumerate() {
                // A repeated scene label can be read as letters (21 -> Zi). Its isolated
                // right-margin position identifies it without guessing a replacement number.
                if pair[1].rect[0] > 530.0
                    && pair[1].rect[0] - pair[0].rect[2] > 36.0
                    && pair[1].text.chars().count() <= 4
                {
                    discard[start + offset + 1] = true;
                }
            }
        }
        if let Some(anchor) = row
            .iter()
            .position(|w| w.text.chars().any(char::is_alphabetic))
        {
            // A detached punctuation speck in the scanner margin must not move a
            // speech, cue or direction into the action margin. Real dialogue punctuation
            // (including a lone question mark in a dual-dialogue column) stays in place.
            if row[anchor].rect[0] >= 90.0 {
                for (offset, word) in row[..anchor].iter().enumerate() {
                    let detached_number = row[anchor].rect[0] >= 180.0
                        && row[anchor].rect[0] - word.rect[2] > 72.0
                        && word.text.chars().count() <= 2
                        && word.text.chars().all(|c| c.is_ascii_digit())
                        && !is_scene_heading(&heading.to_uppercase());
                    if (word.text.chars().all(|c| !c.is_alphanumeric()) || detached_number)
                        && word.rect[2] < 72.0
                        && row[anchor].rect[0] - word.rect[2] > 24.0
                    {
                        discard[start + offset] = true;
                    }
                }
            }
        }
        start = end;
    }
    for (index, number) in scene_label_prefixes {
        if let Some(word) = words.get_mut(index) {
            word.text = number;
        }
    }
    let mut tokens = Vec::new();
    let mut row_y = f32::NEG_INFINITY;
    for (index, word) in words.into_iter().enumerate() {
        if discard[index] {
            continue;
        }
        let text = word.text.trim();
        if text.is_empty() {
            continue;
        }
        if (word.baseline - row_y).abs() > 2.8 {
            row_y = word.baseline;
        }
        tokens.push(TextToken {
            geometry: None,
            underlines: Vec::new(),
            x: word.rect[0],
            y: row_y,
            char_width: (word.rect[2] - word.rect[0]) / text.chars().count().max(1) as f32,
            style: Default::default(),
            // Word boundaries from the recogniser are explicit, even when character boxes
            // touch. The normal screenplay line grouper also separates dual-dialogue columns.
            text: format!("{text} "),
        });
    }
    let mut lines = group_tokens_into_lines(tokens, page_height);
    for line in &mut lines {
        line.replace_text(normalize_import_text(&line.text));
    }
    for (y, number) in scene_labels {
        if let Some(heading) = lines.iter_mut().find(|line| {
            (line.y - y).abs() <= 2.8
                && (is_scene_heading(&line.text) || is_numbered_location_line(&line.text))
        }) && !heading.text.starts_with(&format!("{number} "))
        {
            heading.text = format!("{number} {}", heading.text);
        }
    }
    clean_ocr_lines(&mut lines, page_height);
    super::cleanup::clean_layout(&mut lines, page_height);
    lines
}

fn clean_ocr_lines(lines: &mut Vec<LineFragment>, page_height: f32) {
    for line in lines.iter_mut() {
        let text = line.text.trim();
        if (236.0..=365.0).contains(&line.min_x) {
            let clean = text
                .trim_start_matches(|c: char| {
                    c.is_whitespace()
                        || matches!(
                            c,
                            '?' | '"'
                                | '\''
                                | ':'
                                | ';'
                                | ','
                                | '.'
                                | '#'
                                | '+'
                                | '*'
                                | '|'
                                | '-'
                                | '—'
                                | '–'
                                | '‘'
                                | '’'
                                | '“'
                                | '”'
                        )
                })
                .trim_end_matches(|c: char| {
                    c.is_whitespace()
                        || matches!(
                            c,
                            '?' | '"'
                                | ':'
                                | ';'
                                | ','
                                | '#'
                                | '+'
                                | '*'
                                | '|'
                                | '-'
                                | '—'
                                | '–'
                                | '‘'
                                | '’'
                                | '“'
                                | '”'
                        )
                });
            // Keep initials and honorifics, but a speck after a whole name must not turn
            // PATTY into action or create a separate character named `?CAMILLE`.
            let clean = if !is_character_cue_line(clean) {
                clean.trim_end_matches(['.', ' '])
            } else {
                clean
            };
            if is_character_cue_line(clean) {
                line.text = clean.to_owned();
            }
        }
        let text = line.text.trim();
        if (180.0..=330.0).contains(&line.min_x) {
            if let Some(open) = text.find('(')
                && text[..open].chars().count() <= 3
                && text[..open].chars().all(|c| !c.is_alphanumeric())
            {
                line.text = text[open..].to_owned();
            } else if text.starts_with(['[', '{']) && text.ends_with(')') {
                line.text = format!("({}", &text[1..]);
            }
            line.text = line
                .text
                .replace("(0.S.)", "(O.S.)")
                .replace("{0.S.)", "(O.S.)")
                .replace("{O.S.)", "(O.S.)")
                .replace("(0.C.)", "(O.C.)")
                .replace("(V.0.)", "(V.O.)")
                .replace("(V.0O.)", "(V.O.)");
        }
        if line.min_x < 140.0
            && let Some(rest) = line.text.strip_prefix("I ")
            && is_scene_heading(rest)
        {
            line.text = format!("1 {rest}");
        }
    }
    // The recognition model sometimes renders a damaged I in CONTINUED as `?`.
    // Test the marker alone; never replace question marks in the screenplay's prose.
    lines.retain(|line| {
        let in_page_margin = line.y < 75.0 || line.y > page_height - 67.0;
        !is_continuation_marker(&line.text.replace('?', "I"), in_page_margin)
    });
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
#[path = "tests.rs"]
mod tests;
