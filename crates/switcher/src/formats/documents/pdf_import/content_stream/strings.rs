pub(super) fn extract_trailing_ascii_words(
    data: &[u8],
    end_idx: usize,
    max_bytes: usize,
) -> Vec<&str> {
    let start = end_idx.saturating_sub(max_bytes);
    let slice = &data[start..end_idx];
    let mut words = Vec::new();
    let mut word_start = None;
    for (idx, &b) in slice.iter().enumerate() {
        if b.is_ascii_whitespace() {
            if let Some(ws) = word_start {
                if let Ok(s) = std::str::from_utf8(&slice[ws..idx]) {
                    words.push(s);
                }
                word_start = None;
            }
        } else if word_start.is_none() {
            word_start = Some(idx);
        }
    }
    if let Some(ws) = word_start
        && let Ok(s) = std::str::from_utf8(&slice[ws..])
    {
        words.push(s);
    }
    words
}

pub(in crate::pdf_import) fn extract_literal_string(data: &[u8], start: usize) -> (Vec<u8>, usize) {
    let mut i = start + 1;
    let mut raw = Vec::new();
    let mut escape = false;
    let mut paren_depth = 1;

    while i < data.len() && paren_depth > 0 {
        let b = data[i];
        if escape {
            raw.push(b'\\');
            raw.push(b);
            escape = false;
        } else if b == b'\\' {
            escape = true;
        } else if b == b'(' {
            paren_depth += 1;
            raw.push(b'(');
        } else if b == b')' {
            paren_depth -= 1;
            if paren_depth > 0 {
                raw.push(b')');
            }
        } else {
            raw.push(b);
        }
        i += 1;
    }

    (raw, i)
}
