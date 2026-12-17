//! Focused glyph and character decoding modules.
mod hex;
mod legacy_encoding;
mod literal;

use super::super::model::FontInfo;
use super::cmap::PdfCMap;
pub(in crate::pdf_import) use hex::hex_bytes;
pub(super) use legacy_encoding::decode_simple_byte;
pub(in crate::pdf_import) use literal::literal_bytes;

/// Preserve the encoded code and word-spacing flag while emitting the Unicode
/// text for each printed glyph. One glyph may map to several editable characters.
pub(in crate::pdf_import) fn decode_glyphs(
    mut bytes: &[u8],
    font: Option<&FontInfo>,
    cmap: Option<&PdfCMap>,
    mut emit: impl FnMut(u32, bool, &str),
) {
    let identity = font.is_some_and(|font| font.identity_encoding);
    if cmap.is_none()
        && !identity
        && (bytes.starts_with(b"\xfe\xff") || bytes.starts_with(b"\xff\xfe"))
    {
        let big_endian = bytes[0] == 0xfe;
        let units = bytes[2..].chunks(2).map(|pair| match *pair {
            [first, second] if big_endian => u16::from_be_bytes([first, second]),
            [first, second] => u16::from_le_bytes([first, second]),
            _ => 0xfffd,
        });
        for character in char::decode_utf16(units) {
            let ch = character.unwrap_or(char::REPLACEMENT_CHARACTER);
            emit(u32::from(ch), false, ch.encode_utf8(&mut [0; 4]));
        }
        return;
    }
    while let Some(&first) = bytes.first() {
        let (width, code, mapped) = if let Some(cmap) = cmap {
            cmap.next_glyph(bytes)
        } else if identity && let Some(&second) = bytes.get(1) {
            (2, u32::from(u16::from_be_bytes([first, second])), None)
        } else {
            (1, u32::from(first), None)
        };
        let mut buffer = [0; 4];
        let text = if let Some(mapped) = mapped.as_deref() {
            if !mapped.is_empty() && mapped.chars().all(char::is_whitespace) {
                " "
            } else {
                mapped
            }
        } else if width == 1 && !identity {
            font.and_then(|font| font.differences.get(&first))
                .map(String::as_str)
                .unwrap_or_else(|| {
                    decode_simple_byte(first, font.and_then(|font| font.encoding))
                        .encode_utf8(&mut buffer)
                })
        } else if width == 2 && (0x20..=0xff).contains(&code) {
            char::from(code as u8).encode_utf8(&mut buffer)
        } else {
            "�"
        };
        let editable = match text {
            "ﬀ" => "ff",
            "ﬁ" => "fi",
            "ﬂ" => "fl",
            "ﬃ" => "ffi",
            "ﬄ" => "ffl",
            "ﬅ" | "ﬆ" => "st",
            _ => text,
        };
        emit(code, width == 1 && code == 32, editable);
        bytes = &bytes[width..];
    }
}

#[cfg(test)]
pub(in crate::pdf_import) fn decode_pdf_hex(
    raw: &[u8],
    font: Option<&FontInfo>,
    cmap: Option<&PdfCMap>,
) -> String {
    let mut text = String::new();
    decode_glyphs(&hex_bytes(raw), font, cmap, |_, _, glyph| {
        text.push_str(glyph)
    });
    text
}

pub(in crate::pdf_import) fn decode_pdf_literal(
    raw: &[u8],
    font: Option<&FontInfo>,
    cmap: Option<&PdfCMap>,
) -> String {
    let mut text = String::new();
    decode_glyphs(&literal_bytes(raw), font, cmap, |_, _, glyph| {
        text.push_str(glyph)
    });
    text
}
