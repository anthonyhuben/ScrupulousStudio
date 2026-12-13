use super::super::pdf_structure::{extract_ref_id, extract_stream, find_subsequence};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
pub(in crate::pdf_import) struct PdfCMap {
    mappings: BTreeMap<u32, String>,
    source_code_bytes: Vec<usize>,
}

impl PdfCMap {
    #[cfg(test)]
    pub(in crate::pdf_import) fn get(&self, code: &u32) -> Option<&String> {
        self.mappings.get(code)
    }

    pub(in crate::pdf_import) fn is_empty(&self) -> bool {
        self.mappings.is_empty()
    }

    pub(in crate::pdf_import) fn decode_bytes(&self, bytes: &[u8]) -> Option<String> {
        if bytes.is_empty() {
            return Some(String::new());
        }

        let default_width = [2];
        let widths = if self.source_code_bytes.is_empty() {
            &default_width[..]
        } else {
            &self.source_code_bytes
        };
        let mut output = String::new();
        let mut offset = 0;

        while offset < bytes.len() {
            let mut decoded = false;
            for width in widths.iter().rev().copied() {
                let Some(code_bytes) = bytes.get(offset..offset.saturating_add(width)) else {
                    continue;
                };
                let code = code_bytes
                    .iter()
                    .fold(0u32, |code, byte| (code << 8) | u32::from(*byte));
                if let Some(character) = self.mappings.get(&code) {
                    if !character.is_empty() && character.chars().all(char::is_whitespace) {
                        // Some single-byte ToUnicode maps expand one space glyph into
                        // several Unicode whitespace characters. Keep one visual space
                        // so token positioning still reflects the single source glyph.
                        output.push(' ');
                    } else {
                        output.push_str(character);
                    }
                    offset += width;
                    decoded = true;
                    break;
                }
            }
            if decoded {
                continue;
            }

            let fallback_width = widths
                .iter()
                .copied()
                .filter(|width| offset + width <= bytes.len())
                .max()
                .unwrap_or(1);
            if fallback_width == 2 && bytes[offset] == 0 && bytes[offset + 1] != 0 {
                output.push(bytes[offset + 1] as char);
            } else if fallback_width == 1 {
                let character = super::glyph_decode::macroman_or_winansi(bytes[offset]);
                if character != '\0' {
                    output.push(character);
                }
            }
            offset += fallback_width;
        }

        Some(output)
    }
}

pub(in crate::pdf_import) fn parse_cmaps(
    objects: &BTreeMap<u32, Vec<u8>>,
) -> BTreeMap<u32, PdfCMap> {
    let mut cmaps = BTreeMap::new();
    let mut to_unicode_ids = BTreeSet::new();
    for body in objects.values() {
        if let Some(id) = extract_ref_id(body, b"/ToUnicode") {
            to_unicode_ids.insert(id);
        }
    }

    for (&id, body) in objects {
        if to_unicode_ids.contains(&id)
            || find_subsequence(body, b"/CMap").is_some()
            || find_subsequence(body, b"beginbfchar").is_some()
        {
            let decomp = extract_stream(body, objects);
            let cmap = parse_single_cmap(&decomp);
            if !cmap.is_empty() {
                cmaps.insert(id, cmap);
            }
        }
    }
    cmaps
}

