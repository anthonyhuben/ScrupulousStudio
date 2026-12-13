//! CBZ archive writer for rendered document pages.
use crate::{Error, Result, zip};
use image::{ImageFormat, ImageReader};
use std::io::Cursor;

// These limits serve distribution archives. The CBZ OCR importer accepts smaller archives
// and fewer pages, so a valid export can exceed the scan budget when reopened in Studio.
const MAX_CBZ_EXPORT_BYTES: usize = 512 * 1024 * 1024;
const MAX_CBZ_EXPORT_PAGES: usize = u16::MAX as usize;
const WEBP_QUALITY: f32 = 90.0;
const WEBP_METHOD: u8 = 4;

/// Packages rendered PNG pages into a CBZ containing compressed WebP page images.
pub fn write_webp_pages(pages: &[Vec<u8>]) -> Result<Vec<u8>> {
    if pages.is_empty() {
        return Err(Error::Invalid(
            "There are no pages to export as CBZ.".into(),
        ));
    }
    if pages.len() > MAX_CBZ_EXPORT_PAGES {
        return Err(Error::Invalid(format!(
            "CBZ export supports at most {MAX_CBZ_EXPORT_PAGES} pages"
        )));
    }

    let mut encoded_pages = Vec::with_capacity(pages.len());
    let mut total_image_bytes = 0usize;
    for (index, png) in pages.iter().enumerate() {
        let mut reader = ImageReader::with_format(Cursor::new(png), ImageFormat::Png);
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(3_000);
        limits.max_image_height = Some(3_000);
        limits.max_alloc = Some(64 * 1024 * 1024);
        reader.limits(limits);
        let image = reader
            .decode()
            .map_err(|error| Error::Invalid(format!("Could not read rendered page PNG: {error}")))?
            .into_rgba8();

        // A CBZ viewer reads the image files directly, so avoid wrapping them in another
        // compression layer; quality 90 controls the irreversible PNG-to-WebP conversion.
        let image = webp_rust::ImageBuffer {
            width: image.width() as usize,
            height: image.height() as usize,
            rgba: image.into_raw(),
        };
        let config = webp_rust::LossyEncodingConfig {
            quality: WEBP_QUALITY,
            method: WEBP_METHOD,
            ..Default::default()
        };
        let webp = webp_rust::encode_lossy_with_config(&image, &config, None)
            .map_err(|error| Error::Invalid(format!("Could not encode WebP page: {error}")))?;
        total_image_bytes = total_image_bytes
            .checked_add(webp.len())
            .filter(|size| *size <= MAX_CBZ_EXPORT_BYTES)
            .ok_or_else(|| Error::Invalid("CBZ export exceeds the 512 MiB limit".into()))?;
        encoded_pages.push((format!("{:04}.webp", index + 1), webp));
    }

    let archive_entries = encoded_pages
        .iter()
        .map(|(path, bytes)| (path.as_str(), bytes.as_slice(), false))
        .collect::<Vec<_>>();
    let archive = zip::pack(&archive_entries)?;
    if archive.len() > MAX_CBZ_EXPORT_BYTES {
        return Err(Error::Invalid(
            "CBZ export exceeds the 512 MiB limit".into(),
        ));
    }
    Ok(archive)
}
