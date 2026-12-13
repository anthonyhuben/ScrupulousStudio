use super::super::super::model::TextToken;
use super::super::super::screenplay::{
    is_character_cue_line, is_scene_heading, is_shot, is_transition,
};

fn detect_dual_cue_split(tokens: &[TextToken]) -> Option<(usize, f32)> {
    let min_x = tokens.first()?.x;
    let max_x = tokens.last()?.x;
    if min_x >= 270.0 || max_x < 330.0 {
        return None;
    }

    let (split, _) = tokens
        .windows(2)
        .enumerate()
        .filter_map(|(index, pair)| {
            let gap = pair[1].x - token_end(&pair[0]);
            (pair[1].x >= 280.0 && gap > 35.0).then_some((index + 1, gap))
        })
        .max_by(|left, right| left.1.total_cmp(&right.1))?;
    let (left, right) = tokens.split_at(split);
    let left_cue: String = left.iter().map(|token| token.text.as_str()).collect();
    let right_cue: String = right.iter().map(|token| token.text.as_str()).collect();
    if !is_character_cue_line(&left_cue) || !is_character_cue_line(&right_cue) {
        return None;
    }

    // Preserve the actual cue break. Speech in both columns starts to the left
    // of its cue, so use the cue starts to estimate where the speech gutter is.
    Some((split, (min_x + right[0].x) / 2.0))
}

fn token_char_width(token: &TextToken) -> f32 {
    if token.char_width.is_finite() && token.char_width > 0.0 {
        token.char_width
    } else {
        7.2
    }
}

pub(super) fn token_end(token: &TextToken) -> f32 {
    let count = token.text.trim_end().chars().count();
    let width = token_char_width(token);
    token
        .geometry
        .as_ref()
        .and_then(|geometry| geometry.centers.get(count.checked_sub(1)?))
        .map_or(token.x + count as f32 * width, |center| {
            center + width * 0.5
        })
}

fn speech_split(tokens: &[TextToken], estimated_x: f32) -> usize {
    if tokens.first().is_none_or(|token| token.x >= estimated_x) {
        return 0;
    }
    // A cue midpoint can pass through the left dialogue, especially when the
    // left speaker has a longer name. Prefer a nearby gap wider than word spacing.
    const GUTTER_SEARCH_POINTS: f32 = 72.0;
    tokens
        .windows(2)
        .enumerate()
        .filter_map(|(index, pair)| {
            let left_end = token_end(&pair[0]);
            let right_start = pair[1].x;
            let gap = right_start - left_end;
            let distance = ((left_end + right_start) / 2.0 - estimated_x).abs();
            let min_gap = 2.0 * token_char_width(&pair[0]).max(token_char_width(&pair[1]));
            (distance <= GUTTER_SEARCH_POINTS && gap >= min_gap).then_some((
                index + 1,
                gap,
                distance,
            ))
        })
        .max_by(|left, right| {
            left.1
                .total_cmp(&right.1)
                .then_with(|| right.2.total_cmp(&left.2))
        })
        .map_or(tokens.len(), |(split, _, _)| split)
}

#[cfg(test)]
mod tests {
    use super::super::token_grouping::group_tokens_into_lines;
    use super::TextToken;

    fn grouped_text(rows: &[(f32, f32, &str)]) -> Vec<String> {
        let tokens = rows
            .iter()
            .map(|&(x, y, text)| TextToken {
                x,
                y,
                text: text.into(),
                char_width: 7.0,
                style: Default::default(),
                geometry: None,
                underlines: Vec::new(),
            })
            .collect();
        group_tokens_into_lines(tokens, 792.0)
            .into_iter()
            .map(|line| line.text)
            .collect()
    }

    #[test]
    fn cue_midpoint_does_not_split_a_word_between_speakers() {
        let lines = grouped_text(&[
            (168.8, 128.0, "SARAH (O.S.)"),
            (392.6, 128.0, "NICKY (O.S.) (CONT’D)"),
            (107.7, 141.0, "Maybe to protect your hap"),
            (282.6, 141.0, "py"),
            (331.5, 141.0, "I don’t like that."),
            (107.6, 153.0, "A word crosses the cue"),
            (278.6, 153.0, "mid"),
            (299.6, 153.0, "point."),
            (363.0, 153.0, "Go on."),
            (107.6, 165.0, "Another word crosses the cue mid"),
            (331.6, 165.0, "point."),
        ]);
        assert_eq!(
            lines,
            [
                "SARAH (O.S.)",
                "NICKY (O.S.) (CONT’D)",
                "Maybe to protect your happy",
                "I don’t like that.",
                "A word crosses the cue midpoint.",
                "Go on.",
                "Another word crosses the cue midpoint.",
            ]
        );
    }

    #[test]
    fn a_long_left_cue_retains_its_extension() {
        let lines = grouped_text(&[
            (168.8, 128.0, "CAST OF THE RADIO "),
            (294.8, 128.0, "(O.S.)"),
            (392.6, 128.0, "NICKY"),
            (107.7, 141.0, "What's that?"),
            (331.5, 141.0, "I'm here."),
        ]);
        assert_eq!(
            lines,
            [
                "CAST OF THE RADIO (O.S.)",
                "NICKY",
                "What's that?",
                "I'm here."
            ],
        );
    }
}

#[derive(Default)]
pub(super) struct DualDialogueLayout {
    active_split: Option<f32>,
    previous_y: Option<f32>,
}

impl DualDialogueLayout {
    pub(super) fn split_line(
        &mut self,
        actual_y: f32,
        mut line_tokens: Vec<TextToken>,
    ) -> Vec<Vec<TextToken>> {
        let split = if let Some((cue_split, split_x)) = detect_dual_cue_split(&line_tokens) {
            self.active_split = Some(split_x);
            cue_split
        } else if let Some(split_x) = self.active_split {
            let line_dy = self
                .previous_y
                .map(|previous_y| (actual_y - previous_y).abs())
                .unwrap_or(0.0);
            let split = speech_split(&line_tokens, split_x);
            let (left_tokens, right_tokens) = line_tokens.split_at(split);
            let left_text: String = left_tokens
                .iter()
                .map(|token| token.text.as_str())
                .collect();
            let left_trimmed = left_text.trim();

            let is_ended = line_dy > 22.0
                || is_scene_heading(left_trimmed)
                || is_transition(left_trimmed, 0.0)
                || is_shot(left_trimmed)
                || (right_tokens.is_empty()
                    && (236.0..=365.0)
                        .contains(&left_tokens.first().map(|token| token.x).unwrap_or(0.0))
                    && is_character_cue_line(left_trimmed));

            if is_ended {
                self.active_split = None;
                line_tokens.len()
            } else {
                split
            }
        } else {
            line_tokens.len()
        };
        self.previous_y = Some(actual_y);

        if split > 0 && split < line_tokens.len() {
            let right = line_tokens.split_off(split);
            return vec![line_tokens, right];
        }
        vec![line_tokens]
    }
}
