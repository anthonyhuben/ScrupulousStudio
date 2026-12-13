//! OCR support for image-only PDF pages using embedded scan images.
mod cleanup;
mod preprocess;
mod recognition;

pub(super) use cleanup::normalize_screenplay_pages;

use super::pdf_structure::{
    ScanColorSpace, ScannedImagePlacement, ScannedImageXObject, contains_pdf_name,
    extract_dict_int, find_subsequence, sample_luma,
};
use super::progress::{ImportProgress, PdfImportStage};
use crate::{Error, Result};
use image::{GrayImage, ImageFormat, ImageReader, Limits};
pub(super) use recognition::ScannedPage;
use recognition::recognize_pixels_with_progress;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Cursor;

const MAX_IMAGE_DIMENSION: u32 = 7_000;
const MAX_SOURCE_IMAGE_PIXELS: u64 = 40_000_000;
const MAX_OCR_PIXELS: u64 = 12_000_000;
const MAX_PAGE_OCR_PIXELS: u64 = 48_000_000;
const MAX_PAGE_COMPOSITE_SAMPLES: u64 = 48_000_000;

pub(super) fn prepare_engine() -> Result<()> {
    recognition::prepare_engine()
}

/// Recognize a directly embedded scan image using the same page raster path as placed images.
pub(super) fn recognize_scanned_page(
    image: ScannedImageXObject,
    page_width: f32,
    page_height: f32,
    page_rotation: i32,
    progress: &mut ImportProgress<'_>,
) -> Result<ScannedPage> {
    let placement = ScannedImagePlacement {
        object_id: 0,
        image: std::sync::Arc::new(image),
        matrix: [page_width, 0.0, 0.0, page_height, 0.0, 0.0],
    };
    recognize_scanned_images_with_progress(
        &[placement],
        page_width,
        page_height,
        page_rotation,
        progress,
    )
}

pub(super) fn recognize_scanned_images_with_progress(
    images: &[ScannedImagePlacement],
    page_width: f32,
    page_height: f32,
    page_rotation: i32,
    progress: &mut ImportProgress<'_>,
) -> Result<ScannedPage> {
    progress.stage(PdfImportStage::PreparingScan)?;
    if images.is_empty() {
        return Ok(ScannedPage::default());
    }
    let rotation = page_rotation.rem_euclid(360);
    let (view_width, view_height) = if matches!(rotation, 90 | 270) {
        (page_height, page_width)
    } else {
        (page_width, page_height)
    };
    // As in PdfCraft, do not enlarge a low-resolution scan merely to reach 300 DPI.
    // Resampling cannot add detail and can blur Courier's thin strokes. Use the highest
    // native density among the page tiles, capped by the OCR resolution and pixel budgets.
    let native_scale = images
        .iter()
        .filter_map(|placement| {
            let width = extract_dict_int(&placement.image.dict, b"/Width")? as f64;
            let height = extract_dict_int(&placement.image.dict, b"/Height")? as f64;
            let [a, b, c, d, _, _] = placement.matrix;
            let across = f64::from(a).hypot(f64::from(b));
            let up = f64::from(c).hypot(f64::from(d));
            let density = (width / across).max(height / up);
            (density.is_finite() && density > 0.0).then_some(density)
        })
        .reduce(f64::max)
        .unwrap_or(300.0 / 72.0);
    let (raster_width, raster_height) =
        page_raster_dimensions(view_width, view_height, native_scale);
    if raster_width == 0 || raster_height == 0 {
        return Ok(ScannedPage::default());
    }
    let scale = raster_width as f32 / view_width;
    let raster_len = usize::try_from(u64::from(raster_width) * u64::from(raster_height))
        .map_err(|_| Error::Invalid("Scanned page is too large for OCR".into()))?;
    let mut pixels = vec![255_u8; raster_len];
    let mut remaining_uses = BTreeMap::<u32, usize>::new();
    for placement in images {
        *remaining_uses.entry(placement.object_id).or_default() += 1;
    }
    let mut decoded_images = BTreeMap::new();
    let mut skipped_images = BTreeSet::new();
    let mut decoded_pixels = 0_u64;
    let mut composite_samples = 0_u64;
    let mut composited_images = 0usize;
    for placement in images {
        progress.stage(PdfImportStage::PreparingScan)?;
        if skipped_images.contains(&placement.object_id) {
            continue;
        }
        if !decoded_images.contains_key(&placement.object_id) {
            let Some(image) = decode_scanned_image(
                &placement.image.dict,
                &placement.image.stream,
                placement.image.color_space.as_ref(),
            ) else {
                skipped_images.insert(placement.object_id);
                continue;
            };
            let image_pixels = u64::from(image.width()) * u64::from(image.height());
            if decoded_pixels.saturating_add(image_pixels) > MAX_PAGE_OCR_PIXELS {
                skipped_images.insert(placement.object_id);
                continue;
            }
            decoded_pixels += image_pixels;
            decoded_images.insert(placement.object_id, image);
        }
        let image = decoded_images
            .get(&placement.object_id)
            .ok_or_else(|| Error::Invalid("Could not retain scan image for OCR".into()))?;
        let image_pixels = u64::from(image.width()) * u64::from(image.height());
        let samples = composite_scan_image(
            &mut pixels,
            (raster_width, raster_height),
            image,
            placement.matrix,
            (page_width, page_height),
            rotation,
            scale,
            MAX_PAGE_COMPOSITE_SAMPLES.saturating_sub(composite_samples),
        );
        composite_samples = composite_samples.saturating_add(samples);
        composited_images += 1;
        if let Some(remaining) = remaining_uses.get_mut(&placement.object_id) {
            *remaining = remaining.saturating_sub(1);
            if *remaining == 0 {
                decoded_images.remove(&placement.object_id);
                decoded_pixels = decoded_pixels.saturating_sub(image_pixels);
            }
        }
    }
    if composited_images == 0 {
        return Ok(ScannedPage::default());
    }
    recognize_pixels_with_progress(
        &pixels,
        (raster_width, raster_height),
        view_width,
        view_height,
        progress,
    )
}

