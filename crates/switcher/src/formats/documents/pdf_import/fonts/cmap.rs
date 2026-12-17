use super::super::pdf_structure::{extract_ref_id, extract_stream, find_subsequence};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Default)]
pub(in crate::pdf_import) struct PdfCMap {
    mappings: BTreeMap<(usize, u32), String>,
    large_ranges: BTreeMap<(usize, u32), (u32, Vec<u16>)>,
    source_code_bytes: Vec<usize>,
    code_spaces: Vec<(usize, u32, u32)>,
}

impl PdfCMap {
    #[cfg(test)]
    pub(in crate::pdf_import) fn get(&self, code: &u32) -> Option<Cow<'_, str>> {
        self.source_code_bytes
            .iter()
            .find_map(|&width| self.mapping(width, *code))
    }

    pub(in crate::pdf_import) fn is_empty(&self) -> bool {
        self.mappings.is_empty() && self.large_ranges.is_empty()
    }

    fn range_mapping(&self, width: usize, code: u32) -> Option<(&[u16], u32)> {
        let (&(_, start), (end, target)) = self
            .large_ranges
            .range((width, 0)..=(width, code))
            .next_back()?;
        (code <= *end).then_some((target.as_slice(), code - start))
    }

    fn mapping(&self, width: usize, code: u32) -> Option<Cow<'_, str>> {
        if let Some(text) = self.mappings.get(&(width, code)) {
            return Some(Cow::Borrowed(text));
        }
        let (target, offset) = self.range_mapping(width, code)?;
        increment_cmap_string(target, offset).map(Cow::Owned)
    }

    pub(in crate::pdf_import) fn next_glyph(
        &self,
        bytes: &[u8],
    ) -> (usize, u32, Option<Cow<'_, str>>) {
        let candidates = self
            .source_code_bytes
            .iter()
            .filter_map(|&width| bytes.get(..width).map(|bytes| (width, glyph_code(bytes))));
        // A declared code space determines the byte boundary even if that code
        // has no Unicode mapping. Otherwise prefer the longest mapped code.
        let matched = if self.code_spaces.is_empty() {
            candidates.clone().rev().find(|&(width, code)| {
                self.mappings.contains_key(&(width, code))
                    || self.range_mapping(width, code).is_some()
            })
        } else {
            candidates.clone().find(|&(width, code)| {
                self.code_spaces
                    .iter()
                    .any(|&(size, start, end)| size == width && (start..=end).contains(&code))
            })
        };
        let (width, code) = matched
            .or_else(|| candidates.last())
            .unwrap_or_else(|| (1, glyph_code(&bytes[..1])));
        (width, code, self.mapping(width, code))
    }
}

fn glyph_code(bytes: &[u8]) -> u32 {
    bytes
        .iter()
        .fold(0, |code, byte| (code << 8) | u32::from(*byte))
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
    let mut large_ranges = BTreeMap::new();
    let tokens = tokenize_cmap(data);
    let code_spaces = parse_code_spaces(&tokens);
    let mut source_code_bytes = code_spaces
        .iter()
        .map(|(width, _, _)| *width)
        .collect::<BTreeSet<_>>();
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
                        let width = cmap_token_byte_len(source_token);
                        source_code_bytes.insert(width);
                        map.insert((width, source), target);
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
                    let width = cmap_token_byte_len(source_token);
                    source_code_bytes.insert(width);
                    i += 2;

                    if tokens.get(i).is_some_and(|token| token == "[") {
                        i += 1;
                        let mut source = start;
                        while source <= end && i < tokens.len() && tokens[i] != "]" {
                            if let Some(target) = parse_cmap_string(&tokens[i]) {
                                map.insert((width, source), target);
                            }
                            let Some(next) = source.checked_add(1) else {
                                i += 1;
                                break;
                            };
                            source = next;
                            i += 1;
                        }
                        if tokens.get(i).is_some_and(|token| token == "]") {
                            i += 1;
                        }
                    } else if let Some(target) = tokens.get(i).and_then(|token| cmap_utf16(token)) {
                        if end.saturating_sub(start) >= 4096 {
                            // Full-range OCR maps describe every two-byte code. Resolve those
                            // lazily so distant Unicode characters are neither dropped nor eagerly allocated.
                            large_ranges.insert((width, start), (end, target));
                        } else {
                            for source in start..=end {
                                if let Some(character) =
                                    increment_cmap_string(&target, source - start)
                                {
                                    map.insert((width, source), character);
                                }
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

    PdfCMap {
        mappings: map,
        large_ranges,
        source_code_bytes: source_code_bytes.into_iter().collect(),
        code_spaces,
    }
}

fn parse_code_spaces(tokens: &[String]) -> Vec<(usize, u32, u32)> {
    let mut spaces = Vec::new();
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
                if start_len == end_len
                    && let Some(start) = parse_cmap_code(start)
                    && let Some(end) = parse_cmap_code(end)
                    && start <= end
                {
                    spaces.push((start_len, start, end));
                }
            }
            index += 2;
        }
    }
    spaces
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
    String::from_utf16(&cmap_utf16(token)?).ok()
}

fn cmap_utf16(token: &str) -> Option<Vec<u16>> {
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
    Some(utf16)
}

fn increment_cmap_string(base: &[u16], mut offset: u32) -> Option<String> {
    let mut utf16 = base.to_vec();
    for unit in utf16.iter_mut().rev() {
        if offset == 0 {
            break;
        }
        let sum = u32::from(*unit) + offset;
        *unit = sum as u16;
        offset = sum >> 16;
    }
    (offset == 0)
        .then(|| String::from_utf16(&utf16).ok())
        .flatten()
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
