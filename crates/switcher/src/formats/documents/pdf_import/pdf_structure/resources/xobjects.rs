use super::super::super::model::FontInfo;
use super::super::byte_search::find_subsequence;
use super::super::filters::extract_stream_filter_names;
use super::super::pages::extract_contents_ids;
use super::super::references::extract_ref_id;
use super::super::streams::extract_stream_limited;
use super::color_spaces::{ScanColorSpace, scan_color_space};
use super::content_streams::{decode_pdf_name, extract_xobject_placements};
use super::resource_dict::get_resource_dict_bytes;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const MIN_PAGE_AREA_FRACTION: f32 = 0.005;
pub(in crate::pdf_import) const MAX_PAGE_CONTENT_BYTES: usize = 64 * 1024 * 1024;

pub(in crate::pdf_import) struct ScannedImageXObject {
    pub(in crate::pdf_import) dict: Vec<u8>,
    pub(in crate::pdf_import) stream: Vec<u8>,
    pub(in crate::pdf_import) color_space: Option<ScanColorSpace>,
}

pub(in crate::pdf_import) struct ScannedImagePlacement {
    pub(in crate::pdf_import) object_id: u32,
    pub(in crate::pdf_import) image: Arc<ScannedImageXObject>,
    pub(in crate::pdf_import) matrix: [f32; 6],
}

pub(in crate::pdf_import) struct FormTextStream {
    pub(in crate::pdf_import) content: Vec<u8>,
    pub(in crate::pdf_import) fonts: BTreeMap<String, FontInfo>,
    /// Form user space → page user space.
    pub(in crate::pdf_import) matrix: [f32; 6],
}

/// Expands invoked Form XObjects as positioned text streams, preserving each invocation.
/// Reused forms are deliberately expanded per `Do` call because their matrices and resource
/// names can differ from one placement to the next.
pub(in crate::pdf_import) fn page_form_text_streams(
    page_content: &[u8],
    page_body: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
    page_fonts: &BTreeMap<String, FontInfo>,
    font_info_by_id: &BTreeMap<u32, FontInfo>,
    page_transform: [f32; 6],
) -> Vec<FormTextStream> {
    const MAX_FORM_DEPTH: usize = 12;
    const MAX_FORM_EXPANSIONS: usize = 256;
    const MAX_FORM_CONTENT_BYTES: usize = 64 * 1024 * 1024;

    let mut output = Vec::new();
    let mut form_path = BTreeSet::new();
    let mut expansions = 0usize;
    let mut content_bytes = 0usize;
    collect_form_text_streams(
        page_content,
        &page_xobjects(page_body, objects),
        page_fonts,
        page_transform,
        objects,
        font_info_by_id,
        &mut form_path,
        &mut expansions,
        &mut content_bytes,
        MAX_FORM_DEPTH,
        MAX_FORM_EXPANSIONS,
        MAX_FORM_CONTENT_BYTES,
        &mut output,
    );
    output
}

