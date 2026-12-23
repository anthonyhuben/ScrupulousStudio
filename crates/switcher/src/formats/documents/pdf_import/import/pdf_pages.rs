use super::super::content_stream::parse_content_stream;
use super::super::content_stream::parse_content_stream_with_transform;
use super::super::fonts::{
    build_font_info_map, build_font_object_info_map, build_page_font_info_map, parse_cmaps,
};
use super::super::line_layout::group_tokens_into_lines;
use super::super::model::{LineFragment, TextToken};
use super::super::ocr::ScannedPage;
use super::super::pdf_structure::{
    collect_pages, extract_page_content_streams, extract_page_media_box_dimensions,
    extract_page_rotation, extract_page_view_box, extract_stream, find_subsequence,
    page_form_text_streams, page_has_image_xobjects, page_largest_scanned_image,
    page_scanned_images,
};
use super::super::progress::{ImportProgress, PdfImportEvent, PdfImportStage};
use super::super::screenplay::{is_scene_heading, is_shot, is_transition};
use super::super::source::PdfSourceProfile;
use super::super::text_quality::fragment_only_lines;
use crate::Result;
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub(super) struct ExtractedPages {
    pub(super) source_pages: Option<usize>,
    pub(super) pages_lines: Vec<Vec<LineFragment>>,
    /// Display-oriented MediaBox sizes in points, when available.
    pub(super) page_sizes: Vec<Option<(f32, f32)>>,
}

