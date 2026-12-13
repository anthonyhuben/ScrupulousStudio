//! PDF import orchestration. The stages live in `import/` by feature.
mod dual_dialogue;
mod embedded_source;
mod front_matter;
mod paragraphs;
mod pdf_pages;
mod screenplay_document;

use super::pdf_structure::{index_objects, pdf_payload, unsupported_encryption};
use super::progress::{ImportProgress, PdfImportEvent};
use super::source::profile_from_info;
use super::title_page::{extract_info_metadata, read_pdf_document_info};
use crate::Result;
use embedded_source::{matching_candidate, read_candidates};
use scrupulous_studio_doc::{Document, Paper};

pub fn read(bytes: &[u8]) -> Result<Document> {
    read_with_page_count(bytes).map(|(document, _)| document)
}

/// Imports a PDF and returns its page count when the page tree can be read.
pub fn read_with_page_count(bytes: &[u8]) -> Result<(Document, Option<usize>)> {
    read_with_progress(bytes, |_, _| {})
}

/// Imports a PDF and reports the page currently being processed and the page count.
/// `processed_pages` is zero-based while a page is in progress and equals `page_count`
/// when extraction has finished.
pub fn read_with_progress<F>(bytes: &[u8], mut progress: F) -> Result<(Document, Option<usize>)>
where
    F: FnMut(usize, usize),
{
    read_observed(
        bytes,
        ImportProgress {
            pages: Some(&mut progress),
            observer: None,
        },
        true,
    )
}

/// Import with live page images, draft text and extraction stages. Returning false
/// cancels import; a cancelled/failed import never produces a partial document.
pub fn read_with_updates<F>(bytes: &[u8], mut observer: F) -> Result<(Document, Option<usize>)>
where
    F: FnMut(PdfImportEvent<'_>) -> bool,
{
    read_observed(
        bytes,
        ImportProgress {
            pages: None,
            observer: Some(&mut observer),
        },
        true,
    )
}

/// Imports only text already present in the PDF. Pages without extractable text are left empty;
/// this path never prepares a page image or runs OCR.
pub fn read_text_layer(bytes: &[u8]) -> Result<Document> {
    read_observed(bytes, ImportProgress::default(), false).map(|(document, _)| document)
}

fn read_observed(
    bytes: &[u8],
    mut progress: ImportProgress<'_>,
    run_ocr: bool,
) -> Result<(Document, Option<usize>)> {
    if bytes.len() > crate::MAX_PDF_IMPORT_BYTES {
        return Err(crate::Error::Invalid(format!(
            "PDF exceeds {} MiB import limit",
            crate::MAX_PDF_IMPORT_BYTES / (1024 * 1024)
        )));
    }

    let pdf_bytes = pdf_payload(bytes)
        .ok_or_else(|| crate::Error::Invalid("File is not a valid PDF".into()))?;

    if let Some(encryption) = unsupported_encryption(pdf_bytes) {
        return Err(crate::Error::Invalid(format!(
            "This PDF uses {encryption}, which Scrupulous cannot currently decrypt. Save an unencrypted copy and retry."
        )));
    }

    let objects = index_objects(pdf_bytes);
    let pdf_info = read_pdf_document_info(pdf_bytes, &objects).unwrap_or_default();
    let source_profile = profile_from_info(&pdf_info, &objects);
    let embedded_candidates = read_candidates(&objects);
    let source_pages = super::pdf_structure::collect_pages(&objects);
    let source_page_count = (!source_pages.is_empty()).then_some(source_pages.len());
    let extracted = match pdf_pages::extract_pdf_pages(
        pdf_bytes,
        &objects,
        &source_profile,
        &mut progress,
        run_ocr,
    ) {
        Ok(extracted) => extracted,
        Err(error) => {
            if !matches!(
                &error,
                crate::Error::Invalid(message)
                    if message.starts_with("This PDF contains no extractable screenplay text.")
            ) {
                return Err(error);
            }
            let Some(mut source) = matching_candidate(
                embedded_candidates,
                pdf_info.title.as_deref(),
                pdf_info.author.as_deref(),
                pdf_info.keywords.as_deref(),
                &[],
                source_page_count,
            ) else {
                return Err(error);
            };
            extract_info_metadata(pdf_bytes, &objects, &mut source.document);
            source.document.validate()?;
            return Ok((source.document, source_page_count));
        }
    };
    let source_pages = extracted.source_pages;
    let inferred_paper = infer_document_paper(&extracted.page_sizes);
    // A matching editable attachment can preserve screenplay elements that page geometry
    // only approximates. Match it against page and metadata evidence before using its content.
    let embedded_source = matching_candidate(
        embedded_candidates,
        pdf_info.title.as_deref(),
        pdf_info.author.as_deref(),
        pdf_info.keywords.as_deref(),
        &extracted.pages_lines,
        source_pages,
    );
    // Reconstruction also drives draft preview updates. The final result can still come from
    // the attachment, and a cancelled reconstruction must end the import in either case.
    let reconstruction = screenplay_document::import_screenplay_document(
        pdf_bytes,
        &objects,
        extracted.pages_lines,
        &mut progress,
    );
    let mut document = match (embedded_source, reconstruction) {
        (Some(mut source), Ok(_)) => {
            extract_info_metadata(pdf_bytes, &objects, &mut source.document);
            source.document
        }
        (Some(mut source), Err(crate::Error::Invalid(message)))
            if message != "PDF import cancelled" =>
        {
            extract_info_metadata(pdf_bytes, &objects, &mut source.document);
            source.document
        }
        (Some(_), Err(error)) => return Err(error),
        (None, Ok(mut document)) => {
            for paragraph in &mut document.paragraphs {
                scrupulous_studio_doc::emphasis::mark_paragraph(paragraph);
            }
            document.validate()?;
            document
        }
        (None, Err(error)) => return Err(error),
    };
    if let Some(paper) = inferred_paper {
        document.paper = paper;
    }
    Ok((document, source_pages))
}

/// Infer the document's print paper from the dominant portrait page size. PDFs can contain
/// custom cover pages, appendices, or rotated inserts, so a single page is never decisive for
/// a multipage file.
fn infer_document_paper(page_sizes: &[Option<(f32, f32)>]) -> Option<Paper> {
    let mut counts: Vec<(Paper, usize)> = Vec::new();
    let mut portrait_pages = 0usize;
    for (width, height) in page_sizes.iter().flatten().copied() {
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= width {
            continue;
        }
        portrait_pages += 1;
        if let Some(paper) = paper_for_dimensions(width, height) {
            if let Some((_, count)) = counts.iter_mut().find(|(candidate, _)| *candidate == paper) {
                *count += 1;
            } else {
                counts.push((paper, 1));
            }
        }
    }

    let (paper, count) = counts.into_iter().max_by_key(|(_, count)| *count)?;
    (count * 2 > portrait_pages).then_some(paper)
}

fn paper_for_dimensions(width: f32, height: f32) -> Option<Paper> {
    let paper = Paper::ALL.iter().copied().min_by(|left, right| {
        paper_size_distance(width, height, *left)
            .total_cmp(&paper_size_distance(width, height, *right))
    })?;
    let (paper_width, paper_height) = paper.size();
    let width_error = (width / paper_width - 1.0).abs();
    let height_error = (height / paper_height - 1.0).abs();
    (width_error <= 0.04 && height_error <= 0.04).then_some(paper)
}

fn paper_size_distance(width: f32, height: f32, paper: Paper) -> f32 {
    let (paper_width, paper_height) = paper.size();
    ((width - paper_width) / paper_width).powi(2) + ((height - paper_height) / paper_height).powi(2)
}