#[allow(clippy::too_many_arguments)]
fn collect_form_text_streams(
    content: &[u8],
    xobjects: &BTreeMap<String, u32>,
    fonts: &BTreeMap<String, FontInfo>,
    parent_matrix: [f32; 6],
    objects: &BTreeMap<u32, Vec<u8>>,
    font_info_by_id: &BTreeMap<u32, FontInfo>,
    form_path: &mut BTreeSet<u32>,
    expansions: &mut usize,
    content_bytes: &mut usize,
    max_depth: usize,
    max_expansions: usize,
    max_content_bytes: usize,
    output: &mut Vec<FormTextStream>,
) {
    if form_path.len() >= max_depth || *expansions >= max_expansions {
        return;
    }
    for placement in extract_xobject_placements(content, parent_matrix) {
        if *expansions >= max_expansions || *content_bytes >= max_content_bytes {
            return;
        }
        let Some(&object_id) = xobjects.get(&placement.name) else {
            continue;
        };
        if form_path.contains(&object_id) {
            continue;
        }
        let Some(body) = objects.get(&object_id) else {
            continue;
        };
        let Some(stream_position) = find_subsequence(body, b"stream") else {
            continue;
        };
        let dict = &body[..stream_position];
        if !is_form_xobject(dict) {
            continue;
        }
        let Some(form_content) = extract_stream_limited(body, objects, max_content_bytes) else {
            continue;
        };
        let Some(next_total) = content_bytes.checked_add(form_content.len()) else {
            return;
        };
        if next_total > max_content_bytes {
            return;
        }
        *content_bytes = next_total;
        *expansions += 1;

        let form_matrix = extract_form_matrix(dict).unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        let matrix = multiply_matrices(placement.matrix, form_matrix);
        let form_resources = get_resource_dict_bytes(body, objects);
        let form_xobjects = form_resources
            .filter(|resources| find_subsequence(resources, b"/XObject").is_some())
            .map(|resources| extract_xobjects_from_res(resources, objects))
            .unwrap_or_else(|| xobjects.clone());
        let form_fonts = form_resources
            .map(|resources| {
                super::super::super::fonts::build_resource_font_info_map(
                    resources,
                    objects,
                    font_info_by_id,
                    fonts,
                )
            })
            .unwrap_or_else(|| fonts.clone());

        if find_subsequence(&form_content, b"BT").is_some()
            && find_subsequence(&form_content, b"ET").is_some()
        {
            output.push(FormTextStream {
                content: form_content.clone(),
                fonts: form_fonts.clone(),
                matrix,
            });
        }

        form_path.insert(object_id);
        collect_form_text_streams(
            &form_content,
            &form_xobjects,
            &form_fonts,
            matrix,
            objects,
            font_info_by_id,
            form_path,
            expansions,
            content_bytes,
            max_depth,
            max_expansions,
            max_content_bytes,
            output,
        );
        form_path.remove(&object_id);
    }
}

pub(in crate::pdf_import) fn extract_xobjects_from_res(
    res_body: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
) -> BTreeMap<String, u32> {
    let map = BTreeMap::new();
    let pos = match find_subsequence(res_body, b"/XObject") {
        Some(p) => p + 8,
        None => return map,
    };
    let slice = &res_body[pos..];
    let mut i = 0;
    while i < slice.len() && slice[i].is_ascii_whitespace() {
        i += 1;
    }
    if i + 1 < slice.len() && slice[i] == b'<' && slice[i + 1] == b'<' {
        return parse_xobject_map_from_dict(&slice[i..]);
    }
    if let Some(id) = extract_ref_id(slice, b"")
        && let Some(xobj_dict_body) = objects.get(&id)
    {
        return parse_xobject_map_from_dict(xobj_dict_body);
    }
    map
}

pub(in crate::pdf_import) fn parse_xobject_map_from_dict(slice: &[u8]) -> BTreeMap<String, u32> {
    let mut map = BTreeMap::new();
    let start = match find_subsequence(slice, b"<<") {
        Some(p) => p + 2,
        None => 0,
    };
    let dict_slice = match find_subsequence(&slice[start..], b">>") {
        Some(end) => &slice[start..start + end],
        None => &slice[start..],
    };

    let s = String::from_utf8_lossy(dict_slice);
    for part in s.split('/') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let words: Vec<&str> = trimmed
            .split(|c: char| {
                c.is_ascii_whitespace() || c == '>' || c == '<' || c == '[' || c == ']'
            })
            .filter(|w| !w.is_empty())
            .collect();
        if words.len() >= 2 {
            let name = decode_pdf_name(words[0].as_bytes());
            if let Ok(id) = words[1].parse::<u32>() {
                map.insert(name, id);
            }
        }
    }
    map
}

