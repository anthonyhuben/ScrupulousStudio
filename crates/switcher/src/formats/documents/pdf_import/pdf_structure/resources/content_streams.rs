use super::super::pages::extract_contents_ids;
use super::super::streams::extract_stream_limited;
use super::xobjects::MAX_PAGE_CONTENT_BYTES;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub(in crate::pdf_import) struct XObjectPlacement {
    pub(in crate::pdf_import) name: String,
    /// PDF image unit square → page user space.
    pub(in crate::pdf_import) matrix: [f32; 6],
}

enum ContentToken {
    Name(String),
    Number(f32),
    Word(String),
    Other,
}

/// Reads image/form `Do` calls with the graphics transform active at each call.
pub(in crate::pdf_import) fn extract_xobject_placements(
    content_stream: &[u8],
    initial_matrix: [f32; 6],
) -> Vec<XObjectPlacement> {
    let mut placements = Vec::new();
    let mut matrix = initial_matrix;
    let mut stack = Vec::new();
    let mut overflow_depth = 0usize;
    let mut operands = Vec::new();
    let mut position = 0;
    while let Some(token) = next_content_token(content_stream, &mut position) {
        match token {
            ContentToken::Word(word) if word == "q" => {
                if overflow_depth > 0 {
                    overflow_depth += 1;
                } else if stack.len() < 128 {
                    stack.push(matrix);
                } else {
                    overflow_depth = 1;
                }
                operands.clear();
            }
            ContentToken::Word(word) if word == "Q" => {
                if overflow_depth > 0 {
                    overflow_depth -= 1;
                } else if let Some(saved) = stack.pop() {
                    matrix = saved;
                }
                operands.clear();
            }
            ContentToken::Word(word) if word == "cm" => {
                let start = operands.len().saturating_sub(6);
                let values = operands
                    .get(start..)
                    .filter(|values| values.len() == 6)
                    .and_then(|values| {
                        values
                            .iter()
                            .map(|value| match value {
                                ContentToken::Number(number) if number.is_finite() => Some(*number),
                                _ => None,
                            })
                            .collect::<Option<Vec<_>>>()
                    })
                    .and_then(|values| values.try_into().ok());
                if let Some(values) = values {
                    matrix = multiply_matrices(matrix, values);
                }
                operands.clear();
            }
            ContentToken::Word(word) if word == "Do" => {
                if let Some(ContentToken::Name(name)) = operands.last() {
                    placements.push(XObjectPlacement {
                        name: name.clone(),
                        matrix,
                    });
                }
                operands.clear();
            }
            ContentToken::Word(word) if word == "BI" => {
                operands.clear();
                skip_inline_image(content_stream, &mut position);
            }
            ContentToken::Word(_) => operands.clear(),
            operand => {
                if operands.len() < 128 {
                    operands.push(operand);
                } else {
                    operands.clear();
                }
            }
        }
    }
    placements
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

fn next_content_token(data: &[u8], position: &mut usize) -> Option<ContentToken> {
    loop {
        while data.get(*position).is_some_and(u8::is_ascii_whitespace) {
            *position += 1;
        }
        if data.get(*position) == Some(&b'%') {
            while data
                .get(*position)
                .is_some_and(|byte| !matches!(*byte, b'\n' | b'\r'))
            {
                *position += 1;
            }
            continue;
        }
        break;
    }

    let byte = *data.get(*position)?;
    match byte {
        b'/' => {
            *position += 1;
            let start = *position;
            while data
                .get(*position)
                .is_some_and(|byte| !is_pdf_delimiter(*byte))
            {
                *position += 1;
            }
            let raw = data.get(start..*position)?;
            Some(ContentToken::Name(decode_pdf_name(raw)))
        }
        b'(' => {
            skip_literal_string(data, position);
            Some(ContentToken::Other)
        }
        b'[' => {
            skip_array(data, position);
            Some(ContentToken::Other)
        }
        b'<' if data.get((*position).saturating_add(1)) == Some(&b'<') => {
            skip_dictionary(data, position);
            Some(ContentToken::Other)
        }
        b'<' => {
            *position += 1;
            while data.get(*position).is_some_and(|byte| *byte != b'>') {
                *position += 1;
            }
            if data.get(*position) == Some(&b'>') {
                *position += 1;
            }
            Some(ContentToken::Other)
        }
        b')' | b']' | b'>' => {
            *position += 1;
            Some(ContentToken::Other)
        }
        _ => {
            let start = *position;
            while data
                .get(*position)
                .is_some_and(|byte| !is_pdf_delimiter(*byte))
            {
                *position += 1;
            }
            let token = String::from_utf8_lossy(data.get(start..*position)?).into_owned();
            if let Ok(number) = token.parse::<f32>() {
                Some(ContentToken::Number(number))
            } else {
                Some(ContentToken::Word(token))
            }
        }
    }
}

fn skip_inline_image(data: &[u8], position: &mut usize) {
    while let Some(token) = next_content_token(data, position) {
        if matches!(token, ContentToken::Word(word) if word == "ID") {
            break;
        }
    }
    if data.get(*position).is_some_and(u8::is_ascii_whitespace) {
        if data.get(*position..position.saturating_add(2)) == Some(b"\r\n") {
            *position += 2;
        } else {
            *position += 1;
        }
    }
    while let Some(window) = data.get(*position..position.saturating_add(2)) {
        if window == b"EI"
            && *position > 0
            && data.get(*position - 1).is_some_and(u8::is_ascii_whitespace)
            && data
                .get(position.saturating_add(2))
                .is_none_or(|byte| is_pdf_delimiter(*byte))
        {
            *position += 2;
            return;
        }
        *position += 1;
    }
    *position = data.len();
}

fn is_pdf_delimiter(byte: u8) -> bool {
    byte.is_ascii_whitespace()
        || matches!(byte, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'/' | b'%')
}

pub(in crate::pdf_import) fn decode_pdf_name(raw: &[u8]) -> String {
    let mut decoded = Vec::with_capacity(raw.len());
    let mut index = 0;
    while index < raw.len() {
        if raw.get(index) == Some(&b'#')
            && let (Some(high), Some(low)) = (raw.get(index + 1), raw.get(index + 2))
            && let (Some(high), Some(low)) = (hex_digit(*high), hex_digit(*low))
        {
            decoded.push(high * 16 + low);
            index += 3;
            continue;
        }
        if let Some(byte) = raw.get(index) {
            decoded.push(*byte);
        }
        index += 1;
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn skip_literal_string(data: &[u8], position: &mut usize) {
    *position = (*position).saturating_add(1);
    let mut depth = 1usize;
    while let Some(byte) = data.get(*position).copied() {
        *position += 1;
        match byte {
            b'\\' => *position = (*position).saturating_add(1).min(data.len()),
            b'(' if depth < 64 => depth += 1,
            b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
    }
}

fn skip_array(data: &[u8], position: &mut usize) {
    *position = (*position).saturating_add(1);
    let mut depth = 1usize;
    while let Some(byte) = data.get(*position).copied() {
        match byte {
            b'(' => skip_literal_string(data, position),
            b'[' if depth < 64 => {
                depth += 1;
                *position += 1;
            }
            b']' => {
                depth = depth.saturating_sub(1);
                *position += 1;
                if depth == 0 {
                    break;
                }
            }
            _ => *position += 1,
        }
    }
}

fn skip_dictionary(data: &[u8], position: &mut usize) {
    *position = (*position).saturating_add(2);
    let mut depth = 1usize;
    while data.get(*position).is_some() {
        if data.get(*position..(*position).saturating_add(2)) == Some(b"<<") && depth < 64 {
            depth += 1;
            *position += 2;
        } else if data.get(*position..(*position).saturating_add(2)) == Some(b">>") {
            depth = depth.saturating_sub(1);
            *position += 2;
            if depth == 0 {
                break;
            }
        } else if data.get(*position) == Some(&b'(') {
            skip_literal_string(data, position);
        } else {
            *position += 1;
        }
    }
}

pub(in crate::pdf_import) fn extract_page_content_streams(
    page_body: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
) -> Vec<Vec<u8>> {
    // Page content arrays form one logical stream. Keeping their order and state intact also
    // gives Form XObject expansion the correct graphics transform at each invocation.
    let mut page_contents = Vec::new();
    let content_ids = extract_contents_ids(page_body, objects);
    for c_id in content_ids {
        if let Some(content_body) = objects.get(&c_id) {
            let Some(decomp) = extract_stream_limited(
                content_body,
                objects,
                MAX_PAGE_CONTENT_BYTES.saturating_sub(page_contents.len()),
            ) else {
                continue;
            };
            page_contents.extend(decomp);
            page_contents.push(b'\n');
            if page_contents.len() >= MAX_PAGE_CONTENT_BYTES {
                break;
            }
        }
    }
    (!page_contents.is_empty())
        .then_some(page_contents)
        .into_iter()
        .collect()
}