pub(super) fn extract_pdf_pages(
    pdf_bytes: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
    source_profile: &PdfSourceProfile,
    progress: &mut ImportProgress<'_>,
    run_ocr: bool,
) -> Result<ExtractedPages> {
    let cmaps = parse_cmaps(&objects);
    let fallback_fonts = build_font_info_map(&objects);
    let font_info_by_id = build_font_object_info_map(&objects);

    let page_obj_ids = collect_pages(&objects);
    let source_pages = (!page_obj_ids.is_empty()).then_some(page_obj_ids.len());
    // Rendering every page is an expensive last resort for PDFs whose text was
    // converted to vector outlines. Searchable PDFs can also have sparse cover
    // pages, so only enable this renderer when no page has a native text object.
    let has_native_text_operators = page_obj_ids.iter().any(|page_id| {
        objects.get(page_id).is_some_and(|page_body| {
            extract_page_content_streams(page_body, &objects)
                .iter()
                .any(|stream| {
                    find_subsequence(stream, b"BT").is_some()
                        && find_subsequence(stream, b"ET").is_some()
                })
        })
    });
    let mut pages_lines: Vec<Vec<LineFragment>> = Vec::new();
    let mut page_sizes = Vec::new();
    let mut first_page_title_flow = None;
    let mut ocr_pages = BTreeSet::new();
    #[cfg(not(target_arch = "wasm32"))]
    let mut raster_fallback_attempted = false;
    #[cfg(not(target_arch = "wasm32"))]
    let mut raster_fallback: Option<PdfPageRenderer> = None;

    if !page_obj_ids.is_empty() {
        let page_count = page_obj_ids.len();
        for (page_index, page_id) in page_obj_ids.iter().enumerate() {
            let Some(page_body) = objects.get(page_id) else {
                progress.page(page_index, page_count, 612.0, 792.0, 0)?;
                progress.emit(PdfImportEvent::PageFinished)?;
                pages_lines.push(Vec::new());
                page_sizes.push(None);
                continue;
            };
            let fonts =
                build_page_font_info_map(page_body, &objects, &font_info_by_id, &fallback_fonts);
            let media_dimensions =
                extract_page_media_box_dimensions(page_body, &objects).unwrap_or((612.0, 792.0));
            let page_box = extract_page_view_box(page_body, &objects).unwrap_or([
                0.0,
                0.0,
                media_dimensions.0,
                media_dimensions.1,
            ]);
            let page_width = page_box[2] - page_box[0];
            let page_height = page_box[3] - page_box[1];
            let page_transform = [1.0, 0.0, 0.0, 1.0, -page_box[0], -page_box[1]];
            let page_rotation = extract_page_rotation(page_body, &objects);
            let (view_width, view_height) = if matches!(page_rotation.rem_euclid(360), 90 | 270) {
                (page_height, page_width)
            } else {
                (page_width, page_height)
            };
            page_sizes.push(Some((view_width, view_height)));
            progress.page(
                page_index,
                page_count,
                view_width,
                view_height,
                page_rotation.rem_euclid(360),
            )?;
            progress.stage(PdfImportStage::ReadingText)?;
            let streams = extract_page_content_streams(page_body, &objects);
            let mut page_tokens = Vec::new();

            for decomp in streams {
                let tokens = parse_content_stream_with_transform(
                    &decomp,
                    &fonts,
                    &cmaps,
                    page_height,
                    page_transform,
                );
                page_tokens.extend(tokens);
                for form in page_form_text_streams(
                    &decomp,
                    page_body,
                    &objects,
                    &fonts,
                    &font_info_by_id,
                    page_transform,
                ) {
                    page_tokens.extend(parse_content_stream_with_transform(
                        &form.content,
                        &form.fonts,
                        &cmaps,
                        page_height,
                        form.matrix,
                    ));
                }
            }
            let page_tokens = deduplicate_overprinted_tokens(page_tokens);

            let title_flow_candidate = (page_index == 0 && page_rotation == 0)
                .then(|| title_flow_lines(&page_tokens, page_height))
                .flatten();
            let mut page_lines: Vec<LineFragment> =
                group_tokens_into_lines(page_tokens, page_height)
                    .into_iter()
                    .filter(|line| {
                        line.y >= 0.0
                            && line.y <= page_height
                            && line.min_x >= 0.0
                            && line.min_x <= page_width
                    })
                    .collect();
            rotate_lines_for_view(&mut page_lines, page_rotation, page_width, page_height);
            progress.text(&page_lines, None, page_lines.len(), page_lines.len(), false)?;
            let mut used_ocr = false;
            if run_ocr
                && page_needs_ocr(&page_lines, source_profile.ocr_character_threshold())
                && page_has_image_xobjects(page_body, &objects)
            {
                let mut placements = page_scanned_images(page_body, &objects);
                for placement in &mut placements {
                    placement.matrix[4] -= page_box[0];
                    placement.matrix[5] -= page_box[1];
                }
                let ocr_lines = if placements.is_empty() {
                    if let Some(image) = page_largest_scanned_image(page_body, &objects) {
                        super::super::ocr::recognize_scanned_page(
                            image,
                            page_width,
                            page_height,
                            page_rotation,
                            progress,
                        )?
                    } else {
                        ScannedPage::default()
                    }
                } else {
                    super::super::ocr::recognize_scanned_images_with_progress(
                        &placements,
                        page_width,
                        page_height,
                        page_rotation,
                        progress,
                    )?
                };
                used_ocr = select_ocr_text(
                    &mut page_lines,
                    ocr_lines,
                    (view_width, view_height),
                    progress,
                )?;
            }
            #[cfg(not(target_arch = "wasm32"))]
            if run_ocr
                && !has_native_text_operators
                && !used_ocr
                && page_needs_ocr(&page_lines, source_profile.ocr_character_threshold())
            {
                if !raster_fallback_attempted {
                    raster_fallback_attempted = true;
                    raster_fallback = PdfPageRenderer::new(pdf_bytes, page_count).ok();
                }
                if let Some(renderer) = &raster_fallback
                    && let Ok(png) = renderer.page_png(page_index)
                    && let Ok(decoded) = image::load_from_memory(&png)
                {
                    let raster = decoded.to_luma8();
                    if u64::from(raster.width()) * u64::from(raster.height()) <= 12_000_000 {
                        let recognized = super::super::ocr::recognize_rendered_page(
                            &raster,
                            view_width,
                            view_height,
                            progress,
                        )?;
                        used_ocr = select_ocr_text(
                            &mut page_lines,
                            recognized,
                            (view_width, view_height),
                            progress,
                        )?;
                    }
                }
            }
            if page_index == 0
                && page_rotation == 0
                && !used_ocr
                && !page_lines.iter().any(|line| {
                    is_scene_heading(&line.text)
                        || is_shot(&line.text)
                        || is_transition(&line.text, line.min_x)
                })
            {
                first_page_title_flow = title_flow_candidate;
            }
            progress.text(&page_lines, None, page_lines.len(), page_lines.len(), true)?;
            progress.emit(PdfImportEvent::PageFinished)?;
            pages_lines.push(page_lines);
            if used_ocr {
                ocr_pages.insert(page_index);
            }
        }
        progress.extracted(page_count)?;
    } else {
        // Fallback: collect all decompressed streams containing text operators
        progress.page(0, 1, 612.0, 792.0, 0)?;
        page_sizes.push(Some((612.0, 792.0)));
        progress.stage(PdfImportStage::ReadingText)?;
        let mut all_tokens = Vec::new();
        for body in objects.values() {
            if find_subsequence(body, b"stream").is_some() {
                let decomp = extract_stream(body, &objects);
                if find_subsequence(&decomp, b"BT").is_some()
                    && find_subsequence(&decomp, b"ET").is_some()
                {
                    let tokens = parse_content_stream(&decomp, &fallback_fonts, &cmaps, 792.0);
                    all_tokens.extend(tokens);
                }
            }
        }
        let lines = group_tokens_into_lines(all_tokens, 792.0);
        progress.text(&lines, None, lines.len(), lines.len(), true)?;
        progress.emit(PdfImportEvent::PageFinished)?;
        pages_lines.push(lines);
        progress.extracted(1)?;
    }

    if let Some(title_lines) = first_page_title_flow
        && let Some(first_page) = pages_lines.first_mut()
    {
        *first_page = title_lines;
    }

    // If no text tokens were decoded, there is no content to classify.
    super::super::ocr::normalize_screenplay_pages(&mut pages_lines, &ocr_pages);
    progress.layout_ready(&pages_lines)?;
    if pages_lines.iter().all(|p| p.is_empty()) {
        return Err(crate::Error::Invalid(
            "This PDF contains no extractable screenplay text. Scanned-page OCR supports JPEG, raw, Flate, LZW, RunLength, indexed gray/RGB/CMYK palettes, CCITT Group 3 1D, and Group 4 images placed directly or in Form XObjects, including multiple rotated or skewed image tiles. On desktop, vector-outline pages can also use Poppler's pdftoppm renderer when it is installed.".into(),
        ));
    }

    Ok(ExtractedPages {
        source_pages,
        pages_lines,
        page_sizes,
    })
}

