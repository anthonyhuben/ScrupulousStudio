use super::super::super::model::{LineFragment, TextToken};
use super::dual_dialogue::{DualDialogueLayout, token_end};
use super::line_fragment::build_line_fragments;
use super::margin_noise::is_margin_noise_token;
use crate::pdf_import::screenplay::{
    is_mirrored_scene_text, is_scene_heading, is_scene_number_token, normalized_scene_number_token,
};

pub(in crate::pdf_import) fn group_tokens_into_lines(
    tokens: Vec<TextToken>,
    page_height: f32,
) -> Vec<LineFragment> {
    let filtered_tokens: Vec<TextToken> = tokens
        .into_iter()
        .filter(|token| {
            !is_margin_noise_token(token, page_height) || is_scene_number_token(&token.text)
        })
        .collect();
    let mut sorted_tokens = filtered_tokens;
    sorted_tokens.sort_by(|a, b| {
        a.y.partial_cmp(&b.y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
    });

    // Adaptive baseline clustering groups tokens within 2.2pt into visual lines.
    let mut visual_lines: Vec<(f32, Vec<TextToken>)> = Vec::new();
    for token in sorted_tokens {
        if let Some((line_y, line_tokens)) = visual_lines.last_mut()
            && (token.y - *line_y).abs() <= 2.2
        {
            line_tokens.push(token);
        } else {
            let y = token.y;
            visual_lines.push((y, vec![token]));
        }
    }

    let mut lines = Vec::new();
    let mut dual_dialogue = DualDialogueLayout::default();
    for (actual_y, mut line_tokens) in visual_lines {
        line_tokens.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
        if line_tokens.is_empty() {
            continue;
        }
        // A detached right-margin number can label a scene without a mirrored
        // label on the left. Keep it separate from the printed heading text.
        let scene_label = if let [.., before, last] = line_tokens.as_slice()
            && last.x >= 420.0
            && last.x - token_end(before) >= 21.0
            && is_scene_number_token(&last.text)
            && (is_mirrored_margin_label(&line_tokens[..line_tokens.len() - 1], last)
                || is_scene_heading(
                    &line_tokens[..line_tokens.len() - 1]
                        .iter()
                        .map(|token| token.text.trim())
                        .collect::<Vec<_>>()
                        .join(" "),
                )) {
            line_tokens.pop()
        } else {
            let mut previous_end = None;
            let left_label = line_tokens
                .first()
                .filter(|token| token.x <= 75.0)
                .and_then(|token| normalized_scene_number_token(&token.text));
            line_tokens.retain(|token| {
                let keep = !is_margin_noise_token(token, page_height)
                    || (previous_end.is_some_and(|end| token.x - end <= 12.0)
                        && normalized_scene_number_token(&token.text)
                            .is_some_and(|number| Some(&number) != left_label.as_ref()));
                if keep {
                    previous_end = Some(token_end(token));
                }
                keep
            });
            None
        };
        if line_tokens.is_empty() {
            continue;
        }
        let mut clusters = dual_dialogue.split_line(actual_y, line_tokens);
        if let Some(label) = scene_label {
            clusters.push(vec![label]);
        }
        lines.extend(build_line_fragments(actual_y, clusters, page_height));
    }
    lines
}

fn is_mirrored_margin_label(tokens: &[TextToken], right: &TextToken) -> bool {
    if right.x < 465.0 || tokens.first().is_none_or(|left| left.x > 105.0) {
        return false;
    }
    let Some(boundary) = tokens.windows(2).position(|pair| {
        (80.0..=200.0).contains(&pair[1].x) && pair[1].x - token_end(&pair[0]) >= 12.0
    }) else {
        return false;
    };
    let (left, content) = tokens.split_at(boundary + 1);
    let left = left
        .iter()
        .map(|token| token.text.trim())
        .collect::<String>();
    let label = normalized_scene_number_token(&left);
    label.is_some()
        && label == normalized_scene_number_token(&right.text)
        && content
            .iter()
            .any(|token| is_mirrored_scene_text(&token.text))
        && !content
            .iter()
            .any(|token| token.text.chars().any(char::is_lowercase))
}
