//! Text-position and font-selection operators: BT, TL, T*, Tm, Td, TD, and Tf.
use super::super::strings::extract_trailing_ascii_words;
use super::super::text_state::advance_text_line;
use super::{TextState, multiply_matrices, operator_at};

pub(super) fn try_handle_operator(data: &[u8], i: usize, state: &mut TextState) -> Option<usize> {
    // Screenplay PDFs commonly isolate text runs in q ... cm BT ... ET Q blocks.
    if data[i..].starts_with(b"q")
        && (i == 0 || data[i - 1].is_ascii_whitespace())
        && data.get(i + 1).is_none_or(u8::is_ascii_whitespace)
    {
        state.graphics_stack.push(state.graphics.clone());
        return Some(i + 1);
    }
    if data[i..].starts_with(b"Q")
        && (i == 0 || data[i - 1].is_ascii_whitespace())
        && data.get(i + 1).is_none_or(u8::is_ascii_whitespace)
    {
        if let Some(graphics) = state.graphics_stack.pop() {
            state.graphics = graphics;
        }
        return Some(i + 1);
    }
    if data[i..].starts_with(b"cm")
        && (i == 0 || data[i - 1].is_ascii_whitespace())
        && data.get(i + 2).is_none_or(u8::is_ascii_whitespace)
    {
        let words = extract_trailing_ascii_words(data, i, 100);
        if words.len() >= 6 {
            let values = &words[words.len() - 6..];
            if let (Ok(a), Ok(b), Ok(c), Ok(d), Ok(e), Ok(f)) = (
                values[0].parse::<f32>(),
                values[1].parse::<f32>(),
                values[2].parse::<f32>(),
                values[3].parse::<f32>(),
                values[4].parse::<f32>(),
                values[5].parse::<f32>(),
            ) {
                state.graphics.transform =
                    multiply_matrices(state.graphics.transform, [a, b, c, d, e, f]);
            }
        }
        return Some(i + 2);
    }

    // BT: Begin Text
    if data[i..].starts_with(b"BT") && (i == 0 || data[i - 1].is_ascii_whitespace()) {
        state.matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        state.line_matrix = state.matrix;
        return Some(i + 2);
    }

    // TL: set the leading used by T* and the single-quote text operator.
    if data[i..].starts_with(b"TL") && (i == 0 || data[i - 1].is_ascii_whitespace()) {
        let words = extract_trailing_ascii_words(data, i, 60);
        if let Some(value) = words.last().and_then(|s| s.parse::<f32>().ok()) {
            state.graphics.leading = value.abs().max(1.0);
        }
        return Some(i + 2);
    }

    // T*: move to the next text line while retaining the line's x origin.
    if data[i..].starts_with(b"T*") && (i == 0 || data[i - 1].is_ascii_whitespace()) {
        advance_text_line(
            &mut state.line_matrix,
            &mut state.matrix,
            state.graphics.leading,
        );
        return Some(i + 2);
    }

    // Tm: a b c d x y Tm
    if data[i..].starts_with(b"Tm")
        && (i == 0 || data[i - 1].is_ascii_whitespace() || data[i - 1] == b')')
    {
        let words = extract_trailing_ascii_words(data, i, 120);
        if words.len() >= 6 {
            let last_6 = &words[words.len() - 6..];
            if let (Ok(a), Ok(b), Ok(c), Ok(d), Ok(x), Ok(y)) = (
                last_6[0].parse::<f32>(),
                last_6[1].parse::<f32>(),
                last_6[2].parse::<f32>(),
                last_6[3].parse::<f32>(),
                last_6[4].parse::<f32>(),
                last_6[5].parse::<f32>(),
            ) {
                state.matrix = [a, b, c, d, x, y];
                state.line_matrix = state.matrix;
            }
        }
        return Some(i + 2);
    }

    // Td or TD: tx ty Td / TD
    if (data[i..].starts_with(b"Td") || data[i..].starts_with(b"TD"))
        && (i == 0 || data[i - 1].is_ascii_whitespace() || data[i - 1] == b')')
    {
        let is_capital_td = data[i..].starts_with(b"TD");
        let words = extract_trailing_ascii_words(data, i, 60);
        if words.len() >= 2
            && let (Ok(tx), Ok(ty)) = (
                words[words.len() - 2].parse::<f32>(),
                words[words.len() - 1].parse::<f32>(),
            )
        {
            if is_capital_td && ty.abs() > 0.0 {
                state.graphics.leading = ty.abs();
            }
            let a = state.line_matrix[0];
            let b = state.line_matrix[1];
            let c = state.line_matrix[2];
            let d = state.line_matrix[3];
            state.line_matrix[4] += tx * a + ty * c;
            state.line_matrix[5] += tx * b + ty * d;
            state.matrix = state.line_matrix;
        }
        return Some(i + 2);
    }

    // Tf: /FontName size Tf
    if data[i..].starts_with(b"Tf") && (i == 0 || data[i - 1].is_ascii_whitespace()) {
        let words = extract_trailing_ascii_words(data, i, 60);
        if words.len() >= 2 {
            let fname = words[words.len() - 2].split('/').next_back().unwrap_or("");
            let fsize = words[words.len() - 1].parse::<f32>().unwrap_or(12.0);
            state.graphics.font = fname.to_string();
            state.graphics.font_size = fsize;
        }
        return Some(i + 2);
    }

    for op in [b"Tc".as_slice(), b"Tw", b"Tz", b"Tr", b"w"] {
        if operator_at(data, i, op) {
            let value = extract_trailing_ascii_words(data, i, 32)
                .last()
                .and_then(|word| word.parse::<f32>().ok())
                .filter(|value| value.is_finite());
            if let Some(value) = value {
                match op {
                    b"Tc" => state.graphics.character_spacing = value,
                    b"Tw" => state.graphics.word_spacing = value,
                    b"Tz" => state.graphics.horizontal_scale = value / 100.0,
                    b"Tr" => state.graphics.render_mode = value as u8,
                    b"w" => state.graphics.line_width = value.abs(),
                    _ => {}
                }
            }
            return Some(i + op.len());
        }
    }

    None
}
