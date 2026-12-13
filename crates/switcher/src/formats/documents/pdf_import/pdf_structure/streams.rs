use super::byte_search::find_subsequence;
use flate2::read::ZlibDecoder;
use std::collections::BTreeMap;
use std::io::Read;
use weezl::{BitOrder, LzwStatus, decode::Decoder as LzwDecoder};

pub(in crate::pdf_import) fn extract_stream(
    body: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
) -> Vec<u8> {
    extract_stream_inner(body, objects, None).unwrap_or_default()
}

/// Extracts one stream while capping its decoded size. Image OCR uses this before allocating
/// from stream data controlled by an untrusted PDF.
pub(in crate::pdf_import) fn extract_stream_limited(
    body: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
    max_decoded_bytes: usize,
) -> Option<Vec<u8>> {
    extract_stream_inner(body, objects, Some(max_decoded_bytes))
}

fn extract_stream_inner(
    body: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
    max_decoded_bytes: Option<usize>,
) -> Option<Vec<u8>> {
    if let Some(s_pos) = find_subsequence(body, b"stream") {
        let dict = &body[..s_pos];
        let after_stream = s_pos + 6;
        let data_start = if body.get(after_stream) == Some(&b'\r')
            && body.get(after_stream + 1) == Some(&b'\n')
        {
            after_stream + 2
        } else if body.get(after_stream) == Some(&b'\n') {
            after_stream + 1
        } else {
            after_stream
        };

        let length_opt = extract_stream_length(dict, objects);
        let stream_data = if let Some(len) = length_opt {
            let end = data_start.saturating_add(len).min(body.len());
            &body[data_start..end]
        } else if let Some(e_pos) = find_subsequence(&body[data_start..], b"endstream") {
            &body[data_start..data_start + e_pos]
        } else {
            &body[data_start..]
        };

        return decode_stream_filters(stream_data, dict, max_decoded_bytes);
    }
    None
}

fn decode_stream_filters(
    stream_data: &[u8],
    dict: &[u8],
    max_decoded_bytes: Option<usize>,
) -> Option<Vec<u8>> {
    if max_decoded_bytes.is_some_and(|maximum| stream_data.len() > maximum) {
        return None;
    }
    let Some(filters) = extract_filter_names(dict) else {
        if max_decoded_bytes.is_some_and(|maximum| stream_data.len() > maximum) {
            return None;
        }
        return Some(stream_data.to_vec());
    };
    let mut out = stream_data.to_vec();
    for (index, filter) in filters.iter().enumerate() {
        match filter.as_str() {
            "ASCII85Decode" | "A85" => {
                out = decode_ascii85(&out, max_decoded_bytes)?;
            }
            "ASCIIHexDecode" | "AHx" => {
                out = decode_ascii_hex(&out, max_decoded_bytes)?;
            }
            "RunLengthDecode" | "RL" => {
                out = decode_run_length(&out, max_decoded_bytes)?;
            }
            "LZWDecode" | "LZW" => {
                let early_change = extract_dict_int(dict, b"/EarlyChange").unwrap_or(1);
                out = decode_pdf_lzw(&out, max_decoded_bytes, early_change)?;
                out = apply_flate_predictor(out, dict)?;
            }
            "FlateDecode" | "Fl" => {
                let mut decoder = ZlibDecoder::new(out.as_slice());
                let mut decoded = Vec::new();
                let decode_result = if let Some(maximum) = max_decoded_bytes {
                    let read_limit = u64::try_from(maximum).unwrap_or(u64::MAX).saturating_add(1);
                    decoder.take(read_limit).read_to_end(&mut decoded)
                } else {
                    decoder.read_to_end(&mut decoded)
                };
                if decode_result.is_err()
                    || max_decoded_bytes.is_some_and(|maximum| decoded.len() > maximum)
                {
                    return unsupported_filter_result(stream_data, max_decoded_bytes);
                }
                out = apply_flate_predictor(decoded, dict)?;
            }
            // These codecs are handled by the OCR image decoders. Their encoded bytes must be
            // returned after any outer ASCII filters have been removed.
            "DCTDecode" | "DCT" | "CCITTFaxDecode" | "CCF" => {
                if index + 1 != filters.len() {
                    return unsupported_filter_result(stream_data, max_decoded_bytes);
                }
            }
            _ => return unsupported_filter_result(stream_data, max_decoded_bytes),
        }
        if max_decoded_bytes.is_some_and(|maximum| out.len() > maximum) {
            return None;
        }
    }
    Some(out)
}

