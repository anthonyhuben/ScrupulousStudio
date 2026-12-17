use super::super::model::{FontInfo, SimpleEncoding};
use super::super::pdf_structure::{
    decode_pdf_name, extract_dict_int, extract_ref_id, find_subsequence, get_resource_dict_bytes,
};
use super::standard_widths;
use std::collections::BTreeMap;
use std::ops::Range;

pub(in crate::pdf_import) fn build_font_info_map(
    objects: &BTreeMap<u32, Vec<u8>>,
) -> BTreeMap<String, FontInfo> {
    let mut font_map = BTreeMap::new();
    let font_info_by_id = build_font_object_info_map(objects);

    // Keep a document-wide fallback for resources inherited through unusual structures.
    for body in objects.values() {
        if let Some(pos) = find_subsequence(body, b"/Font") {
            let slice = &body[pos + 5..];
            for (font_name, font_id) in parse_font_resource_refs(slice, objects) {
                if let Some(info) = font_info_by_id.get(&font_id) {
                    font_map.insert(font_name, info.clone());
                }
            }
        }
    }
    font_map
}

/// Resolves resource-name collisions using the page's own font dictionary. Resource names
/// such as `/F1` are local to a page, so a document-wide map alone can apply another page's
/// character map to the current text stream.
pub(in crate::pdf_import) fn build_page_font_info_map(
    page_body: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
    font_info_by_id: &BTreeMap<u32, FontInfo>,
    fallback: &BTreeMap<String, FontInfo>,
) -> BTreeMap<String, FontInfo> {
    let mut font_map = fallback.clone();
    let mut current_body = Some(page_body);
    let mut visited = std::collections::BTreeSet::new();

    while let Some(body) = current_body {
        if let Some(resources) = get_resource_dict_bytes(body, objects) {
            if let Some(pos) = find_subsequence(resources, b"/Font") {
                for (font_name, font_id) in parse_font_resource_refs(&resources[pos + 5..], objects)
                {
                    if let Some(info) = font_info_by_id.get(&font_id) {
                        font_map.insert(font_name, info.clone());
                    }
                }
                return font_map;
            }
        }

        let Some(parent_id) = extract_ref_id(body, b"/Parent") else {
            break;
        };
        if !visited.insert(parent_id) {
            break;
        }
        current_body = objects.get(&parent_id).map(|body| body.as_slice());
    }

    font_map
}

/// Resolves a Form XObject's font resource names over the caller's inherited fonts.
pub(in crate::pdf_import) fn build_resource_font_info_map(
    resources: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
    font_info_by_id: &BTreeMap<u32, FontInfo>,
    inherited: &BTreeMap<String, FontInfo>,
) -> BTreeMap<String, FontInfo> {
    let mut font_map = inherited.clone();
    if let Some(position) = find_subsequence(resources, b"/Font") {
        for (font_name, font_id) in parse_font_resource_refs(&resources[position + 5..], objects) {
            if let Some(info) = font_info_by_id.get(&font_id) {
                font_map.insert(font_name, info.clone());
            }
        }
    }
    font_map
}