/// Recognize a page raster produced by a native PDF renderer. This covers PDFs whose text was
/// converted to vector outlines and therefore has neither text operators nor image XObjects.
pub(super) fn recognize_rendered_page(
    image: &GrayImage,
    page_width: f32,
    page_height: f32,
    progress: &mut ImportProgress<'_>,
) -> Result<ScannedPage> {
    recognition::recognize_pixels_with_progress(
        image.as_raw(),
        image.dimensions(),
        page_width,
        page_height,
        progress,
    )
}

fn page_raster_dimensions(page_width: f32, page_height: f32, native_scale: f64) -> (u32, u32) {
    if !page_width.is_finite()
        || !page_height.is_finite()
        || page_width <= 0.0
        || page_height <= 0.0
    {
        return (0, 0);
    }
    let mut scale = native_scale.clamp(1.0, 300.0 / 72.0);
    scale = scale
        .min(f64::from(MAX_IMAGE_DIMENSION) / f64::from(page_width))
        .min(f64::from(MAX_IMAGE_DIMENSION) / f64::from(page_height));
    let page_pixels = f64::from(page_width) * f64::from(page_height) * scale * scale;
    if page_pixels > MAX_OCR_PIXELS as f64 {
        scale = scale
            .min((MAX_OCR_PIXELS as f64 / (f64::from(page_width) * f64::from(page_height))).sqrt());
    }
    (
        (f64::from(page_width) * scale).floor().max(1.0) as u32,
        (f64::from(page_height) * scale).floor().max(1.0) as u32,
    )
}

