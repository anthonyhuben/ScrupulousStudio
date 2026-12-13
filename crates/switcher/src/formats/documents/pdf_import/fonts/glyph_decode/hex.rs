use super::super::super::model::FontInfo;
use super::super::cmap::PdfCMap;
use super::glyph_names::adobe_glyph_to_unicode;
use super::legacy_encoding::decode_simple_byte;

pub(in crate::pdf_import) fn decode_pdf_hex(
    hex: &[u8],
    font: Option<&FontInfo>,
    cmap: Option<&PdfCMap>,
) -> String {
    let mut bytes = Vec::new();
    let mut chunk = 0;
    while chunk + 1 < hex.len() {
        if let Ok(b) = u8::from_str_radix(
            std::str::from_utf8(&hex[chunk..chunk + 2]).unwrap_or(""),
            16,
        ) {
            bytes.push(b);
        }
        chunk += 2;
    }

    if bytes.starts_with(&[0xFE, 0xFF]) {
        let mut out = String::new();
        let mut j = 2;
        while j + 1 < bytes.len() {
            let code = ((bytes[j] as u16) << 8) | (bytes[j + 1] as u16);
            if code != 0
                && let Some(c) = char::from_u32(code as u32)
            {
                out.push(c);
            }
            j += 2;
        }
        return out;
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
