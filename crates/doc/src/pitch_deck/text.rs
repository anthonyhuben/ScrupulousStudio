use crate::{Id, TextStyle};
use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PitchDeckTextField {
    Title,
    Body,
    Object(Id),
}

/// A styled span, measured in Unicode scalar values. Uncovered text uses the default style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PitchDeckTextRun {
    pub start: usize,
    pub end: usize,
    pub style: TextStyle,
}

impl PitchDeckTextRun {
    pub fn style_at(runs: &[Self], index: usize) -> TextStyle {
        runs.get(runs.partition_point(|run| run.end <= index))
            .filter(|run| run.start <= index)
            .map_or_else(TextStyle::default, |run| run.style)
    }

    pub fn push(runs: &mut Vec<Self>, start: usize, end: usize, style: TextStyle) {
        if start >= end || style == TextStyle::default() {
            return;
        }
        if let Some(last) = runs.last_mut()
            && last.end == start
            && last.style == style
        {
            last.end = end;
        } else {
            runs.push(Self { start, end, style });
        }
    }

    /// Rebase spans after replacing a character range. The caller supplies the inserted style.
    pub fn replace(runs: &mut Vec<Self>, range: Range<usize>, inserted: usize, style: TextStyle) {
        if runs.is_empty() && style == TextStyle::default() {
            return;
        }
        let old = std::mem::take(runs);
        for run in old.iter().take_while(|run| run.start < range.start) {
            Self::push(runs, run.start, run.end.min(range.start), run.style);
        }
        let next = range.start + inserted;
        Self::push(runs, range.start, next, style);
        for run in old.iter().skip_while(|run| run.end <= range.end) {
            Self::push(
                runs,
                next + (run.start.max(range.end) - range.end),
                next + (run.end - range.end),
                run.style,
            );
        }
    }

    // The original SetText command supplies complete strings. Preserve styles on the
    // unchanged edges and inherit the style of the replaced text for the changed middle.
    pub(super) fn update(runs: &mut Vec<Self>, before: &str, after: &str) {
        if runs.is_empty() || before == after {
            return;
        }
        let prefix = before
            .chars()
            .zip(after.chars())
            .take_while(|(a, b)| a == b)
            .count();
        let before_len = before.chars().count();
        let after_len = after.chars().count();
        let suffix = before
            .chars()
            .rev()
            .zip(after.chars().rev())
            .take(before_len.min(after_len) - prefix)
            .take_while(|(a, b)| a == b)
            .count();
        let end = before_len - suffix;
        let inherit_at = if prefix == end {
            prefix.saturating_sub(1)
        } else {
            prefix
        };
        let style = Self::style_at(runs, inherit_at);
        Self::replace(runs, prefix..end, after_len - suffix - prefix, style);
    }

    pub(super) fn valid(runs: &[Self], text: &str) -> bool {
        if runs.is_empty() {
            return true;
        }
        let len = text.chars().count();
        let mut end = 0;
        runs.iter().all(|run| {
            let valid = end <= run.start && run.start < run.end && run.end <= len;
            end = run.end;
            valid
        })
    }
}