fn composite_scan_image(
    page: &mut [u8],
    page_dimensions: (u32, u32),
    image: &GrayImage,
    matrix: [f32; 6],
    page_dimensions_points: (f32, f32),
    rotation: i32,
    scale: f32,
    sample_budget: u64,
) -> u64 {
    let [a, b, c, d, e, f] = matrix;
    let determinant = a * d - b * c;
    if !determinant.is_finite() || determinant.abs() <= 1.0e-8 {
        return 0;
    }
    let (page_width, page_height) = page_dimensions_points;
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for (u, v) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
        let x_user = a * u + c * v + e;
        let y_user = b * u + d * v + f;
        let (x_view, y_view) = user_to_view(x_user, y_user, page_width, page_height, rotation);
        min_x = min_x.min(x_view * scale);
        min_y = min_y.min(y_view * scale);
        max_x = max_x.max(x_view * scale);
        max_y = max_y.max(y_view * scale);
    }
    let x0 = min_x.floor().max(0.0) as u32;
    let y0 = min_y.floor().max(0.0) as u32;
    let x1 = max_x.ceil().min(page_dimensions.0 as f32).max(0.0) as u32;
    let y1 = max_y.ceil().min(page_dimensions.1 as f32).max(0.0) as u32;
    if x0 >= x1 || y0 >= y1 {
        return 0;
    }
    let samples = u64::from(x1 - x0) * u64::from(y1 - y0);
    if samples > sample_budget {
        return 0;
    }
    for y_pixel in y0..y1 {
        let y_view = (y_pixel as f32 + 0.5) / scale;
        for x_pixel in x0..x1 {
            let x_view = (x_pixel as f32 + 0.5) / scale;
            let (x_user, y_user) = view_to_user(x_view, y_view, page_width, page_height, rotation);
            let x_relative = x_user - e;
            let y_relative = y_user - f;
            let u = (d * x_relative - c * y_relative) / determinant;
            let v = (-b * x_relative + a * y_relative) / determinant;
            if !(0.0..=1.0).contains(&u) || !(0.0..=1.0).contains(&v) {
                continue;
            }
            let source_x = u * image.width() as f32 - 0.5;
            let source_y = (1.0 - v) * image.height() as f32 - 0.5;
            let value = sample_gray(image, source_x, source_y);
            let index = (y_pixel as usize)
                .saturating_mul(page_dimensions.0 as usize)
                .saturating_add(x_pixel as usize);
            if let Some(pixel) = page.get_mut(index) {
                *pixel = value;
            }
        }
    }
    samples
}

fn sample_gray(image: &GrayImage, x: f32, y: f32) -> u8 {
    let x = x.clamp(0.0, image.width().saturating_sub(1) as f32);
    let y = y.clamp(0.0, image.height().saturating_sub(1) as f32);
    let x0 = x.floor() as u32;
    let y0 = y.floor() as u32;
    let x1 = (x0 + 1).min(image.width() - 1);
    let y1 = (y0 + 1).min(image.height() - 1);
    let x_fraction = x - x0 as f32;
    let y_fraction = y - y0 as f32;
    let top = f32::from(image.get_pixel(x0, y0)[0]) * (1.0 - x_fraction)
        + f32::from(image.get_pixel(x1, y0)[0]) * x_fraction;
    let bottom = f32::from(image.get_pixel(x0, y1)[0]) * (1.0 - x_fraction)
        + f32::from(image.get_pixel(x1, y1)[0]) * x_fraction;
    (top * (1.0 - y_fraction) + bottom * y_fraction).round() as u8
}

fn user_to_view(x: f32, y: f32, width: f32, height: f32, rotation: i32) -> (f32, f32) {
    match rotation {
        90 => (y, x),
        180 => (width - x, y),
        270 => (height - y, width - x),
        _ => (x, height - y),
    }
}

fn view_to_user(x: f32, y: f32, width: f32, height: f32, rotation: i32) -> (f32, f32) {
    match rotation {
        90 => (y, x),
        180 => (width - x, y),
        270 => (width - y, height - x),
        _ => (x, height - y),
    }
}

fn decode_scanned_image(
    image_dict: &[u8],
    image_stream: &[u8],
    color_space: Option<&ScanColorSpace>,
) -> Option<GrayImage> {
    // Outer Flate/ASCII filters have already been removed. Select the terminal codec,
    // so a Flate-wrapped JPEG is not mistaken for raw sample data.
    if contains_pdf_name(image_dict, b"DCTDecode") || contains_pdf_name(image_dict, b"DCT") {
        decode_jpeg_image(image_stream)
    } else if contains_pdf_name(image_dict, b"CCITTFaxDecode")
        || contains_pdf_name(image_dict, b"CCF")
    {
        decode_ccitt_image(image_dict, image_stream)
    } else {
        // Flate/LZW/RunLength/ASCII wrappers and uncompressed samples share this path.
        decode_flate_image(image_dict, image_stream, color_space)
    }
}

