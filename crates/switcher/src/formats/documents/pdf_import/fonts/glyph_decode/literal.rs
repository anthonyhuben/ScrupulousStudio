use super::super::super::model::FontInfo;
use super::super::cmap::PdfCMap;
use super::glyph_names::adobe_glyph_to_unicode;
use super::legacy_encoding::decode_simple_byte;

pub(in crate::pdf_import) fn decode_pdf_literal(
    raw: &[u8],
    font: Option<&FontInfo>,
    cmap: Option<&PdfCMap>,
) -> String {
    let mut bytes = Vec::new();
    let mut i = 0;

    while i < raw.len() {
        if raw[i] == b'\\' {
            i += 1;
            if i >= raw.len() {
                break;
            }
            let b = raw[i];
            if b.is_ascii_digit() && (b'0'..=b'7').contains(&b) {
                let mut oct = (b - b'0') as u32;
                i += 1;
                if i < raw.len() && (b'0'..=b'7').contains(&raw[i]) {
                    oct = oct * 8 + (raw[i] - b'0') as u32;
                    i += 1;
                    if i < raw.len() && (b'0'..=b'7').contains(&raw[i]) {
                        oct = oct * 8 + (raw[i] - b'0') as u32;
                        i += 1;
                    }
                }
                bytes.push((oct & 0xFF) as u8);
                continue;
            } else {
                match b {
                    b'n' => bytes.push(b'\n'),
                    b'r' => bytes.push(b'\r'),
                    b't' => bytes.push(b'\t'),
                    b'b' => bytes.push(0x08),
                    b'f' => bytes.push(0x0C),
                    b'(' => bytes.push(b'('),
                    b')' => bytes.push(b')'),
                    b'\\' => bytes.push(b'\\'),
                    _ => bytes.push(b),
                }
                i += 1;
                continue;
            }
        } else {
            bytes.push(raw[i]);
            i += 1;
        }
    }

    if let Some(out) = cmap.and_then(|cmap| cmap.decode_bytes(&bytes))
        && !out.is_empty()
    {
        return out;
    }

    let mut out = String::new();
    for &b in &bytes {
        if let Some(fi) = font
            && let Some(glyph_name) = fi.differences.get(&b)
            && let Some(c) = adobe_glyph_to_unicode(glyph_name)
        {
            out.push_str(c);
        } else {
            let c = decode_simple_byte(b, font.and_then(|font| font.encoding));
            if c != '\0' {
                out.push(c);
            }
        }
    }
    out
}
