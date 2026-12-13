//! Clipboard helpers retain literal punctuation and escaped emphasis characters.
use scrupulous_studio_doc::{TextStyle, emphasis::pairs};
use std::ops::Range;

pub(crate) fn selected_plain_text(text: &str, start: usize, end: usize) -> String {
    let pairs = pairs(text);
    let mut result = String::new();
    let mut chars = text.char_indices().enumerate().peekable();
    while let Some((offset, (byte, ch))) = chars.next() {
        if ch == '\\'
            && chars
                .peek()
                .is_some_and(|(_, (_, ch))| matches!(ch, '*' | '_' | '~' | '+' | '\\'))
        {
            if let Some((offset, (_, escaped))) = chars.next()
                && (start..end).contains(&offset)
            {
                result.push(escaped);
            }
        } else if (start..end).contains(&offset)
            && !pairs
                .iter()
                .any(|pair| pair.open.contains(&byte) || pair.close.contains(&byte))
        {
            result.push(ch);
        }
    }
    result
}

fn style_enabled(style: TextStyle, marker: &str) -> bool {
    match marker {
        "**" => style.bold,
        "*" => style.italic,
        "_" => style.underline,
        "~~" => style.strikethrough,
        "+" => style.highlight,
        _ => false,
    }
}

fn set_style(style: &mut TextStyle, marker: &str, enabled: bool) {
    match marker {
        "**" => style.bold = enabled,
        "*" => style.italic = enabled,
        "_" => style.underline = enabled,
        "~~" => style.strikethrough = enabled,
        "+" => style.highlight = enabled,
        _ => {}
    }
}

fn style_marker(style: TextStyle) -> String {
    format!(
        "{}{}{}{}{}",
        if style.underline { "_" } else { "" },
        if style.bold { "**" } else { "" },
        if style.italic { "*" } else { "" },
        if style.strikethrough { "~~" } else { "" },
        if style.highlight { "+" } else { "" }
    )
}

fn without_ranges(text: &str, mut ranges: Vec<Range<usize>>) -> String {
    ranges.sort_by_key(|range| range.start);
    let mut result = String::new();
    let mut from = 0;
    for range in ranges {
        result.push_str(&text[from..range.start]);
        from = range.end;
    }
    result.push_str(&text[from..]);
    result
}

/// Preserve open styles at the insertion point and consume closing markers at its end.
pub(crate) fn insertion_context(
    text: &str,
    start: usize,
    end: usize,
) -> (TextStyle, TextStyle, usize) {
    let pairs = pairs(text);
    let byte = |offset| {
        text.char_indices()
            .nth(offset)
            .map_or(text.len(), |(at, _)| at)
    };
    let (start, original_end) = (byte(start), byte(end));
    let mut end = original_end;
    loop {
        end = text.len()
            - text[end..]
                .trim_start_matches(|ch: char| ch.is_whitespace() && !matches!(ch, '\n' | '\r'))
                .len();
        let Some(pair) = pairs.iter().find(|pair| pair.close.start == end) else {
            break;
        };
        end = pair.close.end;
    }
    let style_at = |at| {
        let mut style = TextStyle::default();
        for pair in &pairs {
            if pair.open.end <= at && at <= pair.close.start {
                set_style(&mut style, pair.marker(text), true);
            }
        }
        style
    };
    (
        style_at(start),
        style_at(end),
        text[original_end..end].chars().count(),
    )
}

/// Join pasted emphasis with the surrounding spans without duplicate delimiters.
pub(crate) fn join_styles(
    text: &str,
    before: TextStyle,
    after: TextStyle,
) -> (String, String, String) {
    let mut remove = Vec::new();
    for pair in pairs(text) {
        if style_enabled(before, pair.marker(text)) {
            remove.extend([pair.open, pair.close]);
        }
    }
    let text = without_ranges(text, remove);
    let closing = TextStyle {
        bold: before.bold && !after.bold,
        italic: before.italic && !after.italic,
        underline: before.underline && !after.underline,
        strikethrough: before.strikethrough && !after.strikethrough,
        highlight: before.highlight && !after.highlight,
    };
    let mut opening = TextStyle {
        bold: after.bold && !before.bold,
        italic: after.italic && !before.italic,
        underline: after.underline && !before.underline,
        strikethrough: after.strikethrough && !before.strikethrough,
        highlight: before.highlight && !after.highlight,
    };
    let mut tail_pairs = pairs(&text);
    tail_pairs.sort_by_key(|pair| std::cmp::Reverse(pair.close.start));
    let mut boundary = text.len();
    let mut remove = Vec::new();
    for pair in tail_pairs {
        if pair.close.end != boundary {
            break;
        }
        boundary = pair.close.start;
        let marker = pair.marker(&text);
        if style_enabled(opening, marker) {
            remove.push(pair.close);
            set_style(&mut opening, marker, false);
        }
    }
    (
        without_ranges(&text, remove),
        style_marker(closing).chars().rev().collect(),
        style_marker(opening),
    )
}

