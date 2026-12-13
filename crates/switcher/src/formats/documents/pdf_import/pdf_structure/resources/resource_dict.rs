use super::super::byte_search::find_subsequence;
use super::super::references::extract_ref_id;
use std::collections::BTreeMap;

pub(in crate::pdf_import) fn get_resource_dict_bytes<'a>(
    dict_body: &'a [u8],
    objects: &'a BTreeMap<u32, Vec<u8>>,
) -> Option<&'a [u8]> {
    let pos = find_subsequence(dict_body, b"/Resources")?;
    let slice = &dict_body[pos + 10..];
    let mut i = 0;
    while i < slice.len() && slice[i].is_ascii_whitespace() {
        i += 1;
    }
    if i + 1 < slice.len() && slice[i] == b'<' && slice[i + 1] == b'<' {
        return Some(&slice[i..]);
    }
    if let Some(id) = extract_ref_id(slice, b"")
        && let Some(obj_body) = objects.get(&id)
    {
        return Some(obj_body);
    }
    None
}
