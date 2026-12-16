pub(in crate::pdf_import) fn literal_bytes(raw: &[u8]) -> Vec<u8> {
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
                    b'\r' => {
                        if raw.get(i + 1) == Some(&b'\n') {
                            i += 1;
                        }
                    }
                    b'\n' => {}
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
        } else if raw[i] == b'\r' {
            bytes.push(b'\n');
            i += if raw.get(i + 1) == Some(&b'\n') { 2 } else { 1 };
        } else {
            bytes.push(raw[i]);
            i += 1;
        }
    }
    bytes
}