fn unsupported_filter_result(original: &[u8], max_decoded_bytes: Option<usize>) -> Option<Vec<u8>> {
    if max_decoded_bytes.is_some_and(|maximum| original.len() > maximum) {
        return None;
    }
    max_decoded_bytes.is_none().then(|| original.to_vec())
}

fn extract_filter_names(dict: &[u8]) -> Option<Vec<String>> {
    let mut position = find_subsequence(dict, b"/Filter")?.checked_add(b"/Filter".len())?;
    while dict.get(position).is_some_and(u8::is_ascii_whitespace) {
        position += 1;
    }
    if dict.get(position) == Some(&b'/') {
        position += 1;
        let start = position;
        while dict
            .get(position)
            .is_some_and(|byte| !is_pdf_delimiter(*byte))
        {
            position += 1;
        }
        let name = std::str::from_utf8(dict.get(start..position)?).ok()?;
        return Some(vec![name.to_owned()]);
    }
    if dict.get(position) != Some(&b'[') {
        return None;
    }
    position += 1;
    let mut filters = Vec::new();
    while let Some(byte) = dict.get(position).copied() {
        if byte.is_ascii_whitespace() {
            position += 1;
        } else if byte == b'%' {
            while dict
                .get(position)
                .is_some_and(|byte| !matches!(*byte, b'\n' | b'\r'))
            {
                position += 1;
            }
        } else if byte == b']' {
            return Some(filters);
        } else if byte == b'/' {
            position += 1;
            let start = position;
            while dict
                .get(position)
                .is_some_and(|byte| !is_pdf_delimiter(*byte))
            {
                position += 1;
            }
            filters.push(
                std::str::from_utf8(dict.get(start..position)?)
                    .ok()?
                    .to_owned(),
            );
        } else {
            position += 1;
            while dict
                .get(position)
                .is_some_and(|byte| !is_pdf_delimiter(*byte))
            {
                position += 1;
            }
        }
    }
    None
}

fn is_pdf_delimiter(byte: u8) -> bool {
    byte.is_ascii_whitespace()
        || matches!(byte, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'/' | b'%')
}

fn apply_flate_predictor(mut data: Vec<u8>, dict: &[u8]) -> Option<Vec<u8>> {
    let Some(predictor) =
        extract_dict_int(dict, b"/Predictor").filter(|predictor| (2..=15).contains(predictor))
    else {
        return Some(data);
    };
    let columns = extract_dict_int(dict, b"/Columns").unwrap_or(1);
    let colors = extract_dict_int(dict, b"/Colors").unwrap_or(1);
    let bits = extract_dict_int(dict, b"/BitsPerComponent")
        .or_else(|| extract_dict_int(dict, b"/BPC"))
        .unwrap_or(8);
    let row_bits = columns.checked_mul(colors)?.checked_mul(bits)?;
    let row_bytes = row_bits.saturating_add(7) / 8;
    let pixel_bits = colors.checked_mul(bits)?;
    let bytes_per_pixel = (pixel_bits.saturating_add(7) / 8).max(1);
    data = if predictor == 2 {
        decode_tiff_predictor(&data, columns, colors, bits)
    } else {
        decode_png_predictor(&data, row_bytes, bytes_per_pixel, predictor)
    };
    Some(data)
}

