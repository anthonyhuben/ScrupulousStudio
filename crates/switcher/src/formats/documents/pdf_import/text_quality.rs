//! Screenplay-aware checks for damaged PDF text layers.
//!
//! PDF import should prefer positioned text when it is readable and use page OCR as a
//! supplement when a PDF contains an image-backed page with a broken text layer. These
//! checks deliberately avoid treating screenplay conventions such as all-caps cues,
//! sluglines, revision marks, and ordinal scene labels as corruption.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct TextQuality {
    pub(super) hard_corruption: bool,
    pub(super) suspicious_tokens: usize,
    pub(super) words: usize,
}

impl TextQuality {
    pub(super) fn is_suspicious(self) -> bool {
        self.hard_corruption
            || (self.words >= 24
                && self.suspicious_tokens >= 2
                && self.suspicious_tokens.saturating_mul(20) >= self.words)
    }
}

pub(super) fn assess_text(text: &str) -> TextQuality {
    let mut quality = TextQuality::default();
    let mut private_use_characters = 0usize;
    let mut spacing_artifacts = 0usize;
    let total_characters = text.chars().count().max(1);
    for character in text.chars() {
        quality.hard_corruption |=
            character == '\u{fffd}' || (character.is_control() && !character.is_whitespace());
        private_use_characters += usize::from(is_private_use(character));
        spacing_artifacts += usize::from(matches!(character, '\u{00ad}' | '\u{00af}'));
    }
    quality.hard_corruption |= private_use_characters >= 2
        && private_use_characters.saturating_mul(40) >= total_characters;
    // A lost CID map can turn frequent letters and spaces into modifier marks.
    // Isolated discretionary hyphens are ordinary in typeset text.
    quality.hard_corruption |=
        spacing_artifacts >= 8 && spacing_artifacts.saturating_mul(16) >= total_characters;

    let mojibake_markers = ["Ã", "Â", "â€", "ï»¿"]
        .iter()
        .map(|marker| text.matches(marker).count())
        .sum::<usize>();
    quality.hard_corruption |= mojibake_markers >= 2;

    for word in text.split_whitespace() {
        if !word.chars().any(char::is_alphabetic) {
            continue;
        }
        quality.words += 1;
        if has_shifted_glyph_pattern(word)
            || has_glued_capital_pattern(word)
            || has_intra_word_garble(word)
            || has_long_consonant_run(word)
        {
            quality.suspicious_tokens += 1;
        }
    }
    quality
}

pub(super) fn fragment_only_lines<'a>(lines: impl IntoIterator<Item = &'a str>) -> bool {
    let mut short_lines = 0;
    for line in lines {
        if line
            .split_whitespace()
            .any(|word| word.chars().filter(|c| c.is_alphanumeric()).take(4).count() == 4)
        {
            return false;
        }
        short_lines += 1;
    }
    short_lines >= 6
}

fn is_private_use(character: char) -> bool {
    matches!(
        character as u32,
        0xe000..=0xf8ff | 0xf0000..=0xffffd | 0x100000..=0x10fffd
    )
}

fn has_shifted_glyph_pattern(word: &str) -> bool {
    let clean = word.trim_matches(|character: char| !character.is_ascii_alphanumeric());
    let upper = clean.to_ascii_uppercase();
    let letters = upper
        .bytes()
        .skip_while(u8::is_ascii_digit)
        .take_while(u8::is_ascii_uppercase)
        .count();
    clean
        .bytes()
        .next()
        .is_some_and(|byte| byte.is_ascii_digit())
        && letters >= 2
        && !matches!(
            upper.as_str(),
            "1ST" | "2ND" | "3RD" | "4TH" | "5TH" | "6TH" | "7TH" | "8TH" | "9TH"
        )
}

fn has_glued_capital_pattern(word: &str) -> bool {
    let bytes = word.as_bytes();
    bytes.windows(4).any(|window| {
        window[0].is_ascii_lowercase()
            && window[1].is_ascii_uppercase()
            && window[2].is_ascii_uppercase()
            && window[3].is_ascii_lowercase()
    })
}

fn has_intra_word_garble(word: &str) -> bool {
    let chars = word.chars().collect::<Vec<_>>();
    chars.windows(3).any(|window| {
        window[0].is_ascii_alphabetic()
            && window[2].is_ascii_alphabetic()
            && matches!(
                window[1],
                ';' | ':' | '`' | '~' | '^' | '<' | '>' | '|' | '&' | '\\' | '"' | '«' | '»' | '•'
            )
    })
}

fn has_long_consonant_run(word: &str) -> bool {
    let lexical_form = word
        .trim_matches(|character: char| !character.is_ascii_alphabetic())
        .to_ascii_lowercase();
    if lexical_form.is_empty() || scrupulous_suggest::dict::moby_contains(&lexical_form) {
        return false;
    }
    let mut run = 0usize;
    for byte in word.bytes() {
        if byte.is_ascii_alphabetic()
            && !matches!(
                byte.to_ascii_lowercase(),
                b'a' | b'e' | b'i' | b'o' | b'u' | b'y'
            )
        {
            run += 1;
            if run >= 5 {
                return true;
            }
        } else {
            run = 0;
        }
    }
    false
}