/// Returns supported scan images placed by page content or nested forms, including page tiles.
pub(in crate::pdf_import) fn page_scanned_images(
    page_body: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
) -> Vec<ScannedImagePlacement> {
    const MAX_IMAGES_PER_PAGE: usize = 64;
    const MAX_FORM_DEPTH: usize = 12;
    const MAX_FORM_EXPANSIONS: usize = 256;
    const MAX_DECODED_IMAGE_BYTES: usize = 64 * 1024 * 1024;
    const MAX_PAGE_IMAGE_BYTES: usize = 128 * 1024 * 1024;

    let xobjects = page_xobjects(page_body, objects);
    if xobjects.is_empty() {
        return Vec::new();
    }
    let page_area = super::super::pages::extract_page_media_box_dimensions(page_body, objects)
        .filter(|(width, height)| {
            width.is_finite() && height.is_finite() && *width > 0.0 && *height > 0.0
        })
        .map(|(width, height)| width * height)
        .filter(|area| area.is_finite() && *area > 0.0);
    let mut placements = Vec::new();
    let mut image_bytes = 0usize;
    let mut content_bytes = 0usize;
    let mut form_expansions = 0usize;
    let mut image_cache = BTreeMap::new();
    let mut form_path = BTreeSet::new();
    for content_id in extract_contents_ids(page_body, objects) {
        let Some(content) = objects.get(&content_id) else {
            continue;
        };
        let Some(stream) = extract_stream_limited(content, objects, 32 * 1024 * 1024) else {
            continue;
        };
        let Some(next_total) = content_bytes.checked_add(stream.len()) else {
            break;
        };
        if next_total > MAX_PAGE_CONTENT_BYTES {
            break;
        }
        content_bytes = next_total;
        collect_scanned_placements(
            &stream,
            &xobjects,
            [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            page_area,
            objects,
            &mut form_path,
            &mut form_expansions,
            MAX_FORM_DEPTH,
            MAX_FORM_EXPANSIONS,
            MAX_IMAGES_PER_PAGE,
            MAX_PAGE_CONTENT_BYTES,
            MAX_DECODED_IMAGE_BYTES,
            MAX_PAGE_IMAGE_BYTES,
            &mut content_bytes,
            &mut image_bytes,
            &mut image_cache,
            &mut placements,
        );
        if placements.len() >= MAX_IMAGES_PER_PAGE
            || form_expansions >= MAX_FORM_EXPANSIONS
            || content_bytes >= MAX_PAGE_CONTENT_BYTES
        {
            break;
        }
    }
    placements
}

#[allow(clippy::too_many_arguments)]
fn collect_scanned_placements(
    content: &[u8],
    xobjects: &BTreeMap<String, u32>,
    initial_matrix: [f32; 6],
    page_area: Option<f32>,
    objects: &BTreeMap<u32, Vec<u8>>,
    form_path: &mut BTreeSet<u32>,
    form_expansions: &mut usize,
    max_form_depth: usize,
    max_form_expansions: usize,
    max_images: usize,
    max_content_bytes: usize,
    max_image_bytes: usize,
    max_page_image_bytes: usize,
    content_bytes: &mut usize,
    image_bytes: &mut usize,
    image_cache: &mut BTreeMap<u32, Arc<ScannedImageXObject>>,
    placements: &mut Vec<ScannedImagePlacement>,
) {
    for placement in extract_xobject_placements(content, initial_matrix) {
        if placements.len() >= max_images || *content_bytes >= max_content_bytes {
            return;
        }
        let Some(&object_id) = xobjects.get(&placement.name) else {
            continue;
        };
        let Some(body) = objects.get(&object_id) else {
            continue;
        };
        let Some(stream_position) = find_subsequence(body, b"stream") else {
            continue;
        };
        let dict = &body[..stream_position];
        if is_supported_scan_image(dict) {
            let [a, b, c, d, _, _] = placement.matrix;
            let determinant = a * d - b * c;
            let placed_area = determinant.abs();
            if !placed_area.is_finite()
                || placed_area <= 0.0
                || placement.matrix.iter().any(|value| !value.is_finite())
                || page_area.is_some_and(|area| placed_area / area < MIN_PAGE_AREA_FRACTION)
            {
                continue;
            }
            let image = if let Some(image) = image_cache.get(&object_id) {
                Arc::clone(image)
            } else {
                let Some(stream) = extract_stream_limited(body, objects, max_image_bytes) else {
                    continue;
                };
                let Some(next_total) = image_bytes.checked_add(stream.len()) else {
                    return;
                };
                if next_total > max_page_image_bytes {
                    return;
                }
                *image_bytes = next_total;
                let image = Arc::new(ScannedImageXObject {
                    dict: dict.to_vec(),
                    stream,
                    color_space: scan_color_space(dict, objects),
                });
                image_cache.insert(object_id, Arc::clone(&image));
                image
            };
            placements.push(ScannedImagePlacement {
                object_id,
                image,
                matrix: placement.matrix,
            });
            continue;
        }
        if !is_form_xobject(dict)
            || form_path.len() >= max_form_depth
            || form_path.contains(&object_id)
            || *form_expansions >= max_form_expansions
        {
            continue;
        }
        *form_expansions += 1;
        let Some(form_content) = extract_stream_limited(body, objects, 32 * 1024 * 1024) else {
            continue;
        };
        let Some(next_total) = content_bytes.checked_add(form_content.len()) else {
            return;
        };
        if next_total > max_content_bytes {
            return;
        }
        *content_bytes = next_total;
        let form_matrix = extract_form_matrix(dict).unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        let form_ctm = multiply_matrices(placement.matrix, form_matrix);
        let form_resources = get_resource_dict_bytes(body, objects)
            .map(|resources| extract_xobjects_from_res(resources, objects));
        form_path.insert(object_id);
        if let Some(form_xobjects) = form_resources {
            collect_scanned_placements(
                &form_content,
                &form_xobjects,
                form_ctm,
                page_area,
                objects,
                form_path,
                form_expansions,
                max_form_depth,
                max_form_expansions,
                max_images,
                max_content_bytes,
                max_image_bytes,
                max_page_image_bytes,
                content_bytes,
                image_bytes,
                image_cache,
                placements,
            );
        } else {
            collect_scanned_placements(
                &form_content,
                xobjects,
                form_ctm,
                page_area,
                objects,
                form_path,
                form_expansions,
                max_form_depth,
                max_form_expansions,
                max_images,
                max_content_bytes,
                max_image_bytes,
                max_page_image_bytes,
                content_bytes,
                image_bytes,
                image_cache,
                placements,
            );
        }
        form_path.remove(&object_id);
    }
}

fn is_form_xobject(dict: &[u8]) -> bool {
    dict_name_after(dict, b"/Subtype").as_deref() == Some("Form")
}

fn extract_form_matrix(dict: &[u8]) -> Option<[f32; 6]> {
    let position = find_subsequence(dict, b"/Matrix")?.checked_add(b"/Matrix".len())?;
    let tail = dict.get(position..)?;
    let start = tail.iter().position(|byte| !byte.is_ascii_whitespace())?;
    let array = tail.get(start..)?.strip_prefix(b"[")?;
    let end = array.iter().position(|byte| *byte == b']')?;
    let values = std::str::from_utf8(array.get(..end)?)
        .ok()?
        .split_ascii_whitespace()
        .map(str::parse::<f32>)
        .collect::<std::result::Result<Vec<_>, _>>()
        .ok()?;
    let matrix: [f32; 6] = values.try_into().ok()?;
    matrix
        .iter()
        .all(|value| value.is_finite())
        .then_some(matrix)
}

fn multiply_matrices(left: [f32; 6], right: [f32; 6]) -> [f32; 6] {
    [
        left[0] * right[0] + left[2] * right[1],
        left[1] * right[0] + left[3] * right[1],
        left[0] * right[2] + left[2] * right[3],
        left[1] * right[2] + left[3] * right[3],
        left[0] * right[4] + left[2] * right[5] + left[4],
        left[1] * right[4] + left[3] * right[5] + left[5],
    ]
}

fn is_supported_scan_image(dict: &[u8]) -> bool {
    // The bounded stream decoder rejects unsupported filters. Raw and ASCII/RunLength-only
    // images are valid scans too; they do not need a Flate, JPEG or CCITT marker.
    dict_name_after(dict, b"/Subtype").as_deref() == Some("Image")
        && extract_stream_filter_names(dict).iter().all(|filter| {
            matches!(
                filter.as_str(),
                "DCTDecode"
                    | "DCT"
                    | "CCITTFaxDecode"
                    | "CCF"
                    | "FlateDecode"
                    | "Fl"
                    | "LZWDecode"
                    | "LZW"
                    | "ASCII85Decode"
                    | "A85"
                    | "ASCIIHexDecode"
                    | "AHx"
                    | "RunLengthDecode"
                    | "RL"
            )
        })
}

fn dict_name_after(dict: &[u8], key: &[u8]) -> Option<String> {
    let position = find_subsequence(dict, key)?.checked_add(key.len())?;
    let tail = dict.get(position..)?;
    let start = tail.iter().position(|byte| !byte.is_ascii_whitespace())?;
    let name = tail.get(start..)?.strip_prefix(b"/")?;
    let end = name
        .iter()
        .position(|byte| {
            byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>' | b'[' | b']' | b'%')
        })
        .unwrap_or(name.len());
    Some(decode_pdf_name(name.get(..end)?))
}

pub(in crate::pdf_import) fn page_xobjects(
    page_body: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
) -> BTreeMap<String, u32> {
    let mut current = page_body;
    let mut visited = BTreeSet::new();
    for _ in 0..64 {
        if let Some(resources) = get_resource_dict_bytes(current, objects) {
            return extract_xobjects_from_res(resources, objects);
        }
        let Some(parent_id) = extract_ref_id(current, b"/Parent") else {
            break;
        };
        if !visited.insert(parent_id) {
            break;
        }
        let Some(parent) = objects.get(&parent_id) else {
            break;
        };
        current = parent;
    }
    BTreeMap::new()
}

pub(in crate::pdf_import) fn page_has_image_xobjects(
    page_body: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
) -> bool {
    resources_contain_images(
        &page_xobjects(page_body, objects),
        objects,
        &mut BTreeSet::new(),
        0,
    )
}

fn resources_contain_images(
    xobjects: &BTreeMap<String, u32>,
    objects: &BTreeMap<u32, Vec<u8>>,
    form_path: &mut BTreeSet<u32>,
    depth: usize,
) -> bool {
    if depth >= 12 {
        return false;
    }
    for &object_id in xobjects.values() {
        let Some(body) = objects.get(&object_id) else {
            continue;
        };
        let Some(stream_position) = find_subsequence(body, b"stream") else {
            continue;
        };
        let dict = &body[..stream_position];
        match dict_name_after(dict, b"/Subtype").as_deref() {
            Some("Image") => return true,
            Some("Form") if form_path.insert(object_id) => {
                let nested = get_resource_dict_bytes(body, objects)
                    .map(|resources| extract_xobjects_from_res(resources, objects))
                    .unwrap_or_else(|| xobjects.clone());
                let contains = resources_contain_images(&nested, objects, form_path, depth + 1);
                form_path.remove(&object_id);
                if contains {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// Extract the largest directly embedded image a local OCR decoder understands.
pub(in crate::pdf_import) fn page_largest_scanned_image(
    page_body: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
) -> Option<ScannedImageXObject> {
    let page_ratio = super::super::pages::extract_page_media_box_dimensions(page_body, objects)
        .filter(|(width, height)| {
            width.is_finite() && height.is_finite() && *width > 0.0 && *height > 0.0
        })
        .map(|(width, height)| width / height);
    let object_id = page_xobjects(page_body, objects)
        .values()
        .filter_map(|&object_id| {
            let body = objects.get(&object_id)?;
            let stream_position = find_subsequence(body, b"stream")?;
            let dict = &body[..stream_position];
            if !is_supported_scan_image(dict) {
                return None;
            }
            let dimensions = super::super::streams::extract_dict_int(dict, b"/Width")
                .zip(super::super::streams::extract_dict_int(dict, b"/Height"))
                .filter(|(width, height)| *width > 0 && *height > 0);
            let area = dimensions
                .and_then(|(width, height)| width.checked_mul(height))
                .unwrap_or(body.len());
            let ratio_matches = page_ratio.is_some_and(|page_ratio| {
                dimensions.is_some_and(|(width, height)| {
                    let image_ratio = width as f32 / height as f32;
                    let direct_error = (image_ratio / page_ratio - 1.0).abs();
                    let rotated_error = (image_ratio * page_ratio - 1.0).abs();
                    direct_error.min(rotated_error) <= 0.25
                })
            });
            (area > 0).then_some((object_id, area, body.len(), ratio_matches))
        })
        .max_by_key(|(_, area, size, ratio_matches)| (*ratio_matches, *area, *size))
        .map(|(object_id, _, _, _)| object_id)?;

    let body = objects.get(&object_id)?;
    let stream_position = find_subsequence(body, b"stream")?;
    let dict = &body[..stream_position];
    Some(ScannedImageXObject {
        dict: dict.to_vec(),
        stream: extract_stream_limited(body, objects, 160 * 1024 * 1024)?,
        color_space: scan_color_space(dict, objects),
    })
}