fn decode_ascii_hex(data: &[u8], limit: Option<usize>) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut high = None;
    for byte in data {
        if *byte == b'>' {
            break;
        }
        if byte.is_ascii_whitespace() {
            continue;
        }
        let nibble = hex_digit(*byte)?;
        if let Some(previous) = high.take() {
            if limit.is_some_and(|maximum| out.len() >= maximum) {
                return None;
            }
            out.push(previous * 16 + nibble);
        } else {
            high = Some(nibble);
        }
    }
    if let Some(previous) = high {
        if limit.is_some_and(|maximum| out.len() >= maximum) {
            return None;
        }
        out.push(previous * 16);
    }
    Some(out)
}

fn hex_digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn decode_ascii85(data: &[u8], limit: Option<usize>) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut group = [0_u8; 5];
    let mut group_len = 0usize;
    let mut position = if data.starts_with(b"<~") { 2 } else { 0 };
    while let Some(byte) = data.get(position).copied() {
        position += 1;
        if byte.is_ascii_whitespace() {
            continue;
        }
        if byte == b'~' && data.get(position) == Some(&b'>') {
            break;
        }
        if byte == b'z' {
            if group_len != 0 {
                return None;
            }
            if limit.is_some_and(|maximum| out.len().saturating_add(4) > maximum) {
                return None;
            }
            out.extend_from_slice(&[0; 4]);
            continue;
        }
        if !(b'!'..=b'u').contains(&byte) {
            return None;
        }
        group[group_len] = byte - b'!';
        group_len += 1;
        if group_len == 5 {
            append_ascii85_group(&group, 4, &mut out, limit)?;
            group_len = 0;
        }
    }
    if group_len == 1 {
        return None;
    }
    if group_len > 1 {
        let output_len = group_len - 1;
        for value in group.iter_mut().skip(group_len) {
            *value = 84;
        }
        append_ascii85_group(&group, output_len, &mut out, limit)?;
    }
    Some(out)
}

fn append_ascii85_group(
    group: &[u8; 5],
    output_len: usize,
    output: &mut Vec<u8>,
    limit: Option<usize>,
) -> Option<()> {
    let value = group.iter().try_fold(0_u64, |value, digit| {
        value.checked_mul(85)?.checked_add(u64::from(*digit))
    })?;
    let value = u32::try_from(value).ok()?;
    if limit.is_some_and(|maximum| output.len().saturating_add(output_len) > maximum) {
        return None;
    }
    output.extend_from_slice(&value.to_be_bytes()[..output_len]);
    Some(())
}

fn decode_run_length(data: &[u8], limit: Option<usize>) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut position = 0usize;
    while let Some(length) = data.get(position).copied() {
        position += 1;
        match length {
            0..=127 => {
                let count = usize::from(length) + 1;
                let bytes = data.get(position..position.checked_add(count)?)?;
                if limit.is_some_and(|maximum| out.len().saturating_add(count) > maximum) {
                    return None;
                }
                out.extend_from_slice(bytes);
                position += count;
            }
            128 => return Some(out),
            129..=255 => {
                let count = 257 - usize::from(length);
                let byte = *data.get(position)?;
                position += 1;
                if limit.is_some_and(|maximum| out.len().saturating_add(count) > maximum) {
                    return None;
                }
                out.resize(out.len().saturating_add(count), byte);
            }
        }
    }
    Some(out)
}

