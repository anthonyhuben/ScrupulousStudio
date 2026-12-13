use super::byte_search::find_subsequence;

pub(in crate::pdf_import) fn extract_ref_id(slice: &[u8], prefix: &[u8]) -> Option<u32> {
    let data = if prefix.is_empty() {
        slice
    } else {
        let pos = find_subsequence(slice, prefix)?;
        &slice[pos + prefix.len()..]
    };
    let end = data.len().min(120);
    let s = String::from_utf8_lossy(&data[..end]);
    let words: Vec<&str> = s
        .split(|c: char| {
            c.is_ascii_whitespace() || c == '/' || c == '>' || c == '<' || c == '[' || c == ']'
        })
        .filter(|w| !w.is_empty())
        .collect();
    if words.len() >= 3 && words[2] == "R" {
        words[0].parse::<u32>().ok()
    } else {
        None
    }
}

pub(in crate::pdf_import) fn extract_kids_array(body: &[u8]) -> Option<&[u8]> {
    let pos = find_subsequence(body, b"/Kids")?;
    let slice = &body[pos + 5..];
    let start_pos = slice.iter().position(|&b| b == b'[')?;
    let end_pos = slice[start_pos..].iter().position(|&b| b == b']')?;
    Some(&slice[start_pos + 1..start_pos + end_pos])
}

pub(in crate::pdf_import) fn parse_ref_array(slice: &[u8]) -> Vec<u32> {
    let mut ids = Vec::new();
    let s = String::from_utf8_lossy(slice);
    let words: Vec<&str> = s
        .split(|c: char| {
            c.is_ascii_whitespace() || c == '/' || c == '>' || c == '<' || c == '[' || c == ']'
        })
        .filter(|w| !w.is_empty())
        .collect();
    let mut i = 0;
    while i + 2 < words.len() {
        if words[i + 2] == "R" {
            if let Ok(id) = words[i].parse::<u32>() {
                ids.push(id);
            }
            i += 3;
        } else {
            i += 1;
        }
    }
    ids
}
