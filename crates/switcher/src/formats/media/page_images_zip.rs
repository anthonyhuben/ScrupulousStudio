//! ZIP archives containing one rendered screenplay image per page.
use crate::{Error, Result, zip};
use image::{DynamicImage, ImageFormat, ImageReader};
use std::io::Cursor;

const MAX_EXPORT_BYTES: usize = 512 * 1024 * 1024;
pub const MAX_PAGE_IMAGE_ZIP_PAGES: usize = 999;
const WEBP_QUALITY: f32 = 90.0;
const WEBP_METHOD: u8 = 4;
const JPEG_QUALITY: u8 = 90;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageImageFormat {
    Webp,
    Png,
    Jpeg,
}

impl PageImageFormat {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Webp => "webp",
            Self::Png => "png",
            Self::Jpeg => "jpg",
        }
    }
}

/// Chooses the source filename when available, then the title-page title, then `Untitled`.
pub fn script_name(filename_stem: Option<&str>, title: &str) -> String {
    let candidate = filename_stem
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| title.trim());
    safe_script_name(candidate)
}

/// Packages rendered PNG pages into a ZIP archive with stable, naturally sortable filenames.
pub fn write_pages(
    pages: &[Vec<u8>],
    script_name: &str,
    format: PageImageFormat,
) -> Result<Vec<u8>> {
    if pages.is_empty() {
        return Err(Error::Invalid(
            "There are no pages to export as a ZIP archive.".into(),
        ));
    }
    if pages.len() > MAX_PAGE_IMAGE_ZIP_PAGES {
        return Err(Error::Invalid(format!(
            "Page-image ZIP export supports at most {MAX_PAGE_IMAGE_ZIP_PAGES} pages"
        )));
    }

    // Pages arrive as rendered PNGs. Convert only the requested lossy formats here; keeping PNG
    // untouched avoids an unnecessary decode/re-encode cycle and preserves its alpha channel.
    // Enforcing the byte budget during this loop would let large exports stop before every
    // page is copied or transcoded. The final ZIP size still needs its own check for overhead.
    let mut encoded_pages = Vec::with_capacity(pages.len());
    for png in pages {
        let bytes = match format {
            PageImageFormat::Png => png.clone(),
            PageImageFormat::Webp => encode_webp(png)?,
            PageImageFormat::Jpeg => encode_jpeg(png)?,
        };
        encoded_pages.push(bytes);
    }
    package_pages(script_name, format.extension(), encoded_pages, false)
}

/// Renders and packages vector SVG pages for a screenplay.
pub fn write_svg_pages(
    document: &scrupulous_studio_doc::Document,
    script_name: &str,
) -> Result<Vec<u8>> {
    let pages = crate::screenplay_svg::render_pages(document, MAX_PAGE_IMAGE_ZIP_PAGES)?;
    package_pages(script_name, "svg", pages, true)
}

fn package_pages(
    script_name: &str,
    extension: &str,
    pages: Vec<Vec<u8>>,
    compress: bool,
) -> Result<Vec<u8>> {
    if pages.is_empty() {
        return Err(Error::Invalid(
            "There are no pages to export as a ZIP archive.".into(),
        ));
    }
    if pages.len() > MAX_PAGE_IMAGE_ZIP_PAGES {
        return Err(Error::Invalid(format!(
            "Page-image ZIP export supports at most {MAX_PAGE_IMAGE_ZIP_PAGES} pages"
        )));
    }
    let script_name = safe_script_name(script_name);
    let mut total_image_bytes = 0usize;
    for page in &pages {
        total_image_bytes = total_image_bytes
            .checked_add(page.len())
            .filter(|size| *size <= MAX_EXPORT_BYTES)
            .ok_or_else(|| {
                Error::Invalid("Page-image ZIP export exceeds the 512 MiB limit".into())
            })?;
    }
    // Zero-padded one-based names preserve natural reading order in archive viewers and file lists.
    let named_pages = pages
        .iter()
        .enumerate()
        .map(|(index, bytes)| {
            (
                format!("{script_name}_{:03}.{extension}", index + 1),
                bytes.as_slice(),
            )
        })
        .collect::<Vec<_>>();
    let archive_entries = named_pages
        .iter()
        .map(|(path, bytes)| (path.as_str(), *bytes, compress))
        .collect::<Vec<_>>();
    let archive = zip::pack(&archive_entries)?;
    if archive.len() > MAX_EXPORT_BYTES {
        return Err(Error::Invalid(
            "Page-image ZIP export exceeds the 512 MiB limit".into(),
        ));
    }
    Ok(archive)
}

fn safe_script_name(script_name: &str) -> String {
    let sanitized = script_name
        .chars()
        .map(|character| {
            if character.is_control() || matches!(character, '/' | '\\' | ':') {
                '_'
            } else {
                character
            }
        })
        .take(100)
        .collect::<String>();
    let sanitized = sanitized.trim();
    if sanitized.is_empty() {
        "Untitled".into()
    } else {
        sanitized.into()
    }
}

fn decode_page_png(png: &[u8]) -> Result<image::RgbaImage> {
    let mut reader = ImageReader::with_format(Cursor::new(png), ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(3_000);
    limits.max_image_height = Some(3_000);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    reader
        .decode()
        .map(|image| image.into_rgba8())
        .map_err(|error| Error::Invalid(format!("Could not read rendered page PNG: {error}")))
}

fn encode_webp(png: &[u8]) -> Result<Vec<u8>> {
    let image = decode_page_png(png)?;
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
    webp_rust::encode_lossy_with_config(&image, &config, None)
        .map_err(|error| Error::Invalid(format!("Could not encode WebP page: {error}")))
}

fn encode_jpeg(png: &[u8]) -> Result<Vec<u8>> {
    let mut rgba = decode_page_png(png)?;
    // JPEG has no alpha channel. Composite against white before dropping alpha so transparent
    // margins and antialiased edges look like they do on a white page.
    for pixel in rgba.pixels_mut() {
        let alpha = u32::from(pixel[3]);
        for channel in &mut pixel.0[..3] {
            *channel = ((u32::from(*channel) * alpha + 255 * (255 - alpha)) / 255) as u8;
        }
    }
    let rgb = DynamicImage::ImageRgba8(rgba).to_rgb8();
    let mut encoded = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut encoded, JPEG_QUALITY)
        .encode_image(&DynamicImage::ImageRgb8(rgb))
        .map_err(|error| Error::Invalid(format!("Could not encode JPEG page: {error}")))?;
    Ok(encoded)
}
