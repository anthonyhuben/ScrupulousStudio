//! Image-page ZIP archives adapted to the PDF screenplay OCR import pipeline.
use crate::{Error, MAX_CBZ_IMPORT_BYTES, MAX_PDF_IMPORT_BYTES, Result, pdf_import, zip};
use image::{ImageReader, Limits, Luma};
use std::{cmp::Ordering, io::Cursor, io::Write};

const MAX_CBZ_PAGES: usize = 500;
const MAX_CBZ_ENTRIES: usize = 10_000;
const MAX_CBZ_ENTRY_BYTES: usize = 64 * 1024 * 1024;
const MAX_CBZ_UNCOMPRESSED_BYTES: usize = 256 * 1024 * 1024;
const MAX_IMAGE_DIMENSION: u32 = 7_000;
const MAX_IMAGE_PIXELS: u64 = 40_000_000;
const MAX_TOTAL_IMAGE_PIXELS: u64 = 250_000_000;

pub fn read(bytes: &[u8]) -> Result<scrupulous_studio_doc::Document> {
    let pdf = to_multipage_pdf(bytes, || true)?;
    let document = pdf_import::read(&pdf)?;
    document.validate()?;
    Ok(document)
}

pub fn read_with_updates<F>(bytes: &[u8], observer: F) -> Result<scrupulous_studio_doc::Document>
where
    F: FnMut(pdf_import::PdfImportEvent<'_>) -> bool,
{
    read_with_updates_and_cancellation(bytes, observer, || true)
}

/// Scans an image archive and checks cancellation while preparing its pages and running OCR.
pub fn read_with_updates_and_cancellation<F, C>(
    bytes: &[u8],
    mut observer: F,
    mut should_continue: C,
) -> Result<scrupulous_studio_doc::Document>
where
    F: FnMut(pdf_import::PdfImportEvent<'_>) -> bool,
    C: FnMut() -> bool,
{
    let pdf = to_multipage_pdf(bytes, &mut should_continue)?;
    let (document, _) =
        pdf_import::read_with_updates(&pdf, |event| should_continue() && observer(event))?;
    document.validate()?;
    Ok(document)
}

fn to_multipage_pdf<F>(bytes: &[u8], mut should_continue: F) -> Result<Vec<u8>>
where
    F: FnMut() -> bool,
{
    if !should_continue() {
        return Err(Error::Invalid("Image archive scan cancelled".into()));
    }
    if bytes.len() > MAX_CBZ_IMPORT_BYTES {
        return Err(Error::Invalid(format!(
            "CBZ exceeds {} MiB import limit",
            MAX_CBZ_IMPORT_BYTES / (1024 * 1024)
        )));
    }
    if !bytes.starts_with(b"PK\x03\x04") {
        return Err(Error::Invalid("File is not a valid CBZ archive".into()));
    }

    let entry_count = zip::list_entry_paths(bytes)?.len();
    if entry_count > MAX_CBZ_ENTRIES {
        return Err(Error::Invalid(format!(
            "Image archive contains more than {MAX_CBZ_ENTRIES} entries"
        )));
    }
    let mut entries = zip::unpack_selected(
        bytes,
        MAX_CBZ_UNCOMPRESSED_BYTES,
        MAX_CBZ_ENTRY_BYTES,
        |_| true,
    )?;
    if !should_continue() {
        return Err(Error::Invalid("Image archive scan cancelled".into()));
    }
    // CBZ is a ZIP convention, not a strict manifest format: use image signatures to find pages,
    // then sort their paths naturally so page-2 comes before page-10 in the OCR reading order.
    entries.retain(|entry| crate::png_import::adaptive_image_format(&entry.data).is_some());
    if entries.is_empty() {
        return Err(Error::Invalid(
            "Image archive does not contain pages with supported JPEG, PNG, WebP, BMP, GIF, or TIFF signatures".into(),
        ));
    }
    if entries.len() > MAX_CBZ_PAGES {
        return Err(Error::Invalid(format!(
            "Image archive contains more than {MAX_CBZ_PAGES} scanned pages"
        )));
    }
    entries.sort_by(|left, right| natural_cmp(&left.path, &right.path));

    let mut pdf = b"%PDF-1.7\n".to_vec();
    append_limited(
        &mut pdf,
        format!(
            "1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n2 0 obj << /Type /Pages /Kids ["
        )
        .as_bytes(),
    )?;
    for index in 0..entries.len() {
        let page_object_id = 3 + index * 3;
        append_limited(&mut pdf, format!("{page_object_id} 0 R ").as_bytes())?;
    }
    append_limited(
        &mut pdf,
        format!("] /Count {} >> endobj\n", entries.len()).as_bytes(),
    )?;

    let mut total_pixels = 0u64;
    for (index, entry) in entries.iter().enumerate() {
        if !should_continue() {
            return Err(Error::Invalid("Image archive scan cancelled".into()));
        }
        let format = crate::png_import::adaptive_image_format(&entry.data).ok_or_else(|| {
            Error::Invalid(format!(
                "Unsupported image archive page contents: {}",
                entry.path
            ))
        })?;
        let mut reader = ImageReader::with_format(Cursor::new(&entry.data), format);
        let mut limits = Limits::default();
        limits.max_image_width = Some(MAX_IMAGE_DIMENSION);
        limits.max_image_height = Some(MAX_IMAGE_DIMENSION);
        limits.max_alloc = Some(256 * 1024 * 1024);
        reader.limits(limits);
        let image = reader
            .decode()
            .map_err(|error| {
                Error::Invalid(format!("Could not decode CBZ page {}: {error}", entry.path))
            })?
            .into_rgba8();
        let width = image.width();
        let height = image.height();
        let pixels = u64::from(width) * u64::from(height);
        total_pixels = total_pixels
            .checked_add(pixels)
            .filter(|total| *total <= MAX_TOTAL_IMAGE_PIXELS)
            .ok_or_else(|| {
                Error::Invalid("CBZ pages exceed the 250-megapixel total import limit".into())
            })?;
        if width == 0 || height == 0 || pixels > MAX_IMAGE_PIXELS {
            return Err(Error::Invalid(format!(
                "CBZ page {} exceeds the 7,000-pixel edge or 40-megapixel import limit",
                entry.path
            )));
        }

        // PDF scan recognition works on grayscale page images. Alpha is composited over white,
        // matching the existing PNG-to-PDF adapter and making transparent comic pages readable.
        let gray = image::GrayImage::from_fn(width, height, |x, y| {
            let pixel = image.get_pixel(x, y).0;
            let alpha = u32::from(pixel[3]);
            let luma = (u32::from(pixel[0]) * 54
                + u32::from(pixel[1]) * 183
                + u32::from(pixel[2]) * 19
                + 128)
                / 256;
            let white_composited = (luma * alpha + 255 * (255 - alpha) + 127) / 255;
            Luma([white_composited as u8])
        });

        let mut compressed = Vec::new();
        let mut encoder =
            flate2::write::ZlibEncoder::new(&mut compressed, flate2::Compression::default());
        encoder
            .write_all(gray.as_raw())
            .map_err(|error| Error::Invalid(format!("Could not prepare CBZ page: {error}")))?;
        encoder
            .finish()
            .map_err(|error| Error::Invalid(format!("Could not prepare CBZ page: {error}")))?;

        let scale = (612.0 / width as f32).min(792.0 / height as f32);
        let page_width = width as f32 * scale;
        let page_height = height as f32 * scale;
        let page_object_id = 3 + index * 3;
        let content_object_id = page_object_id + 1;
        let image_object_id = page_object_id + 2;
        let content = format!("q {page_width:.3} 0 0 {page_height:.3} 0 0 cm /Scan Do Q\n");
        append_limited(
            &mut pdf,
            format!(
                "{page_object_id} 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_width:.3} {page_height:.3}] /Resources << /XObject << /Scan {image_object_id} 0 R >> >> /Contents {content_object_id} 0 R >> endobj\n{content_object_id} 0 obj << /Length {} >> stream\n{}endstream endobj\n{image_object_id} 0 obj << /Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode /Length {} >> stream\n",
                content.len(),
                content,
                compressed.len(),
            )
            .as_bytes(),
        )?;
        append_limited(&mut pdf, &compressed)?;
        append_limited(&mut pdf, b"\nendstream endobj\n")?;
    }
    append_limited(&mut pdf, b"trailer << /Root 1 0 R >>\n%%EOF\n")?;
    Ok(pdf)
}

fn append_limited(output: &mut Vec<u8>, bytes: &[u8]) -> Result<()> {
    if output
        .len()
        .checked_add(bytes.len())
        .is_none_or(|size| size > MAX_PDF_IMPORT_BYTES)
    {
        return Err(Error::Invalid(format!(
            "Prepared CBZ pages exceed the {} MiB PDF import working limit",
            MAX_PDF_IMPORT_BYTES / (1024 * 1024)
        )));
    }
    output.extend_from_slice(bytes);
    Ok(())
}

fn natural_cmp(left: &str, right: &str) -> Ordering {
    let left_chars = left.chars().collect::<Vec<_>>();
    let right_chars = right.chars().collect::<Vec<_>>();
    let (mut i, mut j) = (0, 0);
    while i < left_chars.len() && j < right_chars.len() {
        if left_chars[i].is_ascii_digit() && right_chars[j].is_ascii_digit() {
            let left_start = i;
            let right_start = j;
            while i < left_chars.len() && left_chars[i].is_ascii_digit() {
                i += 1;
            }
            while j < right_chars.len() && right_chars[j].is_ascii_digit() {
                j += 1;
            }
            let left_digits = left_chars[left_start..i].iter().collect::<String>();
            let right_digits = right_chars[right_start..j].iter().collect::<String>();
            let left_significant = left_digits.trim_start_matches('0');
            let right_significant = right_digits.trim_start_matches('0');
            let order = left_significant
                .len()
                .cmp(&right_significant.len())
                .then_with(|| left_significant.cmp(right_significant));
            if order != Ordering::Equal {
                return order;
            }
        } else {
            let left_char = left_chars[i].to_lowercase().to_string();
            let right_char = right_chars[j].to_lowercase().to_string();
            let order = left_char.cmp(&right_char);
            if order != Ordering::Equal {
                return order;
            }
            i += 1;
            j += 1;
        }
    }
    (left_chars.len() - i)
        .cmp(&(right_chars.len() - j))
        .then_with(|| left.to_lowercase().cmp(&right.to_lowercase()))
        .then_with(|| left.cmp(right))
}