/// Optional native fallback for pages that paint text as vector paths. PDF.js and the web
/// importer continue to use embedded text and image XObjects; desktop builds can render the
/// original PDF through Poppler and feed the resulting page raster into the bundled OCR engine.
#[cfg(not(target_arch = "wasm32"))]
struct PdfPageRenderer {
    directory: std::path::PathBuf,
    output_prefix: std::path::PathBuf,
    page_count: usize,
}

#[cfg(not(target_arch = "wasm32"))]
impl PdfPageRenderer {
    fn new(pdf_bytes: &[u8], page_count: usize) -> std::io::Result<Self> {
        use std::sync::atomic::{AtomicU64, Ordering};

        const MAX_RENDERED_PAGES: usize = 500;
        static NEXT_DIRECTORY: AtomicU64 = AtomicU64::new(0);
        if page_count == 0 || page_count > MAX_RENDERED_PAGES {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "PDF is outside the bounded vector-page rendering limit",
            ));
        }
        let sequence = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
        let directory = std::env::temp_dir().join(format!(
            "scrupulous-pdf-render-{}-{sequence}",
            std::process::id()
        ));
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            let mut builder = std::fs::DirBuilder::new();
            builder.mode(0o700).create(&directory)?;
        }
        #[cfg(not(unix))]
        {
            std::fs::create_dir(&directory)?;
        }
        let source = directory.join("source.pdf");
        let output_prefix = directory.join("page");
        if let Err(error) = std::fs::write(&source, pdf_bytes) {
            let _ = std::fs::remove_dir_all(&directory);
            return Err(error);
        }
        let rendered = std::process::Command::new("pdftoppm")
            .arg("-f")
            .arg("1")
            .arg("-l")
            .arg(page_count.to_string())
            .arg("-scale-to")
            .arg("3000")
            .arg("-png")
            .arg(&source)
            .arg(&output_prefix)
            .output();
        match rendered {
            Ok(output) if output.status.success() => {}
            Ok(output) => {
                let _ = std::fs::remove_dir_all(&directory);
                return Err(std::io::Error::other(format!(
                    "pdftoppm failed: {}",
                    String::from_utf8_lossy(&output.stderr).trim()
                )));
            }
            Err(error) => {
                let _ = std::fs::remove_dir_all(&directory);
                return Err(error);
            }
        }
        Ok(Self {
            directory,
            output_prefix,
            page_count,
        })
    }

    fn page_png(&self, page_index: usize) -> std::io::Result<Vec<u8>> {
        if page_index >= self.page_count {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "rendered page index is out of range",
            ));
        }
        let digits = self.page_count.to_string().len();
        let page_number = format!("{:0digits$}", page_index + 1);
        std::fs::read(
            self.output_prefix
                .with_file_name(format!("page-{page_number}.png")),
        )
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for PdfPageRenderer {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

/// Final Draft's Quartz PDFs can paint the same header or page-number text more than once.
/// Collapse only identical strings whose origins almost coincide, so legitimate repeated
/// words elsewhere on the page and nearby revision text remain untouched.
fn deduplicate_overprinted_tokens(tokens: Vec<TextToken>) -> Vec<TextToken> {
    let mut unique = Vec::with_capacity(tokens.len());
    let mut buckets: HashMap<(i64, i64), Vec<usize>> = HashMap::new();

    for token in tokens {
        if !token.x.is_finite() || !token.y.is_finite() {
            unique.push(token);
            continue;
        }
        let x_bucket = token.x.floor() as i64;
        let y_bucket = (token.y * 2.0).floor() as i64;
        let duplicate = (-1..=1).any(|x_offset| {
            (-1..=1).any(|y_offset| {
                buckets
                    .get(&(
                        x_bucket.saturating_add(x_offset),
                        y_bucket.saturating_add(y_offset),
                    ))
                    .is_some_and(|indices| {
                        indices.iter().any(|index| {
                            let existing = &unique[*index];
                            existing.text == token.text
                                && (existing.x - token.x).abs() <= 1.0
                                && (existing.y - token.y).abs() <= 0.5
                        })
                    })
            })
        });
        if duplicate {
            continue;
        }

        let index = unique.len();
        unique.push(token);
        buckets.entry((x_bucket, y_bucket)).or_default().push(index);
    }
    unique
}

fn rotate_lines_for_view(
    lines: &mut [LineFragment],
    rotation: i32,
    page_width: f32,
    page_height: f32,
) {
    for line in lines.iter_mut() {
        let (x, y) = match rotation.rem_euclid(360) {
            90 => (page_height - line.y, line.min_x),
            180 => (page_width - line.min_x, page_height - line.y),
            270 => (line.y, page_width - line.min_x),
            _ => (line.min_x, line.y),
        };
        line.min_x = x.max(0.0);
        line.y = y.max(0.0);
    }
    lines.sort_by(|left, right| {
        left.y
            .partial_cmp(&right.y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                left.min_x
                    .partial_cmp(&right.min_x)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
}

fn page_needs_ocr(lines: &[LineFragment], alphanumeric_threshold: usize) -> bool {
    if lines.is_empty() {
        return true;
    }
    let page_text = lines
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let text_quality = super::super::text_quality::assess_text(&page_text);
    let mut visible = 0usize;
    let mut alphanumeric = 0usize;
    let mut replacement = false;
    for character in lines.iter().flat_map(|line| line.text.chars()) {
        if !character.is_whitespace() {
            visible += 1;
        }
        if character.is_alphanumeric() {
            alphanumeric += 1;
        }
        replacement |= character == '\u{fffd}';
    }
    text_quality.is_suspicious()
        || replacement
        // A screenplay page normally contains several hundred readable characters. A small
        // residual text layer can coexist with a scanned page, so treat it as sparse and let
        // OCR supplement it.
        || alphanumeric < alphanumeric_threshold
        || (visible >= 80 && alphanumeric.saturating_mul(100) < visible.saturating_mul(35))
}

fn select_ocr_text(
    native: &mut Vec<LineFragment>,
    recognized: ScannedPage,
    page_size: (f32, f32),
    progress: &mut ImportProgress<'_>,
) -> Result<bool> {
    let ScannedPage {
        lines, rotation, ..
    } = recognized;
    if lines.is_empty() {
        return Ok(false);
    }
    progress.stage(PdfImportStage::RefiningText)?;
    progress.text(&lines, None, lines.len(), lines.len(), false)?;
    // Small decorative images often return only single marks. Preserve clean native
    // cover text without mixing in a page of fragments from supplemental OCR.
    if !page_needs_ocr(native, 0)
        && fragment_only_lines(lines.iter().map(|line| line.text.as_str()))
    {
        return Ok(false);
    }
    if native.is_empty() {
        *native = lines;
    } else {
        if rotation != 0 {
            rotate_lines_for_view(native, rotation, page_size.0, page_size.1);
        }
        merge_ocr_lines(native, lines);
    }
    Ok(true)
}

fn merge_ocr_lines(native: &mut Vec<LineFragment>, recognized: Vec<LineFragment>) {
    let native_page_text = native
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let native_page_quality = super::super::text_quality::assess_text(&native_page_text);
    native.retain(|existing| {
        let visible = existing
            .text
            .chars()
            .filter(|character| !character.is_whitespace())
            .count();
        let alphanumeric = existing
            .text
            .chars()
            .filter(|character| character.is_alphanumeric())
            .count();
        let source_quality = super::super::text_quality::assess_text(&existing.text);
        let overlapping_ocr = recognized.iter().find(|candidate| {
            (existing.y - candidate.y).abs() <= 6.0
                && (existing.min_x - candidate.min_x).abs() <= 36.0
        });
        let Some(candidate) = overlapping_ocr else {
            return true;
        };
        let candidate_quality = super::super::text_quality::assess_text(&candidate.text);
        let replaceable_garble = source_quality.hard_corruption
            || (native_page_quality.is_suspicious()
                && source_quality.suspicious_tokens > 0
                && candidate_quality.suspicious_tokens < source_quality.suspicious_tokens
                && candidate
                    .text
                    .chars()
                    .filter(|character| character.is_alphanumeric())
                    .count()
                    >= alphanumeric.min(6).max(3));
        let low_information =
            visible >= 8 && alphanumeric.saturating_mul(100) < visible.saturating_mul(35);
        !(replaceable_garble || low_information)
    });
    for candidate in recognized {
        if !native
            .iter()
            .any(|existing| same_line(existing, &candidate))
        {
            native.push(candidate);
        }
    }
    native.sort_by(|left, right| {
        left.y
            .partial_cmp(&right.y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                left.min_x
                    .partial_cmp(&right.min_x)
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
    });
}

fn same_line(left: &LineFragment, right: &LineFragment) -> bool {
    // OCR now reports a shared line baseline, like native text. A whole 18pt tolerance
    // swallowed repeated dialogue on adjacent 12pt rows ("Yes." / "Yes.").
    if (left.y - right.y).abs() > 6.0 || (left.min_x - right.min_x).abs() > 36.0 {
        return false;
    }
    let normalize = |text: &str| {
        text.chars()
            .filter(|character| character.is_alphanumeric())
            .map(|character| character.to_ascii_uppercase())
            .collect::<String>()
    };
    let left = normalize(&left.text);
    let right = normalize(&right.text);
    if left.is_empty() || right.is_empty() {
        return false;
    }
    if left == right {
        return true;
    }
    if left.len().max(right.len()) > 250 {
        return false;
    }
    let left = left.chars().collect::<Vec<_>>();
    let right = right.chars().collect::<Vec<_>>();
    let mut previous = (0..=right.len()).collect::<Vec<_>>();
    let mut current = vec![0; right.len() + 1];
    for (left_index, left_char) in left.iter().enumerate() {
        current[0] = left_index + 1;
        for (right_index, right_char) in right.iter().enumerate() {
            current[right_index + 1] = (previous[right_index + 1] + 1)
                .min(current[right_index] + 1)
                .min(previous[right_index] + usize::from(left_char != right_char));
        }
        std::mem::swap(&mut previous, &mut current);
    }
    let max_len = left.len().max(right.len());
    previous[right.len()].saturating_mul(100) <= max_len.saturating_mul(18)
}

fn title_flow_lines(tokens: &[TextToken], page_height: f32) -> Option<Vec<LineFragment>> {
    let unpositioned_count = tokens
        .iter()
        .filter(|token| token.x.abs() <= 0.1 && (token.y - page_height).abs() <= 1.0)
        .count();
    if unpositioned_count < 5 || unpositioned_count * 2 < tokens.len() {
        return None;
    }

    let lines: Vec<LineFragment> = tokens
        .iter()
        .filter(|token| {
            let text = token.text.trim();
            let letter_count = text
                .chars()
                .filter(|character| character.is_alphabetic())
                .count();
            let visible_count = text
                .chars()
                .filter(|character| !character.is_whitespace())
                .count();
            let likely_address =
                text.contains(',') && text.chars().any(|character| character.is_ascii_digit());
            !text.is_empty()
                && text.chars().count() <= 180
                && letter_count >= 2
                && (letter_count * 100 >= visible_count * 65 || likely_address)
        })
        .enumerate()
        .map(|(index, token)| LineFragment {
            style_ranges: Vec::new(),
            // Some cover pages use text transforms that leave every run at the
            // page origin. Keep their content-stream order for title parsing.
            y: 300.0 + index as f32 * 0.1,
            min_x: token.x,
            style: token.style,
            text: token.text.trim().to_string(),
        })
        .collect();
    (lines.len() >= 5).then_some(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, y: f32) -> LineFragment {
        LineFragment {
            style_ranges: Vec::new(),
            text: text.into(),
            y,
            min_x: 180.0,
            style: Default::default(),
        }
    }

    #[test]
    fn merging_ocr_keeps_repeated_dialogue_on_adjacent_rows() {
        let mut native = vec![line("Yes.", 100.0)];
        merge_ocr_lines(&mut native, vec![line("Yes.", 101.0), line("Yes.", 112.0)]);
        assert_eq!(native.len(), 2);
        assert_eq!(native[1].y, 112.0);
    }

    #[test]
    fn merging_ocr_replaces_corrupt_text_only_on_the_same_row() {
        let mut native = vec![line("\u{fffd}\u{fffd}", 100.0), line("Hello.", 112.0)];
        merge_ocr_lines(&mut native, vec![line("Hello.", 100.0)]);
        assert_eq!(native.len(), 2);
        assert!(native.iter().all(|line| line.text == "Hello."));
    }

    #[test]
    fn fragmented_supplemental_ocr_does_not_pollute_native_cover_text() -> Result<()> {
        let fragments = || ScannedPage {
            lines: (0..8)
                .map(|index| {
                    line(
                        if index == 3 { "ABC D" } else { "I" },
                        100.0 + index as f32 * 12.0,
                    )
                })
                .collect(),
            ..Default::default()
        };
        let mut progress = ImportProgress::default();
        let mut native = vec![line("SAMPLE COVER", 100.0)];
        assert!(!select_ocr_text(
            &mut native,
            fragments(),
            (612.0, 792.0),
            &mut progress
        )?);
        assert_eq!(native.len(), 1);
        native.clear();
        assert!(select_ocr_text(
            &mut native,
            fragments(),
            (612.0, 792.0),
            &mut progress
        )?);
        assert_eq!(native.len(), 8);
        Ok(())
    }
}
