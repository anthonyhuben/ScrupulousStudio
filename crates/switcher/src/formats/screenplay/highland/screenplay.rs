//! Bind Highland's native screenplay lines to editable paragraphs and a UTF-16 cursor.
use super::TextKind;
use crate::{Document, Result, fountain, markdown};
use scrupulous_studio_doc::{Id, SavedCursorPosition, emphasis};
use std::{collections::HashMap, ops::Range};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SourceSyntax {
    Fountain,
    ScreenplayMarkdown,
    Markdown,
}

impl SourceSyntax {
    pub fn label(self) -> &'static str {
        match self {
            Self::Fountain => "fountain",
            Self::ScreenplayMarkdown => "screenplay_markdown",
            Self::Markdown => "markdown",
        }
    }
}

pub(super) fn syntax(source: &str, kind: TextKind) -> SourceSyntax {
    match kind {
        TextKind::Markdown if is_screenplay_markdown(source) => SourceSyntax::ScreenplayMarkdown,
        TextKind::Markdown => SourceSyntax::Markdown,
        TextKind::Fountain | TextKind::Plain => SourceSyntax::Fountain,
    }
}

fn is_screenplay_markdown(source: &str) -> bool {
    let mut scenes = 0;
    let mut speeches = 0;
    let mut at_boundary = true;
    let mut previous_cue = false;
    for line in source.trim_start_matches('\u{feff}').lines().map(str::trim) {
        // Explicit Markdown blocks need the Markdown adapter's links, quotes, and layout.
        if line.starts_with(['>', '|'])
            || line.starts_with("```")
            || line.starts_with("~~~")
            || line == "---"
            || line.starts_with("- ")
            || line.starts_with("+ ")
            || line.starts_with("* ")
        {
            return false;
        }
        if line.is_empty() {
            at_boundary = true;
            previous_cue = false;
            continue;
        }
        let scene = fountain::scene(fountain::plain_text(line).trim());
        if scene && at_boundary {
            scenes += 1;
        }
        if previous_cue && !scene && !fountain::cue(line) {
            speeches += 1;
        }
        let name = line.trim_end_matches('^').trim_end();
        previous_cue = at_boundary
            && !scene
            && !name.ends_with(':')
            && name.len() <= 96
            && fountain::cue(name);
        at_boundary = false;
    }
    scenes >= 2 && speeches >= 1 || scenes >= 1 && speeches >= 2
}

pub(super) struct Screenplay {
    pub document: Document,
    spans: Vec<fountain::HighlandTextSpan>,
}

impl Screenplay {
    pub fn read(source: &str, kind: TextKind) -> Result<Self> {
        let (document, mut spans) = match syntax(source, kind) {
            SourceSyntax::Markdown if source.trim().is_empty() => (Document::default(), Vec::new()),
            SourceSyntax::Markdown => (markdown::read_highland(source)?, Vec::new()),
            SourceSyntax::ScreenplayMarkdown | SourceSyntax::Fountain => {
                fountain::read_highland_located(source)?
            }
        };
        // A CRLF occupies one byte in the parser's LF-normalized source.
        let mut adjustments = Vec::new();
        let mut removed = 0;
        for (index, bytes) in source.as_bytes().windows(2).enumerate() {
            if bytes == b"\r\n" {
                adjustments.push(index + 1 - removed);
                removed += 1;
            }
        }
        let leading_bom = source.len() - source.trim_start_matches('\u{feff}').len();
        let to_source = |offset| {
            let index = adjustments.partition_point(|start| *start <= offset + leading_bom);
            offset + leading_bom + index
        };
        for span in &mut spans {
            span.source = to_source(span.source.start)..to_source(span.source.end);
        }
        Ok(Self { document, spans })
    }

    pub fn recover_cursor(&mut self, source: &str, position: Option<usize>) {
        self.document.saved_cursor_position = position.and_then(|position| {
            let byte = utf16_to_byte(source, position)?;
            if byte == source.len() {
                let paragraph = self.document.paragraphs.last()?;
                return Some(SavedCursorPosition {
                    paragraph: paragraph.id,
                    offset: paragraph.text.chars().count(),
                });
            }
            let span = self.spans.iter().find(|span| span.source.end >= byte)?;
            let relative = byte.saturating_sub(span.source.start);
            let paragraph = self.document.paragraph(span.paragraph)?;
            Some(SavedCursorPosition {
                paragraph: span.paragraph,
                offset: paragraph
                    .text
                    .get(..span.offset + relative)?
                    .chars()
                    .count(),
            })
        });
        emphasis::mark_imported_document(&mut self.document);
    }

    pub fn source_cursor(&self, data: &Document, source: &str) -> Option<usize> {
        let cursor = data.saved_cursor_position?;
        let index = data.index(cursor.paragraph)?;
        let text = &data.paragraphs.get(index)?.text;
        let native = self.document.paragraphs.get(index)?;
        if native.text != *text {
            return None;
        }
        let offset = if cursor.offset == text.chars().count() {
            if index + 1 == data.paragraphs.len() && source.trim_end().ends_with(text) {
                return Some(source.encode_utf16().count());
            }
            text.len()
        } else {
            text.char_indices().nth(cursor.offset)?.0
        };
        let span = self.spans.iter().find(|span| {
            span.paragraph == native.id
                && (span.offset..=span.offset + span.source.len()).contains(&offset)
                && source.get(span.source.clone())
                    == text.get(span.offset..span.offset + span.source.len())
        })?;
        let byte = span.source.start + offset - span.offset;
        source
            .get(..byte)
            .map(|prefix| prefix.encode_utf16().count())
    }

    /// Patches whole source lines only when they map exactly to the edited paragraph.
    /// The caller validates the reconstructed screenplay before retaining the native dialect.
    pub fn patch_text(&self, source: &str, draft: &Document) -> Option<String> {
        let baseline = &self.document;
        if draft.paragraphs.len() != baseline.paragraphs.len() {
            return None;
        }
        let full_lines: HashMap<Id, &Range<usize>> = self
            .spans
            .iter()
            .filter(|span| span.offset == 0)
            .map(|span| (span.paragraph, &span.source))
            .collect();
        let mut edits = Vec::new();
        for (before, after) in baseline.paragraphs.iter().zip(&draft.paragraphs) {
            if before.id != after.id || before.kind != after.kind {
                return None;
            }
            if before.text == after.text {
                continue;
            }
            if after.text.contains(['\n', '\r']) || after.text.trim().is_empty() {
                return None;
            }
            let range = *full_lines.get(&before.id)?;
            if source.get(range.clone())? != before.text {
                return None;
            }
            edits.push((range, after.text.as_str()));
        }
        if edits.is_empty() {
            return None;
        }
        let mut output = String::with_capacity(source.len());
        let mut start = 0;
        for (range, replacement) in edits {
            output.push_str(source.get(start..range.start)?);
            output.push_str(replacement);
            start = range.end;
        }
        output.push_str(source.get(start..)?);
        Some(output)
    }
}

fn utf16_to_byte(source: &str, offset: usize) -> Option<usize> {
    let mut units = 0;
    for (byte, c) in source.char_indices() {
        if offset < units + c.len_utf16() {
            return Some(byte);
        }
        units += c.len_utf16();
    }
    (units == offset).then_some(source.len())
}
