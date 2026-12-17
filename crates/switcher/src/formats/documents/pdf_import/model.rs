use scrupulous_studio_doc::{Paragraph, TextStyle, TextStyleRange};
use std::collections::BTreeMap;
use std::ops::Range;

#[derive(Clone, Debug)]
pub(super) struct TextToken {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) char_width: f32,
    pub(super) style: TextStyle,
    pub(super) text: String,
    pub(super) geometry: Option<TextGeometry>,
    pub(super) underlines: Vec<Range<usize>>,
}

impl TextToken {
    pub(super) fn character_width(&self) -> f32 {
        if self.char_width.is_finite() && self.char_width > 0.0 {
            self.char_width
        } else {
            7.2
        }
    }

    pub(super) fn end_x(&self) -> f32 {
        let count = self.text.trim_end().chars().count();
        self.geometry
            .as_ref()
            .and_then(|geometry| geometry.right_edges.get(count.checked_sub(1)?))
            .copied()
            .filter(|edge| edge.is_finite() && *edge >= self.x)
            .unwrap_or_else(|| self.x + count as f32 * self.character_width())
    }
}

#[derive(Clone, Debug)]
pub(super) struct TextGeometry {
    pub(super) baseline: f32,
    pub(super) font_size: f32,
    pub(super) below_baseline: f32,
    pub(super) centers: Vec<f32>,
    pub(super) right_edges: Vec<f32>,
}

#[derive(Clone, Debug)]
pub(super) struct LineFragment {
    pub(super) y: f32,
    pub(super) min_x: f32,
    pub(super) style: TextStyle,
    pub(super) text: String,
    pub(super) style_ranges: Vec<TextStyleRange>,
}

impl LineFragment {
    pub(super) fn replace_text(&mut self, text: String) {
        if text != self.text {
            self.style_ranges = self.ranges_for(&text);
            self.text = text;
        }
    }

    fn ranges_for(&self, text: &str) -> Vec<TextStyleRange> {
        if self.style_ranges.is_empty() {
            return Vec::new();
        }
        if let Some(byte) = self.text.find(text) {
            let start = self.text[..byte].chars().count();
            let len = text.chars().count();
            return self
                .style_ranges
                .iter()
                .filter_map(|range| range.clipped(start..start + len, 0))
                .collect();
        }
        // Classification can normalize case and rewrite punctuation in the prefix.
        let equal = |(a, b): &(char, char)| a.eq_ignore_ascii_case(b);
        let prefix = self
            .text
            .chars()
            .zip(text.chars())
            .take_while(equal)
            .count();
        let old_len = self.text.chars().count();
        let new_len = text.chars().count();
        let suffix = self
            .text
            .chars()
            .rev()
            .zip(text.chars().rev())
            .take(old_len.min(new_len) - prefix)
            .take_while(equal)
            .count();
        let mut ranges = self.style_ranges.clone();
        TextStyleRange::replace(
            &mut ranges,
            prefix,
            old_len - suffix,
            new_len - prefix - suffix,
        );
        ranges
    }

    pub(super) fn apply_to(&self, paragraph: &mut Paragraph) {
        paragraph.style = self.style;
        paragraph.style_override = true;
        paragraph.style_ranges = self.ranges_for(&paragraph.text);
        // A classified substring can be uniformly styled even when its source row is mixed.
        if let [range] = paragraph.style_ranges.as_slice()
            && range.start == 0
            && range.end == paragraph.text.chars().count()
        {
            paragraph.style = range.style;
            paragraph.style_ranges.clear();
        }
    }

    pub(super) fn append_to(&self, paragraph: &mut Paragraph, text: &str) {
        let end = paragraph.text.chars().count();
        let ranges = self.ranges_for(text);
        // A compound can wrap immediately after its hyphen. Keep the printed hyphen
        // and close the gap when the next row starts with a lowercase word fragment.
        let split_compound = paragraph
            .text
            .strip_suffix('-')
            .and_then(|before| before.chars().next_back())
            .is_some_and(char::is_alphanumeric)
            && text.starts_with(char::is_lowercase);
        let start = if split_compound {
            end
        } else {
            let previous = end
                .checked_sub(1)
                .and_then(|offset| TextStyleRange::at(&paragraph.style_ranges, offset))
                .unwrap_or(paragraph.style);
            let next = TextStyleRange::at(&ranges, 0).unwrap_or(self.style);
            paragraph.append_style_ranges(end, 1, previous.intersection(next), &[]);
            paragraph.text.push(' ');
            end + 1
        };
        paragraph.append_style_ranges(start, text.chars().count(), self.style, &ranges);
        paragraph.text.push_str(text);
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct FontInfo {
    pub(super) cmap_id: Option<u32>,
    pub(super) encoding: Option<SimpleEncoding>,
    pub(super) differences: BTreeMap<u8, String>,
    pub(super) is_bold: bool,
    pub(super) is_italic: bool,
    pub(super) ocr_text_layer: bool,
    pub(super) average_char_width_em: f32,
    pub(super) glyph_widths_em: BTreeMap<u32, f32>,
    pub(super) width_ranges_em: Vec<(Range<u32>, f32)>,
    pub(super) identity_encoding: bool,
}

impl FontInfo {
    pub(super) fn glyph_width(&self, code: u32) -> f32 {
        self.glyph_widths_em
            .get(&code)
            .copied()
            .or_else(|| {
                self.width_ranges_em
                    .iter()
                    .find_map(|(range, width)| range.contains(&code).then_some(*width))
            })
            .unwrap_or_else(|| {
                if self.average_char_width_em > 0.0 && self.average_char_width_em.is_finite() {
                    self.average_char_width_em
                } else {
                    0.52
                }
            })
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) enum SimpleEncoding {
    MacRoman,
    WinAnsi,
}

#[derive(Clone, Debug)]
pub(super) enum ClassifiedLine {
    SceneHeading {
        scene_num: Option<String>,
        heading: String,
        omitted: bool,
    },
    Shot(String),
    Transition(String),
    Centered(String),
    Character {
        name: String,
        extension: Option<String>,
    },
    Parenthetical(String),
    Dialogue(String),
    Action(String),
}

#[cfg(test)]
mod tests {
    use super::*;
    use scrupulous_studio_doc::Element;

    #[test]
    fn wrapped_compounds_keep_the_hyphen_and_character_style_offsets() {
        let style = TextStyle {
            italic: true,
            ..TextStyle::default()
        };
        for (before, after, expected, style_start) in [
            ("a 14-", "year-old", "a 14-year-old", 5),
            ("decent-", "looking", "decent-looking", 7),
            ("voicemail -", "and", "voicemail - and", 12),
            ("Just-", "If", "Just- If", 6),
            ("Why?-", "for", "Why?- for", 6),
            ("Wait--", "no", "Wait-- no", 7),
        ] {
            let line = LineFragment {
                y: 0.0,
                min_x: 0.0,
                style,
                text: after.to_owned(),
                style_ranges: Vec::new(),
            };
            let mut paragraph = Paragraph::new(1, Element::Dialogue, before);
            line.append_to(&mut paragraph, after);
            assert_eq!(paragraph.text, expected);
            assert_eq!(paragraph.style_ranges[0].start, style_start);
            assert_eq!(paragraph.style_ranges[0].end, expected.chars().count());
            assert_eq!(paragraph.style_ranges[0].style, style);
        }
    }
}
