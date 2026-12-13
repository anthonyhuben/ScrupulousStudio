//! Image scans adapted to the PDF import pipeline.
use crate::{Error, Result, pdf_import};
use image::{GrayImage, ImageFormat, ImageReader, Limits, Luma};
use std::io::{Cursor, Write};
use tiff::{
    ColorType as TiffColorType,
    decoder::{Decoder as TiffDecoder, DecodingResult},
};

pub const MAX_IMAGE_IMPORT_BYTES: usize = 64 * 1024 * 1024;
pub const MAX_PNG_IMPORT_BYTES: usize = MAX_IMAGE_IMPORT_BYTES;
const MAX_IMAGE_DIMENSION: u32 = 7_000;
const MAX_IMAGE_PIXELS: u64 = 40_000_000;
const MAX_SCAN_PAGES: usize = 500;
const MAX_TOTAL_IMAGE_PIXELS: u64 = 250_000_000;

pub fn read(bytes: &[u8]) -> Result<scrupulous_studio_doc::Document> {
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(Error::Invalid("File is not a valid PNG image".into()));
    }
    read_image(bytes, ImageFormat::Png)
}

/// Detects supported standalone scan images by content signature.
pub fn adaptive_image_format(bytes: &[u8]) -> Option<ImageFormat> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some(ImageFormat::Png)
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        Some(ImageFormat::Jpeg)
    } else if bytes.get(..12).is_some_and(|header| {
        header.starts_with(b"RIFF") && header.get(8..12).is_some_and(|kind| kind == b"WEBP")
    }) {
        Some(ImageFormat::WebP)
    } else if bytes.starts_with(b"BM") {
        Some(ImageFormat::Bmp)
    } else if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some(ImageFormat::Gif)
    } else if bytes.starts_with(b"II*\0")
        || bytes.starts_with(b"MM\0*")
        || bytes.starts_with(b"II+\0")
        || bytes.starts_with(b"MM\0+")
    {
        Some(ImageFormat::Tiff)
    } else {
        None
    }
}

/// Imports an adaptive scan image through the PDF OCR path.
pub fn read_adaptive_image(bytes: &[u8]) -> Result<scrupulous_studio_doc::Document> {
    let format = adaptive_image_format(bytes)
        .ok_or_else(|| Error::Invalid("File is not a supported scan image".into()))?;
    read_image(bytes, format)
}

