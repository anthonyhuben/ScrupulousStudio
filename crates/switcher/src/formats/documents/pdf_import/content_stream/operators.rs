//! Dispatches content-stream operators to position and text-show handlers.
mod text_position;
mod text_show;
mod underline;

use super::super::fonts::PdfCMap;
use super::super::model::{FontInfo, TextToken};
use std::collections::BTreeMap;

const IDENTITY: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

pub(super) struct TextState {
    matrix: [f32; 6],
    line_matrix: [f32; 6],
    graphics: GraphicsState,
    graphics_stack: Vec<GraphicsState>,
}

#[derive(Clone)]
struct GraphicsState {
    transform: [f32; 6],
    font: String,
    font_size: f32,
    leading: f32,
    character_spacing: f32,
    word_spacing: f32,
    horizontal_scale: f32,
    render_mode: u8,
    line_width: f32,
}

impl Default for TextState {
    fn default() -> Self {
        Self {
            matrix: IDENTITY,
            line_matrix: IDENTITY,
            graphics: GraphicsState {
                transform: IDENTITY,
                font: String::new(),
                font_size: 12.0,
                leading: 12.0,
                character_spacing: 0.0,
                word_spacing: 0.0,
                horizontal_scale: 1.0,
                render_mode: 0,
                line_width: 1.0,
            },
            graphics_stack: Vec::new(),
        }
    }
}

impl TextState {
    pub(super) fn rendering_matrix(&self) -> [f32; 6] {
        multiply_matrices(self.graphics.transform, self.matrix)
    }
}

fn is_pdf_separator(byte: &u8) -> bool {
    byte.is_ascii_whitespace()
        || matches!(
            byte,
            b'\0' | b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'/' | b'%'
        )
}

fn operator_at(data: &[u8], i: usize, operator: &[u8]) -> bool {
    (i == 0 || (data[i - 1] != b'/' && is_pdf_separator(&data[i - 1])))
        && data[i..].starts_with(operator)
        && data.get(i + operator.len()).is_none_or(is_pdf_separator)
}

fn multiply_matrices(left: [f32; 6], right: [f32; 6]) -> [f32; 6] {
    [
        left[0] * right[0] + left[2] * right[1],
        left[1] * right[0] + left[3] * right[1],
        left[0] * right[2] + left[2] * right[3],
        left[1] * right[2] + left[3] * right[3],
        left[0] * right[4] + left[2] * right[5] + left[4],
        left[1] * right[4] + left[3] * right[5] + left[5],
    ]
}

pub(in crate::pdf_import) fn parse_content_stream(
    data: &[u8],
    fonts: &BTreeMap<String, FontInfo>,
    cmaps: &BTreeMap<u32, PdfCMap>,
    page_height: f32,
) -> Vec<TextToken> {
    parse_content_stream_with_transform(data, fonts, cmaps, page_height, IDENTITY)
}

pub(in crate::pdf_import) fn parse_content_stream_with_transform(
    data: &[u8],
    fonts: &BTreeMap<String, FontInfo>,
    cmaps: &BTreeMap<u32, PdfCMap>,
    page_height: f32,
    initial_transform: [f32; 6],
) -> Vec<TextToken> {
    let mut tokens = Vec::new();
    let mut state = TextState::default();
    state.graphics.transform = initial_transform;
    let mut underlines = underline::UnderlinePaths::default();
    let mut i = 0;

    while i < data.len() {
        while i < data.len() && data[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= data.len() {
            break;
        }
        if data[i..].starts_with(b"<<") {
            i += 2;
            continue;
        }
        if data[i] == b'%' {
            while i < data.len() && !matches!(data[i], b'\n' | b'\r') {
                i += 1;
            }
            continue;
        }

        if let Some(next_i) = text_position::try_handle_operator(data, i, &mut state) {
            i = next_i;
            continue;
        }
        if let Some(next_i) = text_show::try_handle_operator(
            data,
            i,
            &mut state,
            fonts,
            cmaps,
            page_height,
            &mut tokens,
        ) {
            i = next_i;
            continue;
        }
        if let Some(next_i) = underlines.handle_operator(data, i, &state) {
            i = next_i;
            continue;
        }

        i += 1;
    }

    underlines.apply(&mut tokens);
    tokens
}