fn decode_jpeg_image(jpeg_bytes: &[u8]) -> Option<GrayImage> {
    let mut reader = ImageReader::with_format(Cursor::new(jpeg_bytes), ImageFormat::Jpeg);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_IMAGE_DIMENSION);
    limits.max_alloc = Some(160 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?.into_luma8();
    let pixel_count = u64::from(image.width()).checked_mul(u64::from(image.height()))?;
    (image.width() <= MAX_IMAGE_DIMENSION
        && image.height() <= MAX_IMAGE_DIMENSION
        && pixel_count <= MAX_SOURCE_IMAGE_PIXELS)
        .then_some(image)
}

fn decode_flate_image(
    image_dict: &[u8],
    decoded: &[u8],
    color_space: Option<&ScanColorSpace>,
) -> Option<GrayImage> {
    let (Some(width), Some(height)) = (
        extract_dict_int(image_dict, b"/Width").and_then(|value| u32::try_from(value).ok()),
        extract_dict_int(image_dict, b"/Height").and_then(|value| u32::try_from(value).ok()),
    ) else {
        return None;
    };
    let Some(pixels) = u64::from(width).checked_mul(u64::from(height)) else {
        return None;
    };
    if width == 0
        || height == 0
        || width > MAX_IMAGE_DIMENSION
        || height > MAX_IMAGE_DIMENSION
        || pixels > MAX_SOURCE_IMAGE_PIXELS
    {
        return None;
    }

    let palette = match color_space {
        Some(ScanColorSpace::Indexed(palette)) if !palette.is_empty() => Some(palette),
        _ => None,
    };
    let direct_components = match color_space {
        Some(ScanColorSpace::Direct(count)) => Some(*count),
        _ => None,
    };
    let name = image_name_after(image_dict, b"/ColorSpace");
    let components = match name.as_deref() {
        _ if palette.is_some() => 1,
        Some("DeviceGray" | "G") => 1,
        Some("DeviceRGB" | "RGB") => 3,
        Some("DeviceCMYK" | "CMYK") => 4,
        _ if direct_components.is_some_and(|count| matches!(count, 1 | 3 | 4)) => {
            direct_components.unwrap_or(1)
        }
        _ if pdf_boolean_after(image_dict, b"/ImageMask") == Some(true) => 1,
        _ => return None,
    };
    let bits = extract_dict_int(image_dict, b"/BitsPerComponent")
        .or_else(|| extract_dict_int(image_dict, b"/BPC"))
        .unwrap_or_else(|| {
            if pdf_boolean_after(image_dict, b"/ImageMask") == Some(true) {
                1
            } else {
                8
            }
        });
    if !matches!(bits, 1 | 2 | 4 | 8 | 16) || (palette.is_some() && bits == 16) {
        return None;
    }

    let Some(row_bits) = usize::try_from(width)
        .ok()
        .and_then(|width| width.checked_mul(components))
        .and_then(|value| value.checked_mul(bits))
    else {
        return None;
    };
    let row_bytes = row_bits.saturating_add(7) / 8;
    let Some(required) = row_bytes.checked_mul(height as usize) else {
        return None;
    };
    if row_bytes == 0 || decoded.len() < required {
        return None;
    }

    let output_components = 1;
    let Some(output_len) = usize::try_from(pixels)
        .ok()
        .and_then(|count| count.checked_mul(output_components))
    else {
        return None;
    };
    let max_sample = (1_u32 << bits) - 1;
    // ISO 32000-1 table 90: Indexed defaults to [0, 2^bits - 1], not [0, hival].
    let default_high = if palette.is_some() {
        max_sample as f32
    } else {
        1.0
    };
    let decode_ranges = decode_ranges(image_dict, components, default_high);
    let indexed_samples = if let Some(palette) = palette {
        let (low, high) = decode_ranges
            .first()
            .copied()
            .unwrap_or((0.0, default_high));
        if !low.is_finite() || !high.is_finite() {
            return None;
        }
        let samples = (0..=max_sample)
            .map(|raw| {
                let index = (low + raw as f32 / max_sample as f32 * (high - low))
                    .round()
                    .clamp(0.0, palette.len().saturating_sub(1) as f32)
                    as usize;
                palette.get(index).copied()
            })
            .collect::<Option<Vec<_>>>()?;
        Some(samples)
    } else {
        None
    };
    let mut output = Vec::with_capacity(output_len);
    for y in 0..height as usize {
        let Some(row) = decoded.get(y * row_bytes..(y + 1) * row_bytes) else {
            return None;
        };
        for x in 0..width as usize {
            if let Some(samples) = &indexed_samples {
                output.push(*samples.get(read_sample(row, x, bits)? as usize)?);
                continue;
            }
            let mut sample = [0_u8; 4];
            for (component, value) in sample.iter_mut().take(components).enumerate() {
                let sample_index = x * components + component;
                let Some(raw) = read_sample(row, sample_index, bits) else {
                    return None;
                };
                let (low, high) = decode_ranges.get(component).copied().unwrap_or((0.0, 1.0));
                let normalized = low + raw as f32 / max_sample as f32 * (high - low);
                *value = (normalized.clamp(0.0, 1.0) * 255.0).round() as u8;
            }
            output.push(sample_luma(&sample[..components])?);
        }
    }

    GrayImage::from_raw(width, height, output)
}

