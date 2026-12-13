use scrupulous_studio_doc::{Paragraph, TextStyle, TextStyleRange};
use std::ops::Range;

/// Text captured by a rich-text reader before screenplay classification.
#[derive(Default)]
pub(crate) struct ImportedText {
    pub(crate) text: String,
    pub(crate) styles: Vec<TextStyleRange>,
}

impl ImportedText {
    pub(crate) fn push(&mut self, text: &str, style: TextStyle) {
        let start = self.styles.last().map_or(0, |range| range.end);
        TextStyleRange::push(&mut self.styles, start, start + text.chars().count(), style);
        self.text.push_str(text);
    }

    pub(crate) fn style_ranges(&self, bytes: Range<usize>) -> Vec<TextStyleRange> {
        let start = self.text[..bytes.start].chars().count();
        let end = start + self.text[bytes].chars().count();
        self.styles
            .iter()
            .filter_map(|range| range.clipped(start..end, 0))
            .collect()
    }

    pub(crate) fn append(&mut self, text: &str, ranges: &[TextStyleRange]) {
        if ranges.is_empty() {
            self.push(text, TextStyle::default());
            return;
        }
        let offset = self.styles.last().map_or(0, |range| range.end);
        for range in ranges {
            TextStyleRange::push(
                &mut self.styles,
                offset + range.start,
                offset + range.end,
                range.style,
            );
        }
        self.text.push_str(text);
    }
}

/// Keeps an element's default emphasis and records differences between its imported runs.
pub(crate) fn set_styles(paragraph: &mut Paragraph, mut ranges: Vec<TextStyleRange>) {
    let inferred = paragraph.style;
    for range in &mut ranges {
        range.style.bold |= inferred.bold;
    }
    let base = ranges
        .iter()
        .map(|range| range.style)
        .reduce(TextStyle::intersection)
        .unwrap_or(inferred);
    ranges.retain(|range| range.style != base);
    paragraph.style = base;
    paragraph.style_override = base != inferred || !ranges.is_empty();
    paragraph.style_ranges = ranges;
}