fn decode_pdf_lzw(data: &[u8], limit: Option<usize>, early_change: usize) -> Option<Vec<u8>> {
    if early_change > 1 {
        return None;
    }
    let mut decoder = if early_change == 1 {
        LzwDecoder::with_tiff_size_switch(BitOrder::Msb, 8)
    } else {
        LzwDecoder::new(BitOrder::Msb, 8)
    };
    let mut input = data;
    let mut output = Vec::new();
    let mut chunk = [0_u8; 8192];
    loop {
        let result = decoder.decode_bytes(input, &mut chunk);
        input = input.get(result.consumed_in..)?;
        if limit.is_some_and(|maximum| output.len().saturating_add(result.consumed_out) > maximum) {
            return None;
        }
        output.extend_from_slice(chunk.get(..result.consumed_out)?);
        match result.status {
            Ok(LzwStatus::Done) => return Some(output),
            Ok(LzwStatus::NoProgress) | Err(_) => return (!output.is_empty()).then_some(output),
            Ok(LzwStatus::Ok) if result.consumed_in == 0 && result.consumed_out == 0 => {
                return None;
            }
            Ok(LzwStatus::Ok) => {}
        }
    }
}

fn extract_stream_length(dict: &[u8], objects: &BTreeMap<u32, Vec<u8>>) -> Option<usize> {
    let mut search = 0;
    let value = loop {
        let position = search + find_subsequence(dict.get(search..)?, b"/Length")?;
        let end = position + b"/Length".len();
        if dict
            .get(end)
            .is_none_or(|b| is_pdf_delimiter(*b) || *b == 0)
        {
            break dict.get(end..)?;
        }
        search = end;
    };
    let mut position = 0;
    let first = length_integer(next_length_token(value, &mut position)?)?;
    if let Some(generation) = next_length_token(value, &mut position) {
        // PDF delimiters terminate tokens without requiring whitespace: in
        // `/Length 312 0 R/Filter`, 312 is an object ID, never a byte count.
        length_integer(generation)?;
        if next_length_token(value, &mut position)? != b"R" {
            return None;
        }
        let length_object = objects.get(&u32::try_from(first).ok()?)?;
        return length_integer(next_length_token(length_object, &mut 0)?);
    }
    Some(first)
}

fn length_integer(token: &[u8]) -> Option<usize> {
    std::str::from_utf8(token).ok()?.parse().ok()
}

/// Length values need only integers and `R`; stop at the next dictionary delimiter.
/// Comments are whitespace, so their contents cannot become a reference's operands.
fn next_length_token<'a>(data: &'a [u8], position: &mut usize) -> Option<&'a [u8]> {
    loop {
        while data
            .get(*position)
            .is_some_and(|b| b.is_ascii_whitespace() || *b == 0)
        {
            *position += 1;
        }
        if data.get(*position) != Some(&b'%') {
            break;
        }
        while data
            .get(*position)
            .is_some_and(|b| !matches!(b, b'\r' | b'\n'))
        {
            *position += 1;
        }
    }
    let start = *position;
    while data
        .get(*position)
        .is_some_and(|b| !is_pdf_delimiter(*b) && *b != 0)
    {
        *position += 1;
    }
    (*position > start).then_some(&data[start..*position])
}

pub(in crate::pdf_import) fn decode_png_predictor(
    data: &[u8],
    row_len: usize,
    bytes_per_pixel: usize,
    predictor: usize,
) -> Vec<u8> {
    if row_len == 0 || row_len > 56_000 || !(10..=15).contains(&predictor) {
        return Vec::new();
    }
    let has_filter_byte = predictor == 15;
    let stride = row_len.saturating_add(usize::from(has_filter_byte));
    if stride == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(data.len());
    let mut prev_row = vec![0u8; row_len];

    for chunk in data.chunks(stride) {
        if chunk.len() < stride {
            break;
        }
        let filter = if has_filter_byte {
            chunk[0] as usize
        } else {
            predictor - 10
        };
        if filter > 4 {
            break;
        }
        let row_data = if has_filter_byte { &chunk[1..] } else { chunk };
        let mut curr_row = vec![0u8; row_len];

        for i in 0..row_data.len().min(row_len) {
            let raw = row_data[i];
            let left = if i >= bytes_per_pixel {
                curr_row[i - bytes_per_pixel]
            } else {
                0
            };
            let above = prev_row[i];
            let upper_left = if i >= bytes_per_pixel {
                prev_row[i - bytes_per_pixel]
            } else {
                0
            };

            let val = match filter {
                0 => raw,
                1 => raw.wrapping_add(left),
                2 => raw.wrapping_add(above),
                3 => raw.wrapping_add(((left as u16 + above as u16) / 2) as u8),
                4 => {
                    let p = left as i32 + above as i32 - upper_left as i32;
                    let pa = (p - left as i32).abs();
                    let pb = (p - above as i32).abs();
                    let pc = (p - upper_left as i32).abs();
                    let pr = if pa <= pb && pa <= pc {
                        left
                    } else if pb <= pc {
                        above
                    } else {
                        upper_left
                    };
                    raw.wrapping_add(pr)
                }
                _ => raw,
            };
            curr_row[i] = val;
        }
        out.extend_from_slice(&curr_row[..row_data.len().min(row_len)]);
        prev_row = curr_row;
    }
    out
}