/// Imports a recognized scan image while reporting PDF/OCR progress updates.
pub fn read_adaptive_image_with_updates<F>(
    bytes: &[u8],
    observer: F,
) -> Result<scrupulous_studio_doc::Document>
where
    F: FnMut(pdf_import::PdfImportEvent<'_>) -> bool,
{
    let format = adaptive_image_format(bytes)
        .ok_or_else(|| Error::Invalid("File is not a supported scan image".into()))?;
    read_image_with_updates(bytes, format, observer)
}

fn read_image(bytes: &[u8], format: ImageFormat) -> Result<scrupulous_studio_doc::Document> {
    let pdf = to_scan_pdf(bytes, format)?;
    let document = pdf_import::read(&pdf)?;
    document.validate()?;
    Ok(document)
}

pub fn read_with_updates<F>(bytes: &[u8], observer: F) -> Result<scrupulous_studio_doc::Document>
where
    F: FnMut(pdf_import::PdfImportEvent<'_>) -> bool,
{
    if !bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Err(Error::Invalid("File is not a valid PNG image".into()));
    }
    read_image_with_updates(bytes, ImageFormat::Png, observer)
}

fn read_image_with_updates<F>(
    bytes: &[u8],
    format: ImageFormat,
    observer: F,
) -> Result<scrupulous_studio_doc::Document>
where
    F: FnMut(pdf_import::PdfImportEvent<'_>) -> bool,
{
    let pdf = to_scan_pdf(bytes, format)?;
    let (document, _) = pdf_import::read_with_updates(&pdf, observer)?;
    document.validate()?;
    Ok(document)
}

fn to_scan_pdf(bytes: &[u8], format: ImageFormat) -> Result<Vec<u8>> {
    if format == ImageFormat::Tiff {
        to_multipage_tiff_pdf(bytes)
    } else {
        to_single_page_pdf(bytes, format)
    }
}

/// Preserves every page in a multipage TIFF instead of silently importing only its first IFD.
fn to_multipage_tiff_pdf(bytes: &[u8]) -> Result<Vec<u8>> {
    if bytes.len() > MAX_IMAGE_IMPORT_BYTES {
        return Err(Error::Invalid(format!(
            "TIFF exceeds {} MiB import limit",
            MAX_IMAGE_IMPORT_BYTES / (1024 * 1024)
        )));
    }

    let mut decoder = TiffDecoder::new(Cursor::new(bytes))
        .map_err(|error| Error::Invalid(format!("Could not read TIFF scan: {error}")))?;
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut page_count = 0usize;
    let mut total_pixels = 0u64;

    loop {
        if page_count == MAX_SCAN_PAGES {
            return Err(Error::Invalid(format!(
                "TIFF contains more than {MAX_SCAN_PAGES} scan pages"
            )));
        }
        let (width, height) = decoder
            .dimensions()
            .map_err(|error| Error::Invalid(format!("Could not read TIFF page size: {error}")))?;
        let pixels = u64::from(width) * u64::from(height);
        total_pixels = total_pixels
            .checked_add(pixels)
            .filter(|total| *total <= MAX_TOTAL_IMAGE_PIXELS)
            .ok_or_else(|| {
                Error::Invalid("TIFF pages exceed the 250-megapixel total import limit".into())
            })?;
        if width == 0
            || height == 0
            || width > MAX_IMAGE_DIMENSION
            || height > MAX_IMAGE_DIMENSION
            || pixels > MAX_IMAGE_PIXELS
        {
            return Err(Error::Invalid(format!(
                "TIFF page {} exceeds the 7,000-pixel edge or 40-megapixel import limit",
                page_count + 1
            )));
        }

        let color_type = decoder
            .colortype()
            .map_err(|error| Error::Invalid(format!("Could not read TIFF page color: {error}")))?;
        let decoded = decoder
            .read_image()
            .map_err(|error| Error::Invalid(format!("Could not decode TIFF page: {error}")))?;
        let gray = tiff_page_to_gray(width, height, color_type, decoded)?;
        append_tiff_page(&mut pdf, page_count, &gray)?;
        page_count += 1;

        if !decoder.more_images() {
            break;
        }
        decoder.next_image().map_err(|error| {
            Error::Invalid(format!("Could not advance to the next TIFF page: {error}"))
        })?;
    }

    let mut page_tree = b"1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n".to_vec();
    page_tree.extend_from_slice(b"2 0 obj << /Type /Pages /Kids [");
    for index in 0..page_count {
        let page_object_id = 3 + index * 3;
        page_tree.extend_from_slice(format!("{page_object_id} 0 R ").as_bytes());
    }
    page_tree.extend_from_slice(format!("] /Count {page_count} >> endobj\n").as_bytes());
    page_tree.extend_from_slice(b"trailer << /Root 1 0 R >>\n%%EOF\n");
    append_limited(&mut pdf, &page_tree)?;
    Ok(pdf)
}

fn tiff_page_to_gray(
    width: u32,
    height: u32,
    color_type: TiffColorType,
    decoded: DecodingResult,
) -> Result<GrayImage> {
    if matches!(color_type, TiffColorType::Gray(1 | 2 | 4)) {
        let TiffColorType::Gray(bit_depth) = color_type else {
            return Err(Error::Invalid("Unsupported TIFF grayscale layout".into()));
        };
        let DecodingResult::U8(samples) = decoded else {
            return Err(Error::Invalid(
                "Unsupported TIFF grayscale sample data".into(),
            ));
        };
        let row_bits = (width as usize)
            .checked_mul(usize::from(bit_depth))
            .ok_or_else(|| {
                Error::Invalid("TIFF page dimensions overflow the import limit".into())
            })?;
        let row_bytes = row_bits.div_ceil(8);
        let needed = row_bytes.checked_mul(height as usize).ok_or_else(|| {
            Error::Invalid("TIFF page dimensions overflow the import limit".into())
        })?;
        if samples.len() < needed {
            return Err(Error::Invalid(
                "TIFF page has incomplete packed image data".into(),
            ));
        }
        let mask = (1u8 << bit_depth) - 1;
        let scale = 255 / u16::from(mask);
        let mut gray = Vec::with_capacity((width as usize) * (height as usize));
        for row in samples[..needed].chunks_exact(row_bytes) {
            for x in 0..width as usize {
                let bit_offset = x * usize::from(bit_depth);
                let shift = 8 - usize::from(bit_depth) - bit_offset % 8;
                let sample = (row[bit_offset / 8] >> shift) & mask;
                gray.push((u16::from(sample) * scale) as u8);
            }
        }
        return GrayImage::from_raw(width, height, gray).ok_or_else(|| {
            Error::Invalid("Could not prepare TIFF page for scan recognition".into())
        });
    }

    let channels = match color_type {
        TiffColorType::Gray(_) => 1,
        TiffColorType::GrayA(_) => 2,
        TiffColorType::RGB(_) => 3,
        TiffColorType::RGBA(_) => 4,
        TiffColorType::CMYK(_) => 4,
        TiffColorType::CMYKA(_) => 5,
        _ => {
            return Err(Error::Invalid(format!(
                "Unsupported TIFF scan color layout: {color_type:?}"
            )));
        }
    };
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(channels))
        .ok_or_else(|| Error::Invalid("TIFF page dimensions overflow the import limit".into()))?;
    let mut gray = Vec::with_capacity((width as usize) * (height as usize));

    match decoded {
        DecodingResult::U8(samples) if color_type.bit_depth() <= 8 => {
            if samples.len() < expected {
                return Err(Error::Invalid(
                    "TIFF page has incomplete interleaved image data".into(),
                ));
            }
            for pixel in samples[..expected].chunks_exact(channels) {
                gray.push(tiff_pixel_luma(pixel, color_type));
            }
        }
        DecodingResult::U16(samples) if color_type.bit_depth() == 16 => {
            if samples.len() < expected {
                return Err(Error::Invalid(
                    "TIFF page has incomplete interleaved image data".into(),
                ));
            }
            for pixel in samples[..expected].chunks_exact(channels) {
                let mut pixel_8bit = [0u8; 5];
                for (destination, sample) in pixel_8bit.iter_mut().zip(pixel) {
                    *destination = ((u32::from(*sample) + 128) / 257) as u8;
                }
                gray.push(tiff_pixel_luma(&pixel_8bit[..channels], color_type));
            }
        }
        _ => {
            return Err(Error::Invalid(format!(
                "Unsupported TIFF scan sample layout: {color_type:?}"
            )));
        }
    }

    GrayImage::from_raw(width, height, gray)
        .ok_or_else(|| Error::Invalid("Could not prepare TIFF page for scan recognition".into()))
}

fn tiff_pixel_luma(pixel: &[u8], color_type: TiffColorType) -> u8 {
    let (red, green, blue, alpha) = match color_type {
        TiffColorType::Gray(_) => (pixel[0], pixel[0], pixel[0], 255),
        TiffColorType::GrayA(_) => (pixel[0], pixel[0], pixel[0], pixel[1]),
        TiffColorType::RGB(_) => (pixel[0], pixel[1], pixel[2], 255),
        TiffColorType::RGBA(_) => (pixel[0], pixel[1], pixel[2], pixel[3]),
        TiffColorType::CMYK(_) | TiffColorType::CMYKA(_) => {
            let cyan = u32::from(pixel[0]);
            let magenta = u32::from(pixel[1]);
            let yellow = u32::from(pixel[2]);
            let black = u32::from(pixel[3]);
            let red = (255 - ((cyan * (255 - black) + 127) / 255)) as u8;
            let green = (255 - ((magenta * (255 - black) + 127) / 255)) as u8;
            let blue = (255 - ((yellow * (255 - black) + 127) / 255)) as u8;
            let alpha = if matches!(color_type, TiffColorType::CMYKA(_)) {
                pixel[4]
            } else {
                255
            };
            (red, green, blue, alpha)
        }
        _ => (0, 0, 0, 255),
    };
    let luma = (u32::from(red) * 54 + u32::from(green) * 183 + u32::from(blue) * 19 + 128) / 256;
    ((luma * u32::from(alpha) + 255 * u32::from(255 - alpha) + 127) / 255) as u8
}

fn append_tiff_page(pdf: &mut Vec<u8>, index: usize, gray: &GrayImage) -> Result<()> {
    let width = gray.width();
    let height = gray.height();
    let scale = (612.0 / width as f32).min(792.0 / height as f32);
    let page_width = width as f32 * scale;
    let page_height = height as f32 * scale;
    let content = format!("q {page_width:.3} 0 0 {page_height:.3} 0 0 cm /Scan Do Q\n");
    let mut compressed = Vec::new();
    let mut encoder =
        flate2::write::ZlibEncoder::new(&mut compressed, flate2::Compression::default());
    encoder
        .write_all(gray.as_raw())
        .map_err(|error| Error::Invalid(format!("Could not prepare TIFF page: {error}")))?;
    encoder
        .finish()
        .map_err(|error| Error::Invalid(format!("Could not prepare TIFF page: {error}")))?;

    let page_object_id = 3 + index * 3;
    let content_object_id = page_object_id + 1;
    let image_object_id = page_object_id + 2;
    append_limited(
        pdf,
        format!(
            "{page_object_id} 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_width:.3} {page_height:.3}] /Resources << /XObject << /Scan {image_object_id} 0 R >> >> /Contents {content_object_id} 0 R >> endobj\n{content_object_id} 0 obj << /Length {} >> stream\n{}endstream endobj\n{image_object_id} 0 obj << /Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode /Length {} >> stream\n",
            content.len(),
            content,
            compressed.len(),
        )
        .as_bytes(),
    )?;
    append_limited(pdf, &compressed)?;
    append_limited(pdf, b"\nendstream endobj\n")
}

fn append_limited(output: &mut Vec<u8>, bytes: &[u8]) -> Result<()> {
    if output
        .len()
        .checked_add(bytes.len())
        .is_none_or(|size| size > MAX_IMAGE_IMPORT_BYTES)
    {
        return Err(Error::Invalid(format!(
            "Prepared TIFF pages exceed the {} MiB PDF import working limit",
            MAX_IMAGE_IMPORT_BYTES / (1024 * 1024)
        )));
    }
    output.extend_from_slice(bytes);
    Ok(())
}

fn to_single_page_pdf(bytes: &[u8], format: ImageFormat) -> Result<Vec<u8>> {
    if bytes.len() > MAX_IMAGE_IMPORT_BYTES {
        return Err(Error::Invalid(format!(
            "Image exceeds {} MiB import limit",
            MAX_IMAGE_IMPORT_BYTES / (1024 * 1024)
        )));
    }

    // The OCR pipeline already handles PDF pages and their geometry; wrap a decoded scan as a
    // one-page PDF so image imports reuse the same extraction, preview, and review flow.
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_IMAGE_DIMENSION);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|error| Error::Invalid(format!("Could not decode image: {error}")))?
        .into_rgba8();
    let width = image.width();
    let height = image.height();
    let pixel_count = u64::from(width) * u64::from(height);
    if width == 0
        || height == 0
        || width > MAX_IMAGE_DIMENSION
        || height > MAX_IMAGE_DIMENSION
        || pixel_count > MAX_IMAGE_PIXELS
    {
        return Err(Error::Invalid(
            "Image dimensions exceed the 7,000-pixel edge or 40-megapixel import limit".into(),
        ));
    }

    // Composite transparency over paper white, then use the exact grayscale scan path used by
    // image-only PDF pages. PDF page size follows the image aspect ratio and fits within Letter.
    let gray = image::GrayImage::from_fn(width, height, |x, y| {
        let pixel = image.get_pixel(x, y).0;
        let alpha = u32::from(pixel[3]);
        let luma =
            (u32::from(pixel[0]) * 54 + u32::from(pixel[1]) * 183 + u32::from(pixel[2]) * 19 + 128)
                / 256;
        let white_composited = (luma * alpha + 255 * (255 - alpha) + 127) / 255;
        Luma([white_composited as u8])
    });

    let scale = (612.0 / width as f32).min(792.0 / height as f32);
    let page_width = width as f32 * scale;
    let page_height = height as f32 * scale;
    let content = format!("q {page_width:.3} 0 0 {page_height:.3} 0 0 cm /Scan Do Q\n");
    let mut compressed = Vec::new();
    let mut encoder =
        flate2::write::ZlibEncoder::new(&mut compressed, flate2::Compression::default());
    encoder
        .write_all(gray.as_raw())
        .map_err(|error| Error::Invalid(format!("Could not prepare PNG scan: {error}")))?;
    encoder
        .finish()
        .map_err(|error| Error::Invalid(format!("Could not prepare PNG scan: {error}")))?;

    let mut pdf = format!(
        "%PDF-1.7\n\
         1 0 obj << /Type /Catalog /Pages 2 0 R >> endobj\n\
         2 0 obj << /Type /Pages /Kids [3 0 R] /Count 1 >> endobj\n\
         3 0 obj << /Type /Page /Parent 2 0 R /MediaBox [0 0 {page_width:.3} {page_height:.3}] /Resources << /XObject << /Scan 5 0 R >> >> /Contents 4 0 R >> endobj\n\
         4 0 obj << /Length {} >> stream\n{}endstream endobj\n\
         5 0 obj << /Type /XObject /Subtype /Image /Width {width} /Height {height} /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter /FlateDecode /Length {} >> stream\n",
        content.len(),
        content,
        compressed.len(),
    )
    .into_bytes();
    pdf.extend_from_slice(&compressed);
    pdf.extend_from_slice(b"\nendstream endobj\ntrailer << /Root 1 0 R >>\n%%EOF\n");
    if pdf.len() > MAX_IMAGE_IMPORT_BYTES {
        return Err(Error::Invalid(
            "Decoded image scan exceeds the PDF import working limit".into(),
        ));
    }
    Ok(pdf)
}
