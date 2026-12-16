use super::super::super::model::{LineFragment, TextToken};
use super::super::super::screenplay::{
    is_centered_or_act_break, is_scene_heading, is_shot, is_transition,
};
use super::super::page_filtering::{is_continuation_marker, is_page_header_or_noise};
use scrupulous_studio_doc::{TextStyle, TextStyleRange};

pub(super) fn build_line_fragments(
    actual_y: f32,
    clusters: Vec<Vec<TextToken>>,
    page_height: f32,
) -> Vec<LineFragment> {
    let mut lines = Vec::new();
    for cluster in clusters {
        let min_x = cluster.first().map(|t| t.x).unwrap_or(0.0);
        let mut line_str = String::new();
        let mut ranges: Vec<TextStyleRange> = Vec::new();
        let mut offset = 0;
        let mut prev_token_end_x = 0.0f32;

        for (i, t) in cluster.iter().enumerate() {
            let char_width = t.character_width();
            if i > 0 {
                let dx = t.x - prev_token_end_x;
                // Add space if gap indicates word separation
                // Embedded fonts often report an average cell width that is wider than
                // the current glyph's advance. Keep the gap threshold low enough to
                // preserve spaces between separately positioned title words.
                let gap = if t.geometry.is_some() && cluster[i - 1].geometry.is_some() {
                    (char_width * 0.38).clamp(1.8, 3.6)
                } else {
                    (char_width * 0.3).max(3.0)
                };
                if dx > gap
                    && !line_str.ends_with(char::is_whitespace)
                    && !t.text.starts_with(char::is_whitespace)
                {
                    line_str.push(' ');
                    // The synthesized space belongs to a styled run if both neighbors do.
                    if let Some(previous) = ranges.last().copied() {
                        let next = token_style(t, 0);
                        let space = previous.style.intersection(next);
                        TextStyleRange::push(&mut ranges, offset, offset + 1, space);
                    }
                    offset += 1;
                }
            }
            line_str.push_str(&t.text);
            let count = t.text.chars().count();
            for position in 0..count {
                TextStyleRange::push(
                    &mut ranges,
                    offset + position,
                    offset + position + 1,
                    token_style(t, position),
                );
            }
            offset += count;
            prev_token_end_x = t.end_x();
        }

        let trimmed = line_str.trim();
        if trimmed.is_empty() {
            continue;
        }
        let start = line_str[..line_str.len() - line_str.trim_start().len()]
            .chars()
            .count();
        let end = start + trimmed.chars().count();
        let mut ranges: Vec<_> = ranges
            .into_iter()
            .filter_map(|range| range.clipped(start..end, 0))
            .collect();
        let style = ranges
            .iter()
            .map(|range| range.style)
            .reduce(TextStyle::intersection)
            .unwrap_or_default();
        ranges.retain(|range| range.style != style);
        let mut line = LineFragment {
            y: actual_y,
            min_x,
            style,
            style_ranges: ranges,
            text: trimmed.to_owned(),
        };

        let in_page_margin = actual_y < 75.0 || actual_y > page_height - 67.0;
        if in_page_margin && is_page_header_or_noise(&line.text, min_x) {
            let Some(content) = strip_outer_page_numbers(&line.text) else {
                continue;
            };
            if !(is_centered_or_act_break(&content, min_x)
                || is_scene_heading(&content)
                || is_shot(&content)
                || is_transition(&content, min_x))
            {
                continue;
            }
            // A centered act heading can share its baseline with printed page numbers.
            // Remove those labels instead of dropping the actual screenplay marker.
            line.replace_text(content);
        }
        if is_continuation_marker(&line.text, in_page_margin) {
            continue;
        }

        lines.push(line);
    }
    lines
}

fn strip_outer_page_numbers(text: &str) -> Option<String> {
    let words = text.split_whitespace().collect::<Vec<_>>();
    let is_page_number = |word: &str| {
        let number = word.trim_matches('.');
        !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit())
    };
    let start = words.iter().position(|word| !is_page_number(word))?;
    let end = words.iter().rposition(|word| !is_page_number(word))?;
    if start > end {
        return None;
    }
    Some(words[start..=end].join(" "))
}

fn token_style(token: &TextToken, position: usize) -> TextStyle {
    let mut style = token.style;
    style.underline |= token
        .underlines
        .get(
            token
                .underlines
                .partition_point(|range| range.end <= position),
        )
        .is_some_and(|range| range.start <= position);
    style
}