fn image_name_after(dict: &[u8], key: &[u8]) -> Option<String> {
    let start = find_subsequence(dict, key)?.checked_add(key.len())?;
    let tail = dict.get(start..)?;
    let name_start = tail.iter().position(|byte| !byte.is_ascii_whitespace())?;
    let name = tail.get(name_start..)?;
    let name = name.strip_prefix(b"/")?;
    let end = name
        .iter()
        .position(|byte| byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>' | b'[' | b']'))
        .unwrap_or(name.len());
    std::str::from_utf8(name.get(..end)?)
        .ok()
        .map(str::to_owned)
}

fn pdf_boolean_after(dict: &[u8], key: &[u8]) -> Option<bool> {
    let start = find_subsequence(dict, key)?.checked_add(key.len())?;
    let tail = dict.get(start..)?;
    let value_start = tail.iter().position(|byte| !byte.is_ascii_whitespace())?;
    let value = tail.get(value_start..)?;
    if value.starts_with(b"true") {
        Some(true)
    } else if value.starts_with(b"false") {
        Some(false)
    } else {
        None
    }
}

fn decode_ranges(dict: &[u8], components: usize, default_high: f32) -> Vec<(f32, f32)> {
    let mut search_from = 0;
    while let Some(position) = dict
        .get(search_from..)
        .and_then(|slice| find_subsequence(slice, b"/Decode"))
    {
        let key_start = search_from + position;
        let key_end = key_start + b"/Decode".len();
        if dict
            .get(key_end)
            .is_some_and(|byte| byte.is_ascii_alphanumeric())
        {
            search_from = key_end;
            continue;
        }
        let Some(tail) = dict.get(key_end..) else {
            break;
        };
        let Some(array_start) = tail.iter().position(|byte| !byte.is_ascii_whitespace()) else {
            break;
        };
        if tail.get(array_start) != Some(&b'[') {
            search_from = key_end;
            continue;
        }
        let Some(array) = tail.get(array_start + 1..) else {
            break;
        };
        let Some(array_end) = array.iter().position(|byte| *byte == b']') else {
            break;
        };
        let Some(values) = array
            .get(..array_end)
            .and_then(|slice| std::str::from_utf8(slice).ok())
        else {
            break;
        };
        let values = values
            .split_ascii_whitespace()
            .filter_map(|value| value.parse::<f32>().ok())
            .collect::<Vec<_>>();
        if values.len() >= components.saturating_mul(2) {
            return (0..components)
                .map(|index| (values[index * 2], values[index * 2 + 1]))
                .collect();
        }
        return Vec::new();
    }
    vec![(0.0, default_high); components]
}

fn read_sample(row: &[u8], sample_index: usize, bits: usize) -> Option<u32> {
    let bit_offset = sample_index.checked_mul(bits)?;
    if bits == 16 {
        let byte = bit_offset / 8;
        let high = *row.get(byte)?;
        let low = *row.get(byte + 1)?;
        return Some(u16::from_be_bytes([high, low]) as u32);
    }
    let byte = *row.get(bit_offset / 8)?;
    let shift = 8_usize.checked_sub(bits + bit_offset % 8)?;
    let mask = (1_u32 << bits) - 1;
    Some(((byte as u32) >> shift) & mask)
}

fn decode_ccitt_image(image_dict: &[u8], compressed: &[u8]) -> Option<GrayImage> {
    let Some(image_width) =
        extract_dict_int(image_dict, b"/Width").and_then(|width| u32::try_from(width).ok())
    else {
        return None;
    };
    let Some(image_height) =
        extract_dict_int(image_dict, b"/Height").and_then(|height| u32::try_from(height).ok())
    else {
        return None;
    };
    let k = extract_dict_signed_int(image_dict, b"/K").unwrap_or(0);
    if k > 0 {
        // Positive K is mixed one- and two-dimensional Group 3, which fax does not decode.
        return None;
    }

    let image_width = extract_dict_int(image_dict, b"/Columns")
        .and_then(|width| u32::try_from(width).ok())
        .unwrap_or(image_width);
    let image_height = extract_dict_int(image_dict, b"/Rows")
        .and_then(|height| u32::try_from(height).ok())
        .filter(|height| *height > 0)
        .unwrap_or(image_height);
    let Some(source_pixels) = u64::from(image_width).checked_mul(u64::from(image_height)) else {
        return None;
    };
    if image_width == 0
        || image_height == 0
        || image_width > MAX_IMAGE_DIMENSION
        || image_height > MAX_IMAGE_DIMENSION
        || source_pixels > MAX_SOURCE_IMAGE_PIXELS
    {
        return None;
    }

    let Some(pixel_count) = image_width.checked_mul(image_height) else {
        return None;
    };
    let Some(pixel_count) = usize::try_from(pixel_count).ok() else {
        return None;
    };
    let mut pixels = vec![255; pixel_count];
    let mut row = 0_u32;
    let mut write_row = |edges: &[u32]| {
        if row < image_height {
            let start = (row * image_width) as usize;
            for (column, color) in fax::decoder::pels(edges, image_width)
                .take(image_width as usize)
                .enumerate()
            {
                if let Some(pixel) = pixels.get_mut(start.saturating_add(column)) {
                    *pixel = match color {
                        fax::Color::White => 255,
                        fax::Color::Black => 0,
                    };
                }
            }
        }
        row += 1;
    };
    let decoded = if k < 0 {
        fax::decoder::decode_g4(
            compressed.iter().copied(),
            image_width,
            Some(image_height),
            &mut write_row,
        )
    } else {
        fax::decoder::decode_g3(compressed.iter().copied(), &mut write_row)
    };
    if decoded.is_none() && row == 0 {
        return None;
    }

    GrayImage::from_raw(image_width, image_height, pixels)
}

fn extract_dict_signed_int(dict: &[u8], key: &[u8]) -> Option<i32> {
    let position = find_subsequence(dict, key)? + key.len();
    let value = dict.get(position..)?;
    let start = value.iter().position(|byte| !byte.is_ascii_whitespace())?;
    let value = &value[start..];
    let end = value
        .iter()
        .position(|byte| byte.is_ascii_whitespace() || *byte == b'/' || *byte == b'>')
        .unwrap_or(value.len());
    std::str::from_utf8(&value[..end]).ok()?.parse().ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod decoder_tests {
    use super::*;
    use image::Luma;

    #[test]
    fn decodes_raw_packed_and_inverted_scan_samples() {
        let image = decode_scanned_image(
            b"<< /Width 8 /Height 1 /ColorSpace /DeviceGray /BitsPerComponent 1 /Decode [1 0] >>",
            &[0b11110000],
            None,
        )
        .unwrap();
        assert_eq!(image.as_raw(), &[0, 0, 0, 0, 255, 255, 255, 255]);
        assert!(
            decode_scanned_image(
                b"<< /Width 70000 /Height 70000 /ColorSpace /DeviceGray >>",
                &[],
                None
            )
            .is_none()
        );
        assert!(
            decode_scanned_image(
                b"<< /Width 20 /Height 20 /ColorSpace /DeviceRGB >>",
                &[0; 4],
                None
            )
            .is_none()
        );
    }

    #[test]
    fn indexed_samples_respect_packing_palette_order_decode_ranges_and_clamping() {
        let palette = ScanColorSpace::Indexed(vec![255, 0]);
        let image = decode_scanned_image(
            b"<< /Width 3 /Height 2 /ColorSpace 8 0 R /BitsPerComponent 1 >>",
            &[0b01000000, 0b10100000],
            Some(&palette),
        )
        .unwrap();
        assert_eq!(image.as_raw(), &[255, 0, 255, 0, 255, 0]);
        let image = decode_scanned_image(
            b"<< /Width 3 /Height 1 /ColorSpace 8 0 R /BitsPerComponent 1 /Decode [1 0] >>",
            &[0b01000000],
            Some(&palette),
        )
        .unwrap();
        assert_eq!(image.as_raw(), &[0, 255, 0]);
        let palette = ScanColorSpace::Indexed(vec![17, 34]);
        let image = decode_scanned_image(
            b"<< /Width 4 /Height 1 /ColorSpace 8 0 R /BitsPerComponent 2 >>",
            &[0b00011011],
            Some(&palette),
        )
        .unwrap();
        assert_eq!(
            image.as_raw(),
            &[17, 34, 34, 34],
            "indices default to [0, 3], then clamp to hival"
        );
        let palette = ScanColorSpace::Indexed((0..=255).collect());
        for (bits, data, expected) in [
            (4, vec![0x1f], vec![1, 15]),
            (8, vec![17, 250], vec![17, 250]),
        ] {
            let dict =
                format!("<< /Width 2 /Height 1 /ColorSpace 8 0 R /BitsPerComponent {bits} >>");
            assert_eq!(
                decode_scanned_image(dict.as_bytes(), &data, Some(&palette))
                    .unwrap()
                    .as_raw(),
                &expected
            );
        }
        assert!(
            decode_scanned_image(
                b"<< /Width 3 /Height 2 /ColorSpace 8 0 R /BitsPerComponent 1 >>",
                &[0],
                Some(&palette)
            )
            .is_none()
        );
        assert!(
            decode_scanned_image(
                b"<< /Width 1 /Height 1 /ColorSpace 8 0 R /BitsPerComponent 16 >>",
                &[0, 0],
                Some(&palette)
            )
            .is_none()
        );
    }

    #[test]
    fn flate_wrapped_jpeg_uses_the_terminal_codec() {
        let image = GrayImage::from_pixel(8, 8, Luma([200]));
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new(&mut jpeg)
            .encode_image(&image)
            .unwrap();
        let decoded = decode_scanned_image(b"<< /Width 8 /Height 8 /ColorSpace /DeviceGray /BitsPerComponent 8 /Filter [/FlateDecode /DCTDecode] >>",
            &jpeg, None).unwrap();
        assert_eq!(decoded.dimensions(), (8, 8));
        assert!((i16::from(decoded.get_pixel(0, 0)[0]) - 200).abs() < 3);
    }

    #[test]
    fn raster_resolution_respects_native_scan_and_resource_limits() {
        assert_eq!(page_raster_dimensions(612.0, 792.0, 2.0), (1224, 1584));
        assert_eq!(page_raster_dimensions(612.0, 792.0, 10.0), (2550, 3300));
        assert_eq!(page_raster_dimensions(f32::NAN, 792.0, 2.0), (0, 0));
    }
}
