pub(in crate::pdf_import) fn find_subsequence(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

pub(in crate::pdf_import) fn contains_pdf_name(dict: &[u8], name: &[u8]) -> bool {
    let mut needle = Vec::with_capacity(name.len().saturating_add(1));
    needle.push(b'/');
    needle.extend_from_slice(name);
    let mut search_from = 0;
    while let Some(position) = dict
        .get(search_from..)
        .and_then(|tail| find_subsequence(tail, &needle))
    {
        let end = search_from + position + needle.len();
        if dict.get(end).is_none_or(|byte| {
            byte.is_ascii_whitespace() || matches!(*byte, b'/' | b'>' | b']' | b'[')
        }) {
            return true;
        }
        search_from = end;
    }
    false
}