pub(in crate::pdf_import) fn build_font_object_info_map(
    objects: &BTreeMap<u32, Vec<u8>>,
) -> BTreeMap<u32, FontInfo> {
    let mut font_info_by_id = BTreeMap::new();
    for (&font_id, body) in objects {
        if font_name(body, b"/Type").as_deref() != Some("Font") {
            continue;
        }

        let descendant = find_subsequence(body, b"/DescendantFonts")
            .and_then(|pos| {
                let rest = &body[pos + b"/DescendantFonts".len()..];
                let start = rest.iter().position(|byte| *byte == b'[')?;
                extract_ref_id(&rest[start + 1..], b"")
            })
            .and_then(|id| objects.get(&id));
        let font_body = descendant.map_or(body.as_slice(), Vec::as_slice);
        let descriptor = extract_ref_id(font_body, b"/FontDescriptor")
            .and_then(|id| objects.get(&id).map(Vec::as_slice));
        let mut is_bold = false;
        let mut is_italic = false;
        let mut ocr_text_layer = false;
        for name in [
            font_name(body, b"/BaseFont"),
            font_name(font_body, b"/BaseFont"),
            descriptor.and_then(|body| font_name(body, b"/FontName")),
        ]
        .into_iter()
        .flatten()
        {
            let name = name.split_once('+').map_or(name.as_str(), |(_, name)| name);
            let name = name.to_ascii_lowercase();
            ocr_text_layer |= name == "glyphlessfont";
            is_bold |= ["bold", "black", "heavy", "demi"]
                .iter()
                .any(|style| name.contains(style));
            is_italic |= ["italic", "oblique", "slanted"]
                .iter()
                .any(|style| name.contains(style));
        }

        if let Some(descriptor) = descriptor {
            is_bold |=
                dict_number(descriptor, b"/FontWeight").is_some_and(|weight| weight >= 600.0);
            is_italic |=
                dict_number(descriptor, b"/ItalicAngle").is_some_and(|angle| angle.abs() >= 1.0);
            if let Some(flags) = extract_dict_int(descriptor, b"/Flags") {
                is_italic |= (flags & (1 << 6)) != 0;
                is_bold |= (flags & (1 << 18)) != 0;
            }
        }

        let encoding = simple_encoding(body, objects);
        let identity_encoding = font_name(body, b"/Encoding").as_deref() == Some("Identity-H");
        let (glyph_widths_em, width_ranges_em) = if identity_encoding && descendant.is_some() {
            cid_widths(font_body, objects)
        } else {
            let mut widths = glyph_widths(body, objects);
            if widths.is_empty()
                && let Some(name) = font_name(body, b"/BaseFont")
            {
                widths = standard_widths::widths(&name, encoding);
            }
            (widths, Vec::new())
        };
        let average_char_width_em = if identity_encoding && descendant.is_some() {
            dict_number(font_body, b"/DW")
                .and_then(width_em)
                .unwrap_or(1.0)
        } else {
            descriptor
                .and_then(|dict| dict_number(dict, b"/MissingWidth"))
                .and_then(width_em)
                .filter(|width| *width > 0.0)
                .unwrap_or_else(|| average_char_width_for_font(body))
        };
        font_info_by_id.insert(
            font_id,
            FontInfo {
                cmap_id: extract_ref_id(body, b"/ToUnicode"),
                encoding,
                differences: decode_encoding_differences(&parse_encoding_differences(
                    body, objects,
                )),
                is_bold,
                is_italic,
                ocr_text_layer,
                average_char_width_em,
                glyph_widths_em,
                width_ranges_em,
                identity_encoding,
            },
        );
    }
    font_info_by_id
}

fn decode_encoding_differences(names: &BTreeMap<u8, String>) -> BTreeMap<u8, String> {
    use lopdf::{Document, Encoding, Object, dictionary};

    if names.is_empty() {
        return BTreeMap::new();
    }
    let document = Document::new();
    names
        .iter()
        .filter_map(|(&code, name)| {
            if name == ".notdef" {
                return Some((code, String::new()));
            }
            let name = name.split('.').next().unwrap_or(name);
            if let Some(hex) = name.strip_prefix("uni")
                && !hex.is_empty()
                && hex.len().is_multiple_of(4)
            {
                let units = hex
                    .as_bytes()
                    .chunks_exact(4)
                    .map(|part| u16::from_str_radix(std::str::from_utf8(part).ok()?, 16).ok())
                    .collect::<Option<Vec<_>>>()?;
                return String::from_utf16(&units).ok().map(|text| (code, text));
            }
            if let Some(hex) = name.strip_prefix('u')
                && (4..=6).contains(&hex.len())
                && let Ok(scalar) = u32::from_str_radix(hex, 16)
            {
                return char::from_u32(scalar).map(|character| (code, character.to_string()));
            }
            // Resolve other overrides even when one name is unknown. Use the
            // library's glyph list one name at a time, without any font streams.
            let differences = Object::Array(vec![
                Object::Integer(0),
                Object::Name(name.as_bytes().to_vec()),
            ]);
            let font = dictionary! {
                "Type" => "Font",
                "Encoding" => dictionary! { "Differences" => differences },
            };
            let Ok(Encoding::Differences(encoding)) = font.get_font_encoding(&document) else {
                return None;
            };
            let scalar = u32::from(encoding.map.get(&0)?.utf16_code_unit());
            char::from_u32(scalar).map(|character| (code, character.to_string()))
        })
        .collect()
}

