//! Bounded resolution of scan colour spaces and small Indexed lookup tables.
use super::super::{extract_stream_limited, find_subsequence};
use super::content_streams::decode_pdf_name;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq)]
pub(in crate::pdf_import) enum ScanColorSpace {
    Direct(usize),
    /// One grayscale value per palette index, in the PDF's original index order.
    Indexed(Vec<u8>),
}

pub(in crate::pdf_import) fn scan_color_space(
    dict: &[u8],
    objects: &BTreeMap<u32, Vec<u8>>,
) -> Option<ScanColorSpace> {
    let key = b"/ColorSpace";
    let start = find_subsequence(dict, key)? + key.len();
    let value = Reader::new(dict.get(start..)?).value(0)?;
    resolve_space(&value, objects, 0)
}

fn resolve_space(
    value: &Value,
    objects: &BTreeMap<u32, Vec<u8>>,
    depth: usize,
) -> Option<ScanColorSpace> {
    if depth >= 16 {
        return None;
    }
    match value {
        Value::Reference(id) => {
            resolve_space(&Reader::new(objects.get(id)?).value(0)?, objects, depth + 1)
        }
        Value::Name(name) => match name.as_str() {
            "DeviceGray" | "G" => Some(ScanColorSpace::Direct(1)),
            "DeviceRGB" | "RGB" => Some(ScanColorSpace::Direct(3)),
            "DeviceCMYK" | "CMYK" => Some(ScanColorSpace::Direct(4)),
            _ => None,
        },
        Value::Array(values) => match values.as_slice() {
            [Value::Name(family), Value::Reference(id)] if family == "ICCBased" => {
                let profile = objects.get(id)?;
                let dict = profile
                    .split_at(find_subsequence(profile, b"stream").unwrap_or(profile.len()))
                    .0;
                let components = named_integer(dict, b"/N")?;
                matches!(components, 1 | 3 | 4)
                    .then_some(ScanColorSpace::Direct(components as usize))
            }
            [Value::Name(family), base, Value::Integer(high), lookup]
                if matches!(family.as_str(), "Indexed" | "I") && *high <= 255 =>
            {
                let ScanColorSpace::Direct(components) = resolve_space(base, objects, depth + 1)?
                else {
                    return None;
                };
                let table = lookup_bytes(lookup, objects, depth + 1)?;
                let required = (*high as usize + 1).checked_mul(components)?;
                let table = table.get(..required)?;
                let palette = table
                    .chunks_exact(components)
                    .map(sample_luma)
                    .collect::<Option<Vec<_>>>()?;
                Some(ScanColorSpace::Indexed(palette))
            }
            _ => None,
        },
        _ => None,
    }
}

fn lookup_bytes(value: &Value, objects: &BTreeMap<u32, Vec<u8>>, depth: usize) -> Option<Vec<u8>> {
    if depth >= 16 {
        return None;
    }
    match value {
        Value::Bytes(bytes) => Some(bytes.clone()),
        Value::Reference(id) => {
            let object = objects.get(id)?;
            let mut reader = Reader::new(object);
            reader.whitespace();
            if reader.data.get(reader.position..)?.starts_with(b"<<") {
                // Allow compression overhead while keeping the decoded table at 1 KiB.
                let bytes = extract_stream_limited(object, objects, 4096)?;
                (bytes.len() <= 1024).then_some(bytes)
            } else {
                lookup_bytes(&reader.value(0)?, objects, depth + 1)
            }
        }
        _ => None,
    }
}

pub(in crate::pdf_import) fn sample_luma(sample: &[u8]) -> Option<u8> {
    let rgb = match sample {
        [gray] => return Some(*gray),
        [r, g, b] => [u16::from(*r), u16::from(*g), u16::from(*b)],
        [c, m, y, k] => {
            let black = 255 - u16::from(*k);
            [*c, *m, *y].map(|v| (255 - u16::from(v)) * black / 255)
        }
        _ => return None,
    };
    Some(((rgb[0] * 77 + rgb[1] * 150 + rgb[2] * 29 + 128) >> 8) as u8)
}

fn named_integer(dict: &[u8], key: &[u8]) -> Option<u32> {
    let mut offset = 0;
    while let Some(position) = find_subsequence(dict.get(offset..)?, key) {
        let end = offset + position + key.len();
        if dict.get(end).is_some_and(|b| !delimiter(*b)) {
            offset = end;
            continue;
        }
        return Reader::new(dict.get(end..)?).integer();
    }
    None
}

enum Value {
    Name(String),
    Integer(u32),
    Reference(u32),
    Array(Vec<Value>),
    Bytes(Vec<u8>),
}

fn delimiter(b: u8) -> bool {
    b.is_ascii_whitespace()
        || matches!(b, 0 | b'/' | b'[' | b']' | b'<' | b'>' | b'(' | b')' | b'%')
}