/// Apply whole-element styles without nesting duplicate Markdown delimiters.
pub(super) fn styled_text(text: &str, style: TextStyle) -> String {
    let mut replacements = Vec::new();
    for pair in pairs(text) {
        if style_enabled(style, pair.marker(text)) {
            replacements.extend([pair.open, pair.close]);
        }
    }
    let inner = without_ranges(text, replacements);
    let marker = style_marker(style);
    let close: String = marker.chars().rev().collect();
    format!("{marker}{inner}{close}")
}

/// Slice by Unicode scalar offsets, closing emphasis that extends beyond the selection.
pub fn selected_text(text: &str, start: usize, end: usize) -> String {
    let byte = |offset| {
        text.char_indices()
            .nth(offset)
            .map_or(text.len(), |(i, _)| i)
    };
    let (original_start, original_end) = (byte(start), byte(end));
    if original_start >= original_end {
        return String::new();
    }
    let visible = selected_plain_text(text, start, end);
    if visible.chars().all(char::is_whitespace) {
        return visible;
    }
    let (mut start, mut end) = (original_start, original_end);
    let selected = &text[start..end];
    start += selected.len() - selected.trim_start().len();
    end -= selected.len() - selected.trim_end().len();
    if start >= end {
        return selected.to_owned();
    }
    let mut pairs = pairs(text);
    pairs.sort_by_key(|pair| pair.open.start);
    let mut out = String::new();
    out.push_str(&text[original_start..start]);
    for pair in &pairs {
        if pair.open.end <= start && start < pair.close.start {
            out.push_str(&text[pair.open.clone()]);
        }
    }
    out.push_str(&text[start..end]);
    for pair in pairs.iter().rev() {
        if pair.open.end < end && end <= pair.close.start {
            out.push_str(&text[pair.close.clone()]);
        }
    }
    out.push_str(&text[end..original_end]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use scrupulous_studio_doc::emphasis::plain_text;
    #[test]
    fn plain_copy_keeps_literals_and_strips_only_paired_styles() {
        assert_eq!(
            plain_text("***Café*** _yes_ ~~no~~ **bold *inside* text**"),
            "Café yes no bold inside text"
        );
        assert_eq!(
            plain_text(r"\*literal\* snake_case_name 2 * 3 * 4 **unfinished"),
            "*literal* snake_case_name 2 * 3 * 4 **unfinished"
        );
        assert_eq!(plain_text("*one\ntwo*"), "*one\ntwo*");
        assert_eq!(plain_text("**bold *italics***"), "bold italics");
        let styled = styled_text(
            "A **bold** and *italic* word",
            TextStyle {
                bold: true,
                italic: true,
                underline: true,
                ..Default::default()
            },
        );
        assert_eq!(styled, "_***A bold and italic word***_");
        assert_eq!(plain_text(&styled), "A bold and italic word");
    }
    #[test]
    fn partial_selection_keeps_surrounding_emphasis_and_unicode() {
        let text = "A **Café _noir_** today";
        assert_eq!(selected_text(text, 4, 8), "**Café**");
        assert_eq!(selected_text(text, 10, 14), "**_noir_**");
        assert_eq!(selected_text(text, 4, 9), "**Café** ");
        assert_eq!(selected_text(text, 8, 9), " ");
        assert_eq!(selected_text("**word**", 0, 2), "");
        assert_eq!(selected_text("**word**", 6, 8), "");
    }
}
