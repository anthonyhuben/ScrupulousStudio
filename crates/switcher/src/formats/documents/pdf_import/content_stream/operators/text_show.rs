//! Text-show operators and their literal, hex, and TJ-array operands.
use super::super::super::fonts::{PdfCMap, decode_glyphs, hex_bytes, literal_bytes};
use super::super::super::model::{FontInfo, TextGeometry, TextToken};
use super::super::strings::{extract_literal_string, extract_trailing_ascii_words};
use super::super::text_state::{advance_text_line, make_token};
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
        let (bytes, next) = string_bytes(data, i);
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
        shown.push(&bytes, font, cmap, &state.graphics);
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
    let average_width = shown.width_em / shown.glyph_characters.max(1) as f32
        * state.graphics.horizontal_scale.abs();
    // Searchable scans can carry large upright cover words in an invisible OCR layer.
    let mapped_ocr_text = nearly_horizontal
        && state.graphics.render_mode == 3
        && cmap.is_some()
        && font.is_some_and(|font| font.ocr_text_layer);
    if let Some(mut token) = make_token(
        &shown.text,
        matrix,
        state.graphics.font_size,
        page_height,
        style,
        average_width,
        mapped_ocr_text,
    ) {
        if nearly_horizontal {
            token.geometry = Some(TextGeometry {
                baseline: matrix[5],
                font_size: state.graphics.font_size.abs() * matrix[3].abs(),
                below_baseline: -matrix[3].signum(),
                centers: shown
                    .centers
                    .into_iter()
                    .map(|x| matrix[4] + matrix[0] * x)
                    .collect(),
                right_edges: shown
                    .right_edges
                    .into_iter()
                    .map(|x| matrix[4] + matrix[0] * x)
                    .collect(),
            });
        }
        tokens.push(token);
    }
    state.matrix[4] += state.matrix[0] * shown.offset;
    state.matrix[5] += state.matrix[1] * shown.offset;
    Some(op + operator)
}

#[derive(Default)]
struct ShownText {
    text: String,
    centers: Vec<f32>,
    right_edges: Vec<f32>,
    offset: f32,
    width_em: f32,
    glyph_characters: usize,
    pending_adjustment_em: f32,
}

impl ShownText {
    fn push(
        &mut self,
        bytes: &[u8],
        font: Option<&FontInfo>,
        cmap: Option<&PdfCMap>,
        state: &GraphicsState,
    ) {
        let em = state.font_size * state.horizontal_scale;
        decode_glyphs(bytes, font, cmap, |code, word_space, text| {
            let adjustment = std::mem::take(&mut self.pending_adjustment_em);
            // Defer a TJ gap until the next glyph so an explicit encoded space
            // is never duplicated and adjustments can cancel one another.
            if adjustment >= 0.14
                && self
                    .text
                    .chars()
                    .next_back()
                    .is_some_and(|c| !c.is_whitespace())
                && text
                    .chars()
                    .next()
                    .is_some_and(|c| !c.is_whitespace() && !c.is_control())
            {
                self.text.push(' ');
                self.centers.push(self.offset - adjustment * em * 0.5);
                self.right_edges.push(self.offset);
            }
            let width_em = font.map_or(0.52, |font| font.glyph_width(code));
            let width = width_em * em;
            let characters = text
                .chars()
                .filter(|character| !character.is_control() || character.is_whitespace());
            let count = characters.clone().count();
            if count != 0 {
                let share = width / count as f32;
                for (index, character) in characters.enumerate() {
                    self.text.push(if character.is_control() {
                        ' '
                    } else {
                        character
                    });
                    self.centers
                        .push(self.offset + share * (index as f32 + 0.5));
                    self.right_edges
                        .push(self.offset + share * (index as f32 + 1.0));
                }
                self.width_em += width_em;
                self.glyph_characters += count;
            }
            let spacing =
                state.character_spacing + if word_space { state.word_spacing } else { 0.0 };
            self.offset += width + spacing * state.horizontal_scale;
        });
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

fn string_bytes(data: &[u8], start: usize) -> (Vec<u8>, usize) {
    if data[start] == b'(' {
        let (raw, next) = extract_literal_string(data, start);
        return (literal_bytes(&raw), next);
    }
    let mut i = start + 1;
    while i < data.len() && data[i] != b'>' {
        i += 1;
    }
    (hex_bytes(&data[start + 1..i]), (i + 1).min(data.len()))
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
            let (bytes, next) = string_bytes(data, i);
            shown.push(&bytes, font, cmap, state);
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
                let adjustment = -shift / 1000.0;
                shown.pending_adjustment_em += adjustment;
                shown.offset += adjustment * state.font_size * state.horizontal_scale;
            }
        } else {
            i += 1;
        }
        i = skip_space(data, i);
    }
    (i + 1).min(data.len())
}