/// Only the small PDF value forms used by scan palettes, never an entire object tree.
struct Reader<'a> {
    data: &'a [u8],
    position: usize,
    remaining: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data: &data[..data.len().min(8192)],
            position: 0,
            remaining: 64,
        }
    }

    fn whitespace(&mut self) {
        loop {
            while self
                .data
                .get(self.position)
                .is_some_and(|b| b.is_ascii_whitespace() || *b == 0)
            {
                self.position += 1;
            }
            if self.data.get(self.position) != Some(&b'%') {
                break;
            }
            while self
                .data
                .get(self.position)
                .is_some_and(|b| !matches!(b, b'\r' | b'\n'))
            {
                self.position += 1;
            }
        }
    }

    fn integer(&mut self) -> Option<u32> {
        self.whitespace();
        let start = self.position;
        while self.data.get(self.position).is_some_and(u8::is_ascii_digit) {
            self.position += 1;
        }
        if self.position == start || self.data.get(self.position).is_some_and(|b| !delimiter(*b)) {
            return None;
        }
        std::str::from_utf8(self.data.get(start..self.position)?)
            .ok()?
            .parse()
            .ok()
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        if depth >= 8 || self.remaining == 0 {
            return None;
        }
        self.remaining -= 1;
        self.whitespace();
        match *self.data.get(self.position)? {
            b'/' => {
                self.position += 1;
                let start = self.position;
                while self.data.get(self.position).is_some_and(|b| !delimiter(*b)) {
                    self.position += 1;
                }
                Some(Value::Name(decode_pdf_name(
                    self.data.get(start..self.position)?,
                )))
            }
            b'[' => {
                self.position += 1;
                let mut values = Vec::new();
                loop {
                    self.whitespace();
                    if self.data.get(self.position) == Some(&b']') {
                        self.position += 1;
                        break;
                    }
                    values.push(self.value(depth + 1)?);
                }
                Some(Value::Array(values))
            }
            b'<' | b'(' => self.string().map(Value::Bytes),
            b'0'..=b'9' => {
                let number = self.integer()?;
                let end = self.position;
                if self.integer().is_some() {
                    self.whitespace();
                    if self.data.get(self.position) == Some(&b'R')
                        && self
                            .data
                            .get(self.position + 1)
                            .is_none_or(|b| delimiter(*b))
                    {
                        self.position += 1;
                        return Some(Value::Reference(number));
                    }
                }
                self.position = end;
                Some(Value::Integer(number))
            }
            _ => None,
        }
    }

    fn string(&mut self) -> Option<Vec<u8>> {
        let hex = *self.data.get(self.position)? == b'<';
        self.position += 1;
        let mut bytes = Vec::new();
        let mut nibble = None;
        let mut nesting = 1_usize;
        loop {
            let mut b = *self.data.get(self.position)?;
            self.position += 1;
            if hex {
                if b == b'>' {
                    if let Some(high) = nibble {
                        bytes.push(high << 4);
                    }
                    return (bytes.len() <= 1024).then_some(bytes);
                }
                if b.is_ascii_whitespace() || b == 0 {
                    continue;
                }
                let digit = (b as char).to_digit(16)? as u8;
                if let Some(high) = nibble.take() {
                    bytes.push((high << 4) | digit);
                } else {
                    nibble = Some(digit);
                }
            } else {
                match b {
                    b'(' => {
                        nesting += 1;
                    }
                    b')' => {
                        nesting -= 1;
                        if nesting == 0 {
                            return Some(bytes);
                        }
                    }
                    b'\\' => {
                        b = *self.data.get(self.position)?;
                        self.position += 1;
                        b = match b {
                            b'n' => b'\n',
                            b'r' => b'\r',
                            b't' => b'\t',
                            b'b' => 8,
                            b'f' => 12,
                            b'\r' | b'\n' => {
                                if b == b'\r' && self.data.get(self.position) == Some(&b'\n') {
                                    self.position += 1;
                                }
                                continue;
                            }
                            b'0'..=b'7' => {
                                let mut octal = u16::from(b - b'0');
                                for _ in 0..2 {
                                    if let Some(next @ b'0'..=b'7') = self.data.get(self.position) {
                                        octal = octal * 8 + u16::from(*next - b'0');
                                        self.position += 1;
                                    } else {
                                        break;
                                    }
                                }
                                octal as u8
                            }
                            _ => b,
                        };
                    }
                    b'\r' => {
                        if self.data.get(self.position) == Some(&b'\n') {
                            self.position += 1;
                        }
                        b = b'\n';
                    }
                    _ => {}
                }
                bytes.push(b);
            }
            if bytes.len() > 1024 {
                return None;
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
