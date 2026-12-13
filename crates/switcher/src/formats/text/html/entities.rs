pub fn windows_1252(byte: u8) -> char {
    const EXTENDED: [char; 32] = [
        '€', '\u{0081}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{008d}', 'Ž',
        '\u{008f}', '\u{0090}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ',
        '\u{009d}', 'ž', 'Ÿ',
    ];
    match byte {
        0x80..=0x9f => EXTENDED[(byte - 0x80) as usize],
        _ => char::from(byte),
    }
}

pub fn mac_roman(byte: u8) -> char {
    match byte {
        0x80 => 'Ä',
        0x81 => 'Å',
        0x82 => 'Ç',
        0x83 => 'É',
        0x84 => 'Ñ',
        0x85 => 'Ö',
        0x86 => 'Ü',
        0x87 => 'á',
        0x88 => 'à',
        0x89 => 'â',
        0x8a => 'ä',
        0x8b => 'ã',
        0x8c => 'å',
        0x8d => 'ç',
        0x8e => 'é',
        0x8f => 'è',
        0x90 => 'ê',
        0x91 => 'ë',
        0x92 => 'í',
        0x93 => 'ì',
        0x94 => 'î',
        0x95 => 'ï',
        0x96 => 'ñ',
        0x97 => 'ó',
        0x98 => 'ò',
        0x99 => 'ô',
        0x9a => 'ö',
        0x9b => 'õ',
        0x9c => 'ú',
        0x9d => 'ù',
        0x9e => 'û',
        0x9f => 'ü',
        0xc9 => '…',
        0xca => ' ',
        0xd0 => '–',
        0xd1 => '—',
        0xd2 => '“',
        0xd3 => '”',
        0xd4 => '‘',
        0xd5 => '’',
        _ => windows_1252(byte),
    }
}

pub fn decode_html_entities(input: &str) -> String {
    decode_entities_raw(input).replace('\u{00a0}', " ")
}

pub(super) fn decode_entities_raw(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut cursor = 0;
    while cursor < input.len() {
        if input.as_bytes()[cursor] == b'&' {
            let rest = &input[cursor + 1..];
            let max_scan = rest.len().min(16);
            let semicolon_pos = rest
                .as_bytes()
                .get(..max_scan)
                .and_then(|bytes| bytes.iter().position(|&byte| byte == b';'));
            let (entity, advance) = if let Some(end) = semicolon_pos {
                (&rest[..end], 1 + end + 1)
            } else {
                // Support legacy semicolon-less numeric/named entities like `&nbsp` or `&#146`
                let len = rest
                    .as_bytes()
                    .get(..max_scan)
                    .unwrap_or_default()
                    .iter()
                    .take_while(|&&byte| byte.is_ascii_alphanumeric() || byte == b'#')
                    .count();
                if (2..=8).contains(&len) {
                    (&rest[..len], 1 + len)
                } else {
                    ("", 0)
                }
            };
            if !entity.is_empty() {
                let decoded = if let Some(numeric) = entity
                    .strip_prefix("#x")
                    .or_else(|| entity.strip_prefix("#X"))
                {
                    u32::from_str_radix(numeric, 16)
                        .ok()
                        .and_then(decode_codepoint)
                } else if let Some(numeric) = entity.strip_prefix('#') {
                    numeric.parse::<u32>().ok().and_then(decode_codepoint)
                } else {
                    decode_named_entity(entity, semicolon_pos.is_some())
                };
                if let Some(c) = decoded {
                    out.push(c);
                    cursor += advance;
                    continue;
                }
            }
        }
        let c = input[cursor..].chars().next().unwrap_or_default();
        out.push(c);
        cursor += c.len_utf8();
    }
    out
}

