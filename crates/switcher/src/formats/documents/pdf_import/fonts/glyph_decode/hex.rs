pub(in crate::pdf_import) fn hex_bytes(hex: &[u8]) -> Vec<u8> {
    let mut digits = hex
        .iter()
        .copied()
        .filter(|byte| !byte.is_ascii_whitespace());
    let mut bytes = Vec::new();
    while let Some(high) = digits.next() {
        // The PDF hex-string syntax pads the last high nibble with a zero.
        let low = digits.next().unwrap_or(b'0');
        if let Some((high, low)) = (high as char).to_digit(16).zip((low as char).to_digit(16)) {
            bytes.push(((high << 4) | low) as u8);
        }
    }
    bytes
}
