//! Text-show operators and their literal, hex, and TJ-array operands.
use super::super::super::fonts::{PdfCMap, decode_pdf_hex, decode_pdf_literal};
use super::super::super::model::{FontInfo, TextGeometry, TextToken};
use super::super::strings::{extract_literal_string, extract_trailing_ascii_words};
use super::super::text_state::{advance_text_line, emit_token};
use super::{GraphicsState, TextState, operator_at};
use scrupulous_studio_doc::TextStyle;
use std::collections::BTreeMap;

pub(super) fn try_handle_operator(
    data: &[u8],
    i: usize,
    state: &mut TextState,
    fonts: &BTreeMap<String, FontInfo>,
    cmaps: &BTreeMap<u32, PdfCMap>,
    page_height: f32,
    tokens: &mut Vec<TextToken>,
) -> Option<usize> {
    if !matches!(data[i], b'(' | b'<' | b'[') || data[i..].starts_with(b"<<") {
        return None;
    }
    let font = fonts.get(&state.graphics.font);
    let cmap = font
        .and_then(|font| font.cmap_id)
        .and_then(|id| cmaps.get(&id));
    let mut shown = ShownText::default();
    let next = if data[i] == b'[' {
        extract_text_array(data, i, font, cmap, &state.graphics, &mut shown)
    } else {
        let (text, next) = decode_string(data, i, font, cmap);
        let op = skip_space(data, next);
        if data.get(op) == Some(&b'"') {
            let operands = extract_trailing_ascii_words(data, i, 64);
            if let [.., word, character] = operands.as_slice()
                && let (Ok(word), Ok(character)) = (word.parse::<f32>(), character.parse::<f32>())
                && word.is_finite()
                && character.is_finite()
            {
                state.graphics.word_spacing = word;
                state.graphics.character_spacing = character;
            }
        }
        shown.push(&text, font, &state.graphics);
        next
    };

    let op = skip_space(data, next);
    let operator =
        if op < data.len() && operator_at(data, op, if data[i] == b'[' { b"TJ" } else { b"Tj" }) {
            2
        } else if data[i] != b'[' && matches!(data.get(op), Some(b'\'' | b'"')) {
            advance_text_line(
                &mut state.line_matrix,
                &mut state.matrix,
                state.graphics.leading,
            );
            1
        } else {
            return Some(next);
        };

    let matrix = state.rendering_matrix();
    let nearly_horizontal = matrix[1].abs() <= 0.03 * matrix[0].abs();
    let shear = matrix[2].abs() / matrix[3].abs();
    let style = TextStyle {
        bold: font.is_some_and(|font| font.is_bold) || matches!(state.graphics.render_mode, 2 | 6),
        italic: font.is_some_and(|font| font.is_italic)
            || (nearly_horizontal && (0.10..=0.55).contains(&shear)),
        ..TextStyle::default()
    };
    let char_count = shown.centers.len();
    let average_width = shown.width_em / char_count.max(1) as f32;
    let previous_count = tokens.len();
    emit_token(
        &shown.text,
        matrix,
        state.graphics.font_size,
        page_height,
        style,
        average_width,
        tokens,
    );
    if tokens.len() > previous_count
        && nearly_horizontal
        && let Some(token) = tokens.last_mut()
    {
        token.geometry = Some(TextGeometry {
            baseline: matrix[5],
            font_size: state.graphics.font_size.abs() * matrix[3].abs(),
            below_baseline: -matrix[3].signum(),
            centers: shown
                .centers
                .into_iter()
                .map(|x| matrix[4] + matrix[0] * x)
                .collect(),
        });
    }
    state.matrix[4] += state.matrix[0] * shown.offset;
    state.matrix[5] += state.matrix[1] * shown.offset;
    Some(op + operator)
}

#[derive(Default)]
struct ShownText {
    text: String,
    centers: Vec<f32>,
    offset: f32,
    width_em: f32,
}

impl ShownText {
    fn push(&mut self, text: &str, font: Option<&FontInfo>, state: &GraphicsState) {
        let fallback = font
            .map(|font| font.average_char_width_em)
            .filter(|width| width.is_finite() && *width > 0.0)
            .unwrap_or(0.52);
        for character in text.chars() {
            let width_em = font
                .and_then(|font| font.glyph_widths_em.get(&character))
                .copied()
                .unwrap_or(fallback);
            let width = width_em * state.font_size;
            let is_space = character == ' ';
            if !character.is_control() || character.is_whitespace() {
                self.text.push(if character.is_control() {
                    ' '
                } else {
                    character
                });
                self.centers
                    .push(self.offset + width * state.horizontal_scale * 0.5);
                self.width_em += width_em;
            }
            let spacing = state.character_spacing + if is_space { state.word_spacing } else { 0.0 };
            self.offset += (width + spacing) * state.horizontal_scale;
        }
    }
}

fn skip_space(data: &[u8], mut i: usize) -> usize {
    loop {
        match data.get(i) {
            Some(byte) if byte.is_ascii_whitespace() || *byte == 0 => i += 1,
            Some(b'%') => {
                while data
                    .get(i)
                    .is_some_and(|byte| !matches!(byte, b'\r' | b'\n'))
                {
                    i += 1;
                }
            }
            _ => return i,
        }
    }
}

fn decode_string(
    data: &[u8],
    start: usize,
    font: Option<&FontInfo>,
    cmap: Option<&PdfCMap>,
) -> (String, usize) {
    if data[start] == b'(' {
        let (raw, next) = extract_literal_string(data, start);
        return (decode_pdf_literal(&raw, font, cmap), next);
    }
    let mut i = start + 1;
    let mut hex = Vec::new();
    while i < data.len() && data[i] != b'>' {
        if !data[i].is_ascii_whitespace() {
            hex.push(data[i]);
        }
        i += 1;
    }
    (decode_pdf_hex(&hex, font, cmap), (i + 1).min(data.len()))
}

fn extract_text_array(
    data: &[u8],
    start: usize,
    font: Option<&FontInfo>,
    cmap: Option<&PdfCMap>,
    state: &GraphicsState,
    shown: &mut ShownText,
) -> usize {
    let mut i = skip_space(data, start + 1);
    while i < data.len() && data[i] != b']' {
        if data[i] == b'(' || (data[i] == b'<' && !data[i..].starts_with(b"<<")) {
            let (text, next) = decode_string(data, i, font, cmap);
            shown.push(&text, font, state);
            i = next;
        } else if matches!(data[i], b'-' | b'+' | b'.' | b'0'..=b'9') {
            let start = i;
            while i < data.len() && matches!(data[i], b'-' | b'+' | b'.' | b'0'..=b'9') {
                i += 1;
            }
            if let Ok(number) = std::str::from_utf8(&data[start..i])
                && let Ok(shift) = number.parse::<f32>()
                && shift.is_finite()
            {
                let advance = -shift * state.font_size * state.horizontal_scale / 1000.0;
                // Large negative kerning adjustments can encode a word space.
                if shift <= -140.0 && !shown.text.ends_with(' ') && !shown.text.is_empty() {
                    shown.text.push(' ');
                    shown.centers.push(shown.offset + advance * 0.5);
                    shown.width_em += font.map_or(0.52, |font| font.average_char_width_em);
                }
                shown.offset += advance;
            }
        } else {
            i += 1;
        }
        i = skip_space(data, i);
    }
    (i + 1).min(data.len())
}