pub(crate) fn decode_named_entity(entity: &str, has_semicolon: bool) -> Option<char> {
    // Check case-sensitive uppercase accented characters first
    match entity {
        "Eacute" => return Some('É'),
        "Egrave" => return Some('È'),
        "Ecirc" => return Some('Ê'),
        "Euml" => return Some('Ë'),
        "Aacute" => return Some('Á'),
        "Agrave" => return Some('À'),
        "Acirc" => return Some('Â'),
        "Auml" => return Some('Ä'),
        "Atilde" => return Some('Ã'),
        "Aring" => return Some('Å'),
        "AElig" => return Some('Æ'),
        "Ccedil" => return Some('Ç'),
        "Iacute" => return Some('Í'),
        "Igrave" => return Some('Ì'),
        "Icirc" => return Some('Î'),
        "Iuml" => return Some('Ï'),
        "Ntilde" => return Some('Ñ'),
        "Oacute" => return Some('Ó'),
        "Ograve" => return Some('Ò'),
        "Ocirc" => return Some('Ô'),
        "Ouml" => return Some('Ö'),
        "Otilde" => return Some('Õ'),
        "Oslash" => return Some('Ø'),
        "Uacute" => return Some('Ú'),
        "Ugrave" => return Some('Ù'),
        "Ucirc" => return Some('Û'),
        "Uuml" => return Some('Ü'),
        "Yacute" => return Some('Ý'),
        "Yuml" => return Some('Ÿ'),
        "Dagger" => return Some('‡'),
        "Prime" => return Some('″'),
        _ => {}
    }
    if !has_semicolon && !entity.eq_ignore_ascii_case("nbsp") {
        return None;
    }
    match entity.to_ascii_lowercase().as_str() {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{00a0}'),
        "ndash" => Some('–'),
        "mdash" => Some('—'),
        "lsquo" | "sbquo" => Some('‘'),
        "rsquo" => Some('’'),
        "ldquo" | "bdquo" => Some('“'),
        "rdquo" => Some('”'),
        "hellip" => Some('…'),
        "copy" => Some('©'),
        "reg" => Some('®'),
        "trade" => Some('™'),
        "bull" => Some('•'),
        "middot" => Some('·'),
        "laquo" => Some('«'),
        "raquo" => Some('»'),
        "frac12" => Some('½'),
        "frac14" => Some('¼'),
        "frac34" => Some('¾'),
        "times" => Some('×'),
        "divide" => Some('÷'),
        "cent" => Some('¢'),
        "sect" => Some('§'),
        "para" => Some('¶'),
        "dagger" => Some('†'),
        "permil" => Some('‰'),
        "prime" => Some('′'),
        "eacute" => Some('é'),
        "egrave" => Some('è'),
        "ecirc" => Some('ê'),
        "euml" => Some('ë'),
        "aacute" => Some('á'),
        "agrave" => Some('à'),
        "acirc" => Some('â'),
        "auml" => Some('ä'),
        "atilde" => Some('ã'),
        "aring" => Some('å'),
        "aelig" => Some('æ'),
        "ccedil" => Some('ç'),
        "iacute" => Some('í'),
        "igrave" => Some('ì'),
        "icirc" => Some('î'),
        "iuml" => Some('ï'),
        "ntilde" => Some('ñ'),
        "oacute" => Some('ó'),
        "ograve" => Some('ò'),
        "ocirc" => Some('ô'),
        "ouml" => Some('ö'),
        "otilde" => Some('õ'),
        "oslash" => Some('ø'),
        "uacute" => Some('ú'),
        "ugrave" => Some('ù'),
        "ucirc" => Some('û'),
        "uuml" => Some('ü'),
        "yacute" => Some('ý'),
        "yuml" => Some('ÿ'),
        "szlig" => Some('ß'),
        "iexcl" => Some('¡'),
        "iquest" => Some('¿'),
        "pound" => Some('£'),
        "yen" => Some('¥'),
        "euro" => Some('€'),
        "deg" => Some('°'),
        _ => None,
    }
}

fn decode_codepoint(value: u32) -> Option<char> {
    if value == 160 {
        Some('\u{00a0}')
    } else if (0x80..=0x9f).contains(&value) {
        Some(windows_1252(value as u8))
    } else {
        char::from_u32(value)
    }
}
