use super::super::model::TextToken;
use scrupulous_studio_doc::TextStyle;

pub(super) fn emit_token(
    text: &str,
    matrix: [f32; 6],
    current_font_size: f32,
    page_height: f32,
    style: TextStyle,
    average_char_width_em: f32,
    tokens: &mut Vec<TextToken>,
) {
    let clean_text: String = text
        .chars()
        .filter_map(|character| {
            if character.is_control() {
                character.is_whitespace().then_some(' ')
            } else {
                Some(character)
            }
        })
        .collect();
    if clean_text.trim().is_empty() {
        return;
    }

    let vertical_scale = matrix[2].hypot(matrix[3]);
    let effective_font_size = if current_font_size > 0.0 && vertical_scale > 0.0 {
        current_font_size * vertical_scale
    } else {
        current_font_size.abs().max(vertical_scale)
    };

    // Diagonal text is commonly a watermark over the horizontal screenplay.
    let diagonal = matrix[1].abs() > matrix[0].abs() * 0.25;
    if effective_font_size > 72.0
        || (diagonal && effective_font_size >= 36.0)
        || clean_text.contains("The Walt Disney Co.")
    {
        return;
    }

    let x = matrix[4];
    let y = if matrix[3] < 0.0 {
        matrix[5]
    } else {
        (page_height - matrix[5]).max(0.0)
    };

    let horizontal_size = current_font_size.abs() * matrix[0].hypot(matrix[1]);
    let width_scale = if horizontal_size > 0.0 {
        horizontal_size
    } else {
        effective_font_size
    };
    tokens.push(TextToken {
        geometry: None,
        underlines: Vec::new(),
        x,
        y,
        char_width: width_scale * average_char_width_em,
        style,
        text: clean_text,
    });
}

pub(super) fn advance_text_line(line_matrix: &mut [f32; 6], matrix: &mut [f32; 6], leading: f32) {
    let c = line_matrix[2];
    let d = line_matrix[3];
    let eff_leading = if leading <= 0.0 {
        if d.abs() > 1.0 { 1.0 } else { 12.0 }
    } else {
        leading
    };
    line_matrix[4] -= eff_leading * c;
    line_matrix[5] -= eff_leading * d;
    *matrix = *line_matrix;
}

#[cfg(test)]
mod tests {
    use super::emit_token;
    use crate::pdf_import::model::TextToken;
    use scrupulous_studio_doc::TextStyle;

    #[test]
    fn keeps_title_sized_text_and_filters_large_watermarks() {
        let mut tokens = Vec::<TextToken>::new();
        let matrix = [1.0, 0.0, 0.0, 1.0, 72.0, 700.0];

        emit_token(
            "SCRIPT TITLE",
            matrix,
            36.0,
            792.0,
            TextStyle::default(),
            0.6,
            &mut tokens,
        );
        emit_token(
            "WATERMARK",
            matrix,
            80.0,
            792.0,
            TextStyle::default(),
            0.6,
            &mut tokens,
        );

        assert_eq!(tokens.len(), 1);
        assert_eq!(tokens[0].text, "SCRIPT TITLE");
    }
}
