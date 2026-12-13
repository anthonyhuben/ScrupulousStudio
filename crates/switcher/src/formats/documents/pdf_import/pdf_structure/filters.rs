use super::byte_search::find_subsequence;

pub(in crate::pdf_import) fn extract_stream_filter_names(body: &[u8]) -> Vec<String> {
    let dict_end = find_subsequence(body, b"stream").unwrap_or(body.len());
    let dict = &body[..dict_end];
    let Some(filter_pos) = find_subsequence(dict, b"/Filter") else {
        return Vec::new();
    };
    let mut value = &dict[filter_pos + b"/Filter".len()..];
    while value.first().is_some_and(u8::is_ascii_whitespace) {
        value = &value[1..];
    }
    let mut names = Vec::new();
    let is_array = value.first() == Some(&b'[');
    if is_array {
        value = &value[1..];
    }
    let mut index = 0;
    while index < value.len() {
        if value[index] == b']' {
            break;
        }
        if value[index] == b'/' {
            index += 1;
            let start = index;
            while index < value.len()
                && !value[index].is_ascii_whitespace()
                && !matches!(value[index], b'/' | b'[' | b']' | b'>' | b'<')
            {
                index += 1;
            }
            if start < index
                && let Ok(name) = std::str::from_utf8(&value[start..index])
            {
                names.push(name.to_owned());
            }
            if !is_array {
                break;
            }
            continue;
        }
        if !value[index].is_ascii_whitespace() {
            if value[index].is_ascii_digit() {
                names.push("indirect".into());
            }
            break;
        }
        index += 1;
    }
    names
}
