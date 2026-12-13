//! Shared syntax used by Markdown, full Fountain, and their print layout.
use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MarkupPreferences {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub highlight: bool,
    pub strikethrough: bool,
    pub links: bool,
    pub term_lists: bool,
    pub includes: bool,
    pub table_of_contents: bool,
    pub running_text: bool,
}

impl Default for MarkupPreferences {
    fn default() -> Self {
        Self {
            bold: true,
            italic: true,
            underline: true,
            highlight: true,
            strikethrough: true,
            links: true,
            term_lists: true,
            includes: true,
            table_of_contents: true,
            running_text: true,
        }
    }
}

impl MarkupPreferences {
    pub fn allows_marker(self, marker: &str) -> bool {
        match marker {
            "**" => self.bold,
            "*" => self.italic,
            "_" => self.underline,
            "+" => self.highlight,
            "~~" => self.strikethrough,
            _ => true,
        }
    }
}

pub fn directive(text: &str) -> Option<(&str, &str)> {
    let inner = text.trim().strip_prefix("{{")?.strip_suffix("}}")?;
    let (name, value) = inner.split_once(':').unwrap_or((inner, ""));
    Some((name.trim(), value.trim()))
}

pub fn is_print_directive(text: &str) -> bool {
    directive(text).is_some_and(|(name, _)| {
        ["HEADER", "FOOTER", "PAGENUMBER", "INCLUDE", "TOC"]
            .iter()
            .any(|keyword| name.eq_ignore_ascii_case(keyword))
    })
}

pub fn heading(text: &str) -> Option<(u8, &str)> {
    let text = text.trim();
    let depth = text.bytes().take_while(|&byte| byte == b'#').count();
    if !(1..=6).contains(&depth) || !text[depth..].starts_with(char::is_whitespace) {
        return None;
    }
    let title = text[depth..].trim();
    let without_close = title.trim_end_matches('#');
    let title = if without_close.ends_with(char::is_whitespace) {
        without_close.trim_end()
    } else {
        title
    };
    Some((depth as u8, title))
}

/// Byte range of the separator in a plain term-list row.
pub fn term_separator(text: &str) -> Option<Range<usize>> {
    let (key, value) = text.split_once(" :: ")?;
    if key.trim().is_empty()
        || value.trim().is_empty()
        || text.starts_with('|')
        || text.contains('\n')
    {
        return None;
    }
    Some(key.len() + 1..key.len() + 3)
}

pub fn escaped(text: &str, at: usize) -> bool {
    text.as_bytes()[..at]
        .iter()
        .rev()
        .take_while(|&&b| b == b'\\')
        .count()
        % 2
        != 0
}

pub struct Link {
    pub label: Range<usize>,
    pub destination: Range<usize>,
}

/// Find inline links on one line, keeping the source ranges for editor and PDF layout.
pub fn links(text: &str) -> Vec<Link> {
    let mut result = Vec::new();
    let mut open = None;
    let mut cursor = 0;
    for (at, ch) in text.char_indices() {
        if at < cursor || !matches!(ch, '[' | ']' | '\n' | '\r') || escaped(text, at) {
            continue;
        }
        match ch {
            '[' => open = Some(at),
            '\n' | '\r' => open = None,
            ']' => {
                let Some(start) = open.take() else { continue };
                let Some(rest) = text[at + 1..].strip_prefix('(') else {
                    continue;
                };
                let mut depth = 1;
                for (offset, ch) in rest.char_indices() {
                    let end = at + 2 + offset;
                    if escaped(text, end) {
                        continue;
                    }
                    match ch {
                        '(' => depth += 1,
                        ')' => depth -= 1,
                        '\n' | '\r' => break,
                        _ => {}
                    }
                    if depth == 0 {
                        let destination = at + 2..end;
                        if start + 1 < at && !text[destination.clone()].trim().is_empty() {
                            result.push(Link {
                                label: start + 1..at,
                                destination,
                            });
                            cursor = end + 1;
                        }
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    result
}