fn decode_tiff_predictor(data: &[u8], columns: usize, colors: usize, bits: usize) -> Vec<u8> {
    if colors == 0 || !matches!(bits, 1 | 2 | 4 | 8 | 16) {
        return Vec::new();
    }
    let Some(row_bits) = columns
        .checked_mul(colors)
        .and_then(|value| value.checked_mul(bits))
    else {
        return Vec::new();
    };
    let row_len = row_bits.saturating_add(7) / 8;
    if row_len == 0 || row_len > 56_000 {
        return Vec::new();
    }
    let mut out = data.to_vec();
    for row in out.chunks_mut(row_len) {
        for index in colors..columns.saturating_mul(colors) {
            let Some(sample) = read_packed_sample(row, index, bits) else {
                return Vec::new();
            };
            let Some(previous) = read_packed_sample(row, index - colors, bits) else {
                return Vec::new();
            };
            let value = sample.wrapping_add(previous) & ((1_u32 << bits) - 1);
            if !write_packed_sample(row, index, bits, value) {
                return Vec::new();
            }
        }
    }
    out
}

fn read_packed_sample(row: &[u8], index: usize, bits: usize) -> Option<u32> {
    let bit_offset = index.checked_mul(bits)?;
    if bits == 16 {
        let byte = bit_offset / 8;
        return Some(u16::from_be_bytes([*row.get(byte)?, *row.get(byte + 1)?]) as u32);
    }
    let byte = *row.get(bit_offset / 8)?;
    let shift = 8_usize.checked_sub(bits + bit_offset % 8)?;
    Some((u32::from(byte) >> shift) & ((1_u32 << bits) - 1))
}

fn write_packed_sample(row: &mut [u8], index: usize, bits: usize, value: u32) -> bool {
    let Some(bit_offset) = index.checked_mul(bits) else {
        return false;
    };
    if bits == 16 {
        let byte = bit_offset / 8;
        let Some(target) = row.get_mut(byte..byte + 2) else {
            return false;
        };
        target.copy_from_slice(&(value as u16).to_be_bytes());
        return true;
    }
    let byte_index = bit_offset / 8;
    let Some(byte) = row.get_mut(byte_index) else {
        return false;
    };
    let Some(shift) = 8_usize.checked_sub(bits + bit_offset % 8) else {
        return false;
    };
    let mask = ((1_u16 << bits) - 1) as u8;
    *byte = (*byte & !(mask << shift)) | (((value as u8) & mask) << shift);
    true
}

pub(in crate::pdf_import) fn extract_dict_int(dict: &[u8], key: &[u8]) -> Option<usize> {
    let pos = find_subsequence(dict, key)?;
    let slice = &dict[pos + key.len()..];
    let end = slice.len().min(80);
    let s = String::from_utf8_lossy(&slice[..end]);
    let words: Vec<&str> = s
        .split(|c: char| {
            c.is_ascii_whitespace() || c == '/' || c == '>' || c == '<' || c == '[' || c == ']'
        })
        .filter(|w| !w.is_empty())
        .collect();
    words.first()?.parse::<usize>().ok()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
