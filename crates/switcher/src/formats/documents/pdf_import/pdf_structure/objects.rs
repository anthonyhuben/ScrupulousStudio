use super::byte_search::find_subsequence;
use super::streams::{extract_dict_int, extract_stream};
use std::collections::BTreeMap;

pub(in crate::pdf_import) fn index_objects(bytes: &[u8]) -> BTreeMap<u32, Vec<u8>> {
    let mut map = BTreeMap::new();
    let mut i = 0;
    while i < bytes.len() {
        if let Some(pos) = find_subsequence(&bytes[i..], b" obj") {
            let obj_start = i + pos;
            let mut num_start = obj_start;
            while num_start > i
                && (bytes[num_start - 1].is_ascii_digit() || bytes[num_start - 1] == b' ')
            {
                num_start -= 1;
            }
            let num_slice = &bytes[num_start..obj_start];
            if let Some(first_num_str) = std::str::from_utf8(num_slice)
                .ok()
                .and_then(|s| s.split_whitespace().next())
                && let Ok(id) = first_num_str.parse::<u32>()
            {
                let body_start = obj_start + 4;
                if let Some(end_pos) = find_subsequence(&bytes[body_start..], b"endobj") {
                    let body = bytes[body_start..body_start + end_pos].to_vec();
                    // In incremental updates, later objects overwrite earlier ones
                    map.insert(id, body);
                    i = body_start + end_pos + 6;
                    continue;
                }
            }
            i = obj_start + 4;
        } else {
            break;
        }
    }

    // Also unpack Object Streams (/Type /ObjStm) for modern PDF 1.5+ files
    let mut obj_stm_ids = Vec::new();
    for (&id, body) in &map {
        if find_subsequence(body, b"/Type /ObjStm").is_some()
            || find_subsequence(body, b"/Type/ObjStm").is_some()
        {
            obj_stm_ids.push(id);
        }
    }

    for id in obj_stm_ids {
        if let Some(body) = map.get(&id).cloned() {
            unpack_obj_stream(&body, &mut map);
        }
    }

    map
}

pub(in crate::pdf_import) fn unpack_obj_stream(body: &[u8], objects: &mut BTreeMap<u32, Vec<u8>>) {
    let decomp = extract_stream(body, objects);
    let n_count = extract_dict_int(body, b"/N").unwrap_or(0);
    let first_offset = extract_dict_int(body, b"/First").unwrap_or(0);
    if n_count == 0 || first_offset >= decomp.len() {
        return;
    }

    let header_str = String::from_utf8_lossy(&decomp[..first_offset]);
    let nums: Vec<usize> = header_str
        .split_whitespace()
        .filter_map(|w| w.parse::<usize>().ok())
        .collect();

    let data_section = &decomp[first_offset..];
    let mut pairs = Vec::new();
    let mut i = 0;
    while i + 1 < nums.len() {
        let obj_num = nums[i] as u32;
        let offset = nums[i + 1];
        pairs.push((obj_num, offset));
        i += 2;
    }

    for (idx, &(obj_num, offset)) in pairs.iter().enumerate() {
        if offset >= data_section.len() {
            continue;
        }
        let end = if idx + 1 < pairs.len() {
            pairs[idx + 1].1.min(data_section.len())
        } else {
            data_section.len()
        };
        if end >= offset {
            let obj_bytes = data_section[offset..end].to_vec();
            objects.insert(obj_num, obj_bytes);
        }
    }
}
