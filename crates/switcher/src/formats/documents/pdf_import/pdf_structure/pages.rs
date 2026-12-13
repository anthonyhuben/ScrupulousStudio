use super::byte_search::find_subsequence;
use super::references::{extract_kids_array, extract_ref_id, parse_ref_array};
use std::collections::BTreeMap;

pub(in crate::pdf_import) fn collect_pages(objects: &BTreeMap<u32, Vec<u8>>) -> Vec<u32> {
    // 1. Find root object
    if let Some(rid) = find_root_id(objects)
        && let Some(root_body) = objects.get(&rid)
        && let Some(pages_id) = extract_ref_id(root_body, b"/Pages")
    {
        let mut pages = Vec::new();
        traverse_page_tree(pages_id, objects, &mut pages);
        if !pages.is_empty() {
            return pages;
        }
    }

    // Fallback: look for objects containing /Type /Page
    let mut fallback = Vec::new();
    for (&id, body) in objects {
        if (find_subsequence(body, b"/Type /Page").is_some()
            || find_subsequence(body, b"/Type/Page").is_some())
            && find_subsequence(body, b"/Contents").is_some()
        {
            fallback.push(id);
        }
    }
    fallback
}

pub(in crate::pdf_import) fn find_root_id(objects: &BTreeMap<u32, Vec<u8>>) -> Option<u32> {
    // Check highest object ID catalog first (most recent revision)
    for (&id, body) in objects.iter().rev() {
        if find_subsequence(body, b"/Type /Catalog").is_some()
            || find_subsequence(body, b"/Type/Catalog").is_some()
        {
            return Some(id);
        }
    }
    None
}

pub(in crate::pdf_import) fn traverse_page_tree(
    node_id: u32,
    objects: &BTreeMap<u32, Vec<u8>>,
    out: &mut Vec<u32>,
) {
    if let Some(body) = objects.get(&node_id) {
        let is_page = find_subsequence(body, b"/Type /Page\x20").is_some()
            || find_subsequence(body, b"/Type /Page\n").is_some()
            || find_subsequence(body, b"/Type /Page\r").is_some()
            || find_subsequence(body, b"/Type /Page/").is_some()
            || find_subsequence(body, b"/Type/Page").is_some();
        let is_pages = find_subsequence(body, b"/Type /Pages").is_some()
            || find_subsequence(body, b"/Type/Pages").is_some();

        if is_page && !is_pages {
            out.push(node_id);
        } else if let Some(kids_slice) = extract_kids_array(body) {
            let kid_ids = parse_ref_array(kids_slice);
            for kid in kid_ids {
                traverse_page_tree(kid, objects, out);
            }
        }
    }
}

pub(in crate::pdf_import) fn extract_media_box_height(body: &[u8]) -> Option<f32> {
    extract_media_box_component(body, 3)
}

pub(in crate::pdf_import) fn extract_media_box_width(body: &[u8]) -> Option<f32> {
    extract_media_box_component(body, 2)
}

/// The page's MediaBox dimensions, inheriting them from its page-tree ancestors.
pub(in crate::pdf_import) fn extract_page_media_box_dimensions(
    body: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
) -> Option<(f32, f32)> {
    let mut current = body;
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..64 {
        if let Some(dimensions) = extract_media_box_width(current)
            .zip(extract_media_box_height(current))
            .filter(|(width, height)| {
                width.is_finite() && height.is_finite() && *width > 0.0 && *height > 0.0
            })
        {
            return Some(dimensions);
        }
        let parent_id = extract_ref_id(current, b"/Parent")?;
        if !seen.insert(parent_id) {
            return None;
        }
        current = objects.get(&parent_id)?;
    }
    None
}

/// The page's visible CropBox, intersected with its MediaBox and inherited from the page tree.
/// Coordinates are returned in PDF user space so callers can offset text and image placements
/// into a crop-relative screenplay page.
pub(in crate::pdf_import) fn extract_page_view_box(
    body: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
) -> Option<[f32; 4]> {
    let media = extract_inherited_box(body, b"/MediaBox", objects)?;
    let crop = extract_inherited_box(body, b"/CropBox", objects).unwrap_or(media);
    let visible = [
        media[0].max(crop[0]),
        media[1].max(crop[1]),
        media[2].min(crop[2]),
        media[3].min(crop[3]),
    ];
    valid_box(visible).or(Some(media))
}

fn extract_inherited_box(
    body: &[u8],
    key: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
) -> Option<[f32; 4]> {
    let mut current = body;
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..64 {
        if let Some(bounds) = extract_box_value(current, key, objects).and_then(valid_box) {
            return Some(bounds);
        }
        let parent_id = extract_ref_id(current, b"/Parent")?;
        if !seen.insert(parent_id) {
            return None;
        }
        current = objects.get(&parent_id)?;
    }
    None
}