fn glyph_widths(font_body: &[u8], objects: &BTreeMap<u32, Vec<u8>>) -> BTreeMap<u32, f32> {
    let mut widths = BTreeMap::new();
    let Some(first_char) = extract_dict_int(font_body, b"/FirstChar") else {
        return widths;
    };
    let Some(data) = width_array(font_body, b"/Widths", objects) else {
        return widths;
    };
    for (index, word) in String::from_utf8_lossy(data)
        .split_ascii_whitespace()
        .take(256)
        .enumerate()
    {
        let Some(code) = first_char
            .checked_add(index)
            .and_then(|code| u8::try_from(code).ok())
        else {
            continue;
        };
        if let Some(width) = word.parse().ok().and_then(width_em) {
            // Simple-font /Widths are indexed by encoded byte, independently of
            // Differences and ToUnicode mappings.
            widths.insert(u32::from(code), width);
        }
    }
    widths
}

fn width_em(width: f32) -> Option<f32> {
    (width.is_finite() && width >= 0.0).then_some(width / 1000.0)
}

fn cid_widths(
    font: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
) -> (BTreeMap<u32, f32>, Vec<(Range<u32>, f32)>) {
    let mut widths = BTreeMap::new();
    let mut ranges = Vec::new();
    let Some(data) = width_array(font, b"/W", objects) else {
        return (widths, ranges);
    };
    let spaced = String::from_utf8_lossy(data)
        .replace('[', " [ ")
        .replace(']', " ] ");
    let mut words = spaced.split_ascii_whitespace();
    while let Some(start) = words.next().and_then(|word| word.parse::<u16>().ok()) {
        match words.next() {
            Some("[") => {
                let mut code = u32::from(start);
                for word in words.by_ref().take_while(|word| *word != "]") {
                    if code <= u32::from(u16::MAX)
                        && let Some(width) = word.parse().ok().and_then(width_em)
                    {
                        widths.insert(code, width);
                    }
                    code = code.saturating_add(1);
                }
            }
            Some(end) => {
                if let Ok(end) = end.parse::<u16>()
                    && let Some(width) = words
                        .next()
                        .and_then(|word| word.parse().ok())
                        .and_then(width_em)
                    && start <= end
                {
                    ranges.push((u32::from(start)..u32::from(end) + 1, width));
                }
            }
            None => break,
        }
    }
    (widths, ranges)
}

fn width_array<'a>(
    body: &'a [u8],
    key: &[u8],
    objects: &'a BTreeMap<u32, Vec<u8>>,
) -> Option<&'a [u8]> {
    let value = dictionary_value(body, key)?;
    let data = if value.starts_with(b"[") {
        value
    } else {
        objects.get(&extract_ref_id(value, b"")?)?
    };
    let start = data.iter().position(|byte| *byte == b'[')? + 1;
    let mut depth = 1;
    for (index, &byte) in data[start..].iter().enumerate() {
        match byte {
            b'[' => depth += 1,
            b']' => {
                depth -= 1;
                if depth == 0 {
                    return Some(&data[start..start + index]);
                }
            }
            _ => {}
        }
    }
    None
}

fn simple_encoding(font_body: &[u8], objects: &BTreeMap<u32, Vec<u8>>) -> Option<SimpleEncoding> {
    let encoding = if let Some(id) = extract_ref_id(font_body, b"/Encoding") {
        objects.get(&id)?.as_slice()
    } else {
        let position = find_subsequence(font_body, b"/Encoding")?;
        &font_body[position + b"/Encoding".len()..]
    };
    // Encoding can name a predefined encoding directly or override its BaseEncoding.
    let encoding = if let Some(position) = find_subsequence(encoding, b"/BaseEncoding") {
        &encoding[position + b"/BaseEncoding".len()..]
    } else {
        encoding
    };
    let name = encoding
        .split(|byte| byte.is_ascii_whitespace() || matches!(*byte, b'/' | b'<' | b'>'))
        .find(|word| !word.is_empty())?;
    match name {
        b"MacRomanEncoding" => Some(SimpleEncoding::MacRoman),
        b"WinAnsiEncoding" => Some(SimpleEncoding::WinAnsi),
        _ => None,
    }
}

