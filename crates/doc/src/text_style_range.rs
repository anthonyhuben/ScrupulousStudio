use crate::{Paragraph, TextStyle};
use serde::{Deserialize, Serialize};
use std::ops::Range;

/// An explicit text style on a half-open range of Unicode scalar offsets.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextStyleRange {
    pub start: usize,
    pub end: usize,
    pub style: TextStyle,
}

impl TextStyleRange {
    pub fn at(ranges: &[Self], offset: usize) -> Option<TextStyle> {
        ranges
            .get(ranges.partition_point(|range| range.end <= offset))
            .filter(|range| range.start <= offset)
            .map(|range| range.style)
    }

    pub fn push(ranges: &mut Vec<Self>, start: usize, end: usize, style: TextStyle) {
        if start >= end {
            return;
        }
        if let Some(last) = ranges.last_mut()
            && last.end == start
            && last.style == style
        {
            last.end = end;
        } else {
            ranges.push(Self { start, end, style });
        }
    }

    pub fn clipped(self, source: Range<usize>, offset: usize) -> Option<Self> {
        let start = self.start.max(source.start);
        let end = self.end.min(source.end);
        (start < end).then(|| Self {
            start: start - source.start + offset,
            end: end - source.start + offset,
            style: self.style,
        })
    }

    pub fn replace(ranges: &mut Vec<Self>, start: usize, end: usize, inserted: usize) {
        if ranges.is_empty() {
            return;
        }
        let style = Self::at(ranges, start).or_else(|| {
            (start == end && start > 0)
                .then(|| Self::at(ranges, start - 1))
                .flatten()
        });
        let old = std::mem::take(ranges);
        for range in &old {
            Self::push(ranges, range.start, range.end.min(start), range.style);
        }
        if let Some(style) = style {
            Self::push(ranges, start, start + inserted, style);
        }
        for range in old.into_iter().filter(|range| range.end > end) {
            let offset = start + inserted;
            Self::push(
                ranges,
                offset + (range.start.max(end) - end),
                offset + (range.end - end),
                range.style,
            );
        }
    }
}

impl Paragraph {
    /// Appends the formatting for the next piece of text at the supplied offset.
    pub fn append_style_ranges(
        &mut self,
        offset: usize,
        len: usize,
        style: TextStyle,
        ranges: &[TextStyleRange],
    ) {
        let mut start = 0;
        for range in ranges {
            if style != self.style {
                TextStyleRange::push(
                    &mut self.style_ranges,
                    offset + start,
                    offset + range.start,
                    style,
                );
            }
            if range.style != self.style {
                TextStyleRange::push(
                    &mut self.style_ranges,
                    offset + range.start,
                    offset + range.end,
                    range.style,
                );
            }
            start = range.end;
        }
        if style != self.style {
            TextStyleRange::push(&mut self.style_ranges, offset + start, offset + len, style);
        }
    }
}