fn extract_box_value(
    body: &[u8],
    key: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
) -> Option<[f32; 4]> {
    let position = find_subsequence(body, key)?.checked_add(key.len())?;
    let tail = body.get(position..)?;
    let start = tail.iter().position(|byte| !byte.is_ascii_whitespace())?;
    let value = tail.get(start..)?;
    if value.starts_with(b"[") {
        return parse_box_array(value);
    }
    let object_id = extract_ref_id(value, b"")?;
    parse_box_array(objects.get(&object_id)?)
}

fn parse_box_array(bytes: &[u8]) -> Option<[f32; 4]> {
    let start = bytes
        .iter()
        .position(|byte| *byte == b'[')?
        .checked_add(1)?;
    let end = start + bytes.get(start..)?.iter().position(|byte| *byte == b']')?;
    let values = std::str::from_utf8(bytes.get(start..end)?)
        .ok()?
        .split_ascii_whitespace()
        .map(str::parse::<f32>)
        .collect::<std::result::Result<Vec<_>, _>>()
        .ok()?;
    (values.len() == 4).then(|| [values[0], values[1], values[2], values[3]])
}

fn valid_box(bounds: [f32; 4]) -> Option<[f32; 4]> {
    let [left, bottom, right, top] = bounds;
    (bounds.iter().all(|value| value.is_finite()) && right > left && top > bottom).then_some(bounds)
}

/// The page's clockwise rotation, including an inherited `/Rotate` from its page tree.
pub(in crate::pdf_import) fn extract_page_rotation(
    body: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
) -> i32 {
    let mut current = body;
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..32 {
        if let Some(rotation) = extract_rotation_value(current) {
            return rotation;
        }
        let Some(parent_id) = extract_ref_id(current, b"/Parent") else {
            break;
        };
        if !seen.insert(parent_id) {
            break;
        }
        let Some(parent) = objects.get(&parent_id) else {
            break;
        };
        current = parent;
    }
    0
}

fn extract_rotation_value(body: &[u8]) -> Option<i32> {
    let position = find_subsequence(body, b"/Rotate")?.checked_add(b"/Rotate".len())?;
    let tail = body.get(position..)?;
    let start = tail.iter().position(|byte| !byte.is_ascii_whitespace())?;
    let value = tail.get(start..)?;
    let end = value
        .iter()
        .position(|byte| byte.is_ascii_whitespace() || matches!(byte, b'/' | b'>' | b']'))
        .unwrap_or(value.len());
    let rotation = std::str::from_utf8(value.get(..end)?)
        .ok()?
        .parse::<i32>()
        .ok()?;
    (rotation % 90 == 0).then_some(rotation.rem_euclid(360))
}

fn extract_media_box_component(body: &[u8], component: usize) -> Option<f32> {
    if let Some(pos) = find_subsequence(body, b"/MediaBox") {
        let slice = &body[pos + 9..];
        if let Some(start_bracket) = slice.iter().position(|&b| b == b'[')
            && let Some(end_bracket) = slice[start_bracket..].iter().position(|&b| b == b']')
        {
            let box_slice = &slice[start_bracket + 1..start_bracket + end_bracket];
            if let Ok(s) = std::str::from_utf8(box_slice) {
                let nums: Vec<f32> = s
                    .split_whitespace()
                    .filter_map(|n| n.parse::<f32>().ok())
                    .collect();
                if nums.len() >= 4 {
                    return Some((nums[component] - nums[component - 2]).abs());
                }
            }
        }
    }
    None
}

pub(in crate::pdf_import) fn extract_contents_ids(
    body: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
) -> Vec<u32> {
    let mut out = Vec::new();
    if let Some(pos) = find_subsequence(body, b"/Contents") {
        let slice = &body[pos + 9..];
        let mut i = 0;
        while i < slice.len() && slice[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < slice.len() && slice[i] == b'[' {
            i += 1;
            if let Some(end_pos) = slice[i..].iter().position(|&b| b == b']') {
                out = parse_ref_array(&slice[i..i + end_pos]);
            }
        } else if let Some(id) = extract_ref_id(slice, b"") {
            if let Some(referenced) = objects.get(&id) {
                let referenced = referenced
                    .iter()
                    .position(|byte| !byte.is_ascii_whitespace())
                    .map(|start| &referenced[start..]);
                if let Some(array) = referenced.filter(|bytes| bytes.starts_with(b"[")) {
                    if let Some(end) = array.iter().position(|&byte| byte == b']') {
                        out = parse_ref_array(&array[1..end]);
                    }
                } else {
                    out.push(id);
                }
            } else {
                out.push(id);
            }
        }
    }
    out
}