fn parse_font_resource_refs(
    font_dict_slice: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
) -> BTreeMap<String, u32> {
    let mut slice = font_dict_slice;
    let mut index = 0;
    while index < slice.len() && slice[index].is_ascii_whitespace() {
        index += 1;
    }
    slice = &slice[index..];

    if let Some(font_dict_id) = extract_ref_id(slice, b"") {
        let Some(referenced) = objects.get(&font_dict_id) else {
            return BTreeMap::new();
        };
        slice = referenced;
    }
    let Some(start) = find_subsequence(slice, b"<<") else {
        return BTreeMap::new();
    };
    let dict_start = start + 2;
    let dict_end = find_subsequence(&slice[dict_start..], b">>")
        .map(|end| dict_start + end)
        .unwrap_or(slice.len());
    let dict = String::from_utf8_lossy(&slice[dict_start..dict_end]);
    let mut refs = BTreeMap::new();
    for part in dict.split('/') {
        let mut words = part.split_ascii_whitespace();
        let Some(name) = words.next() else { continue };
        let Some(id) = words.next().and_then(|word| word.parse::<u32>().ok()) else {
            continue;
        };
        if words.nth(1) == Some("R") {
            refs.insert(name.to_string(), id);
        }
    }
    refs
}

fn font_name(body: &[u8], key: &[u8]) -> Option<String> {
    // An earlier name such as /Type0 is a value of /Subtype, not the /Type key.
    let name = dictionary_value(body, key)?.strip_prefix(b"/")?;
    let end = name
        .iter()
        .position(|byte| {
            byte.is_ascii_whitespace()
                || matches!(byte, b'/' | b'<' | b'>' | b'[' | b']' | b'(' | b')')
        })
        .unwrap_or(name.len());
    Some(decode_pdf_name(&name[..end]))
}

fn dict_number(body: &[u8], key: &[u8]) -> Option<f32> {
    let bytes = dictionary_value(body, key)?;
    let end = bytes
        .iter()
        .position(|byte| !matches!(byte, b'0'..=b'9' | b'.' | b'+' | b'-'))
        .unwrap_or(bytes.len());
    std::str::from_utf8(&bytes[..end]).ok()?.parse().ok()
}

fn dictionary_value<'a>(body: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    body.windows(key.len())
        .enumerate()
        .find_map(|(index, candidate)| {
            let tail = &body[index + key.len()..];
            (candidate == key
                && tail.first().is_some_and(|byte| {
                    byte.is_ascii_whitespace() || matches!(*byte, b'/' | b'<' | b'>' | b'[' | b'(')
                }))
            .then(|| tail.trim_ascii_start())
        })
}

fn average_char_width_for_font(font_body: &[u8]) -> f32 {
    let name = font_name(font_body, b"/BaseFont")
        .unwrap_or_default()
        .to_ascii_lowercase();
    if name.contains("courier") {
        0.6
    } else if name.contains("times") {
        0.5
    } else {
        0.52
    }
}

pub(in crate::pdf_import) fn parse_encoding_differences(
    font_body: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
) -> BTreeMap<u8, String> {
    let mut diff_map = BTreeMap::new();
    let enc_slice = if let Some(enc_id) = extract_ref_id(font_body, b"/Encoding") {
        objects.get(&enc_id).map(|b| b.as_slice())
    } else {
        find_subsequence(font_body, b"/Encoding").map(|pos| &font_body[pos + 9..])
    };

    let Some(slice) = enc_slice else {
        return diff_map;
    };
    let Some(diff_pos) = find_subsequence(slice, b"/Differences") else {
        return diff_map;
    };
    let diff_data = &slice[diff_pos + 12..];
    let Some(start_bracket) = diff_data.iter().position(|&b| b == b'[') else {
        return diff_map;
    };
    let Some(end_bracket) = diff_data[start_bracket..].iter().position(|&b| b == b']') else {
        return diff_map;
    };
    let array_slice = &diff_data[start_bracket + 1..start_bracket + end_bracket];
    let s = String::from_utf8_lossy(array_slice).replace('/', " /");

    let mut current_code: Option<u8> = None;
    for tok in s.split_whitespace() {
        if let Ok(code) = tok.parse::<u8>() {
            current_code = Some(code);
        } else if let Some(glyph_name) = tok.strip_prefix('/')
            && let Some(code) = current_code
        {
            diff_map.insert(code, decode_pdf_name(glyph_name.as_bytes()));
            current_code = code.checked_add(1);
        }
    }

    diff_map
}
