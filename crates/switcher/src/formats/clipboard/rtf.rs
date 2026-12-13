use super::StyledText;
use scrupulous_studio_doc::TextStyle;

#[derive(Clone, Copy)]
struct State {
    style: TextStyle,
    skip: bool,
    unicode_fallback: usize,
}

/// Decode RTF character runs without promoting a partial style to the whole paragraph.
pub fn read(bytes: &[u8]) -> Option<String> {
    if bytes.len() > scrupulous_studio_doc::MAX_FILE_BYTES || !bytes.starts_with(b"{\\rtf") {
        return None;
    }
    let mut state = State {
        style: TextStyle::default(),
        skip: false,
        unicode_fallback: 1,
    };
    let mut stack = Vec::new();
    let mut output = StyledText::default();
    let mut fallback = 0;
    let mut high_surrogate = None;
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        index += 1;
        match byte {
            b'{' => stack.push(state),
            b'}' => state = stack.pop()?,
            b'\r' | b'\n' => {}
            b'\\' => {
                let next = *bytes.get(index)?;
                index += 1;
                if !next.is_ascii_alphabetic() {
                    let ch = match next {
                        b'*' => {
                            state.skip = true;
                            continue;
                        }
                        b'\'' => {
                            let hex = std::str::from_utf8(bytes.get(index..index + 2)?).ok()?;
                            index += 2;
                            crate::html::windows_1252(u8::from_str_radix(hex, 16).ok()?)
                        }
                        b'~' => '\u{00a0}',
                        b'_' => '\u{2011}',
                        b'\n' | b'\r' => '\n',
                        b'\\' | b'{' | b'}' => next as char,
                        _ => continue,
                    };
                    if fallback > 0 {
                        fallback -= 1;
                    } else if !state.skip {
                        output.push(&ch.to_string(), state.style);
                    }
                    continue;
                }
                let start = index - 1;
                while bytes.get(index).is_some_and(u8::is_ascii_alphabetic) {
                    index += 1;
                }
                let word = std::str::from_utf8(&bytes[start..index]).ok()?;
                let number_start = index;
                if bytes.get(index) == Some(&b'-') {
                    index += 1;
                }
                while bytes.get(index).is_some_and(u8::is_ascii_digit) {
                    index += 1;
                }
                let number = std::str::from_utf8(&bytes[number_start..index])
                    .ok()?
                    .parse::<i32>()
                    .ok();
                if bytes.get(index) == Some(&b' ') {
                    index += 1;
                }
                if word == "bin" {
                    index = index.checked_add(usize::try_from(number?).ok()?)?;
                    if index > bytes.len() {
                        return None;
                    }
                    continue;
                }
                if matches!(
                    word,
                    "fonttbl"
                        | "colortbl"
                        | "stylesheet"
                        | "info"
                        | "pict"
                        | "object"
                        | "header"
                        | "footer"
                        | "filetbl"
                        | "listtable"
                        | "listoverridetable"
                        | "generator"
                ) {
                    state.skip = true;
                }
                if state.skip {
                    continue;
                }
                match word {
                    "b" => state.style.bold = number != Some(0),
                    "i" => state.style.italic = number != Some(0),
                    "ul" | "uldb" => state.style.underline = number != Some(0),
                    "ulnone" => state.style.underline = false,
                    "strike" | "strikethrough" => state.style.strikethrough = number != Some(0),
                    "plain" => state.style = TextStyle::default(),
                    "uc" => state.unicode_fallback = usize::try_from(number?).ok()?.min(16),
                    "u" => {
                        let unit = number? as u16;
                        if (0xd800..=0xdbff).contains(&unit) {
                            high_surrogate = Some(unit);
                        } else {
                            let scalar = if (0xdc00..=0xdfff).contains(&unit) {
                                0x10000
                                    + ((u32::from(high_surrogate.take()?) - 0xd800) << 10)
                                    + u32::from(unit)
                                    - 0xdc00
                            } else {
                                high_surrogate = None;
                                u32::from(unit)
                            };
                            output.push(&char::from_u32(scalar)?.to_string(), state.style);
                        }
                        fallback = state.unicode_fallback;
                    }
                    "par" => output.paragraph_break(),
                    "line" => output.push("\n", state.style),
                    "tab" => output.push("\t", state.style),
                    "emdash" => output.push("—", state.style),
                    "endash" => output.push("–", state.style),
                    "lquote" => output.push("‘", state.style),
                    "rquote" => output.push("’", state.style),
                    "ldblquote" => output.push("“", state.style),
                    "rdblquote" => output.push("”", state.style),
                    "bullet" => output.push("•", state.style),
                    _ => {}
                }
            }
            _ if fallback > 0 => fallback -= 1,
            _ if !state.skip => {
                output.push(&crate::html::windows_1252(byte).to_string(), state.style)
            }
            _ => {}
        }
    }
    if !stack.is_empty() || high_surrogate.is_some() {
        return None;
    }
    output.fountain()
}