pub(in crate::pdf_import) fn parse_single_cmap(data: &[u8]) -> PdfCMap {
    let mut map = BTreeMap::new();
    let tokens = tokenize_cmap(data);
    let mut source_code_bytes = parse_code_space_lengths(&tokens);
    let mut inferred_code_bytes = None;
    let mut i = 0;
    while i < tokens.len() {
        match tokens[i].as_str() {
            "beginbfchar" => {
                i += 1;
                while i < tokens.len() && tokens[i] != "endbfchar" {
                    if let (Some(source_token), Some(target_token)) =
                        (tokens.get(i), tokens.get(i + 1))
                        && let (Some(source), Some(target)) = (
                            parse_cmap_code(source_token),
                            parse_cmap_string(target_token),
                        )
                    {
                        inferred_code_bytes
                            .get_or_insert_with(|| cmap_token_byte_len(source_token));
                        map.insert(source, target);
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
            }
            "beginbfrange" => {
                i += 1;
                while i < tokens.len() && tokens[i] != "endbfrange" {
                    let Some(source_token) = tokens.get(i) else {
                        i += 1;
                        continue;
                    };
                    let Some(start) = parse_cmap_code(source_token) else {
                        i += 1;
                        continue;
                    };
                    let Some(end_token) = tokens.get(i + 1) else {
                        i += 1;
                        continue;
                    };
                    let Some(end) = parse_cmap_code(end_token) else {
                        i += 1;
                        continue;
                    };
                    inferred_code_bytes.get_or_insert_with(|| cmap_token_byte_len(source_token));
                    i += 2;

                    if tokens.get(i).is_some_and(|token| token == "[") {
                        i += 1;
                        let mut source = start;
                        while source <= end && i < tokens.len() && tokens[i] != "]" {
                            if let Some(target) = parse_cmap_string(&tokens[i]) {
                                map.insert(source, target);
                                source = source.saturating_add(1);
                            }
                            i += 1;
                        }
                        if tokens.get(i).is_some_and(|token| token == "]") {
                            i += 1;
                        }
                    } else if let Some(target_token) = tokens.get(i) {
                        let source_count = end.saturating_sub(start).min(4096);
                        for offset in 0..=source_count {
                            if let Some(character) = increment_cmap_string(target_token, offset) {
                                map.insert(start + offset, character);
                            }
                        }
                        i += 1;
                    } else {
                        i += 1;
                    }
                }
            }
            _ => {}
        }
        i += 1;
    }

    if source_code_bytes.is_empty() {
        source_code_bytes.push(inferred_code_bytes.unwrap_or(2));
    }
    source_code_bytes.sort_unstable();
    source_code_bytes.dedup();

    PdfCMap {
        mappings: map,
        source_code_bytes,
    }
}

fn parse_code_space_lengths(tokens: &[String]) -> Vec<usize> {
    let mut lengths = Vec::new();
    let mut index = 0;
    while index < tokens.len() {
        if tokens[index] != "begincodespacerange" {
            index += 1;
            continue;
        }
        index += 1;
        while index + 1 < tokens.len() && tokens[index] != "endcodespacerange" {
            if let (Some(start), Some(end)) = (tokens.get(index), tokens.get(index + 1)) {
                let start_len = cmap_token_byte_len(start);
                let end_len = cmap_token_byte_len(end);
                if start_len > 0 && start_len == end_len {
                    lengths.push(start_len);
                }
            }
            index += 2;
        }
    }
    lengths
}

fn tokenize_cmap(data: &[u8]) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < data.len() {
        if data[i].is_ascii_whitespace() {
            i += 1;
        } else if data[i] == b'%' {
            while i < data.len() && data[i] != b'\n' && data[i] != b'\r' {
                i += 1;
            }
        } else if data[i] == b'<' && data.get(i + 1) != Some(&b'<') {
            let start = i;
            i += 1;
            while i < data.len() && data[i] != b'>' {
                i += 1;
            }
            if i < data.len() {
                i += 1;
            }
            tokens.push(String::from_utf8_lossy(&data[start..i]).into_owned());
        } else if data[i] == b'[' || data[i] == b']' {
            tokens.push((data[i] as char).to_string());
            i += 1;
        } else {
            let start = i;
            while i < data.len()
                && !data[i].is_ascii_whitespace()
                && data[i] != b'['
                && data[i] != b']'
                && data[i] != b'%'
            {
                i += 1;
            }
            if start < i {
                tokens.push(String::from_utf8_lossy(&data[start..i]).into_owned());
            }
        }
    }
    tokens
}

fn parse_cmap_code(token: &str) -> Option<u32> {
    let hex = token.strip_prefix('<')?.strip_suffix('>')?;
    let hex = hex
        .chars()
        .filter(|character| !character.is_ascii_whitespace())
        .collect::<String>();
    if hex.is_empty() || hex.len() > 8 {
        return None;
    }
    u32::from_str_radix(&hex, 16).ok()
}

fn parse_cmap_string(token: &str) -> Option<String> {
    let hex = token.strip_prefix('<')?.strip_suffix('>')?;
    let hex = hex
        .chars()
        .filter(|character| !character.is_ascii_whitespace())
        .collect::<String>();
    if hex.is_empty() || !hex.len().is_multiple_of(4) {
        return None;
    }
    let mut utf16 = Vec::new();
    for pair in hex.as_bytes().chunks_exact(4) {
        let code = u16::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok()?;
        utf16.push(code);
    }
    String::from_utf16(&utf16).ok()
}

fn increment_cmap_string(token: &str, offset: u32) -> Option<String> {
    let hex = token.strip_prefix('<')?.strip_suffix('>')?;
    let hex = hex
        .chars()
        .filter(|character| !character.is_ascii_whitespace())
        .collect::<String>();
    let target = u32::from_str_radix(&hex, 16).ok()?.checked_add(offset)?;
    let padded = format!("{target:0width$X}", width = hex.len());
    if padded.len() > hex.len() {
        return None;
    }
    if !padded.len().is_multiple_of(4) {
        return None;
    }
    parse_cmap_string(&format!("<{padded}>"))
}

fn cmap_token_byte_len(token: &str) -> usize {
    token
        .strip_prefix('<')
        .and_then(|hex| hex.strip_suffix('>'))
        .map(|hex| {
            hex.chars()
                .filter(|character| !character.is_ascii_whitespace())
                .count()
                .div_ceil(2)
        })
        .unwrap_or_default()
}
