//! Decode common legacy symbol-font characters into Unicode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Font {
    #[default]
    Normal,
    Symbol,
    Wingdings,
    Wingdings2,
    Wingdings3,
    Webdings,
}

impl Font {
    pub(super) fn named(name: &str) -> Self {
        match name.trim().to_ascii_lowercase().as_str() {
            "symbol" | "symbol (pcl6)" => Self::Symbol,
            "wingdings" => Self::Wingdings,
            "wingdings 2" => Self::Wingdings2,
            "wingdings 3" => Self::Wingdings3,
            "webdings" => Self::Webdings,
            _ => Self::Normal,
        }
    }

    pub(super) fn character(self, ch: char) -> char {
        let code = match u32::from(ch) {
            0xf020..=0xf0ff => u32::from(ch) - 0xf000,
            0x20..=0xff if ch != '\u{00ad}' => u32::from(ch),
            _ => return ch,
        };
        if self == Self::Normal {
            return ch;
        }
        if self == Self::Symbol {
            let alphabet = match code {
                0x41..=0x5a => Some(("ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ", code - 0x41)),
                0x61..=0x7a => Some(("αβχδεφγηιϕκλμνοπθρστυϖωξψζ", code - 0x61)),
                _ => None,
            };
            if let Some((letters, index)) = alphabet {
                return letters.chars().nth(index as usize).unwrap_or(ch);
            }
        }
        let mapped = match (self, code) {
            (Self::Symbol, 0x2d) => '−',
            (Self::Symbol, 0x2a) => '∗',
            (Self::Symbol, 0x22) => '∀',
            (Self::Symbol, 0x24) => '∃',
            (Self::Symbol, 0x40) => '≅',
            (Self::Symbol, 0x5c) => '∴',
            (Self::Symbol, 0xa5) => '∞',
            (Self::Symbol, 0xac) => '←',
            (Self::Symbol, 0xad) => '↑',
            (Self::Symbol, 0xae) => '→',
            (Self::Symbol, 0xaf) => '↓',
            (Self::Symbol, 0xb7) => '•',
            (Self::Wingdings, 0x6c) => '⚫',
            (Self::Wingdings, 0x6e) => '◼',
            (Self::Wingdings, 0x9f) => '•',
            (Self::Wingdings, 0xab) => '★',
            (Self::Wingdings, 0xfc) => '✓',
            (Self::Wingdings, 0xfe) => '🗹',
            (Self::Wingdings2, 0x52) => '☑',
            (Self::Wingdings2, 0x54) => '☒',
            (Self::Wingdings2, 0x98) => '●',
            (Self::Wingdings2, 0x99) => '○',
            (Self::Wingdings2, 0xa2) => '■',
            (Self::Wingdings2, 0xa3) => '□',
            (Self::Wingdings3, 0x70) => '▲',
            (Self::Wingdings3, 0x71) => '▼',
            (Self::Webdings, 0x61) => '✔',
            _ => return ch,
        };
        mapped
    }
}
