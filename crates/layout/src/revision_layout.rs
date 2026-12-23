//! Revision metadata and display runs, resolved at annotation boundaries.
use super::{DisplayMap, Layout, Line, LineRun, display_map};
use scrupulous_studio_doc::{Document, Id, Paragraph, RevisionDisplay, TextStyle, emphasis};
use std::collections::HashMap;

#[cfg(test)]
#[path = "revision_layout_tests.rs"]
mod tests;

struct RevisionText<'a> {
    display: DisplayMap<'a>,
    byte_offsets: Option<Vec<usize>>,
    len: usize,
}

impl<'a> RevisionText<'a> {
    fn new(doc: &Document, paragraph: &'a Paragraph) -> Self {
        let display = display_map(doc, paragraph);
        let byte_offsets = (!display.text.is_ascii()).then(|| {
            display
                .text
                .char_indices()
                .map(|(byte, _)| byte)
                .chain(std::iter::once(display.text.len()))
                .collect::<Vec<_>>()
        });
        let len = byte_offsets
            .as_ref()
            .map_or(display.text.len(), |offsets| offsets.len() - 1);
        Self {
            display,
            byte_offsets,
            len,
        }
    }

    fn byte_at(&self, character: usize) -> usize {
        self.byte_offsets.as_ref().map_or_else(
            || character.min(self.display.text.len()),
            |offsets| {
                offsets
                    .get(character)
                    .copied()
                    .unwrap_or(self.display.text.len())
            },
        )
    }

    fn display_at(&self, source: usize) -> usize {
        self.display
            .map
            .as_ref()
            .map_or(source.min(self.len), |map| {
                map.partition_point(|offset| *offset < source)
            })
    }

    fn runs(
        &self,
        paragraph: &Paragraph,
        line: &Line,
        visible: impl Fn(Id) -> bool,
    ) -> Vec<LineRun> {
        let from_byte = self.byte_at(self.display_at(line.source_start));
        let found_byte = self.display.text[from_byte..]
            .find(&line.text)
            .map_or(from_byte, |offset| from_byte + offset);
        let first = self.byte_offsets.as_ref().map_or(found_byte, |offsets| {
            offsets.partition_point(|byte| *byte < found_byte)
        });
        let line_offsets = (!line.text.is_ascii()).then(|| {
            line.text
                .char_indices()
                .map(|(byte, _)| byte)
                .chain(std::iter::once(line.text.len()))
                .collect::<Vec<_>>()
        });
        let len = line_offsets
            .as_ref()
            .map_or(line.text.len(), |offsets| offsets.len() - 1);
        let line_byte = |character: usize| {
            line_offsets
                .as_ref()
                .map_or(character, |offsets| offsets[character])
        };
        let end = first + len;
        let mut at = first;
        let mut runs: Vec<LineRun> = Vec::new();
        while at < end {
            // Match the source fallback used by the original glyph-by-glyph renderer.
            let source = if at >= self.len {
                line.source_start
            } else {
                self.display.map.as_ref().map_or(at, |map| map[at])
            };
            let range = paragraph.revision_ranges.get(
                paragraph
                    .revision_ranges
                    .partition_point(|range| range.end <= source),
            );
            let (revision, boundary) = match range {
                Some(range) if range.start <= source => (Some(range.revision), range.end),
                Some(range) => (paragraph.revision, range.start),
                None => (paragraph.revision, usize::MAX),
            };
            let style_range = paragraph.style_ranges.get(
                paragraph
                    .style_ranges
                    .partition_point(|range| range.end <= source),
            );
            let (style, style_boundary) = match style_range {
                Some(range) if range.start <= source => (Some(range.style), range.end),
                Some(range) => (None, range.start),
                None => (None, usize::MAX),
            };
            let boundary = boundary.min(style_boundary);
            let mut next = if at >= self.len {
                end
            } else {
                self.display_at(boundary).max(at + 1).min(end)
            };
            let mut style = style;
            if let Some(styles) = &self.display.styles
                && let Some(&markup) = styles.get(at)
            {
                for (offset, style) in styles
                    .iter()
                    .enumerate()
                    .take(next.min(styles.len()))
                    .skip(at + 1)
                {
                    if *style != markup {
                        next = offset;
                        break;
                    }
                }
                if markup != TextStyle::default() {
                    style = Some(emphasis::combine(style.unwrap_or(line.style), markup));
                }
            }
            let revision = revision.filter(|id| visible(*id));
            let text = &line.text[line_byte(at - first)..line_byte(next - first)];
            if let Some(run) = runs
                .last_mut()
                .filter(|run| run.revision == revision && run.style == style)
            {
                run.text.push_str(text);
            } else {
                runs.push(LineRun {
                    text: text.to_owned(),
                    style,
                    revision,
                });
            }
            at = next;
        }
        runs
    }
}

pub(super) fn finish_revisions(doc: &Document, layout: &mut Layout) {
    let has_revisions = !doc.revisions.is_empty();
    if !has_revisions
        && doc
            .paragraphs
            .iter()
            .all(|p| p.style_ranges.is_empty() && !emphasis::may_contain(&p.text))
    {
        return;
    }
    let paragraphs: HashMap<_, _> = doc
        .paragraphs
        .iter()
        .map(|p| (p.id, (p, p.text.chars().count())))
        .collect();
    let ranks: HashMap<_, _> = doc
        .revisions
        .iter()
        .enumerate()
        .map(|(index, revision)| (revision.id, index))
        .collect();
    let rank = |id| ranks.get(&id).copied();
    let active = doc.active_revision.and_then(rank);
    let full = doc
        .revisions
        .iter()
        .enumerate()
        .filter(|(index, revision)| {
            revision.full_draft && active.is_none_or(|active| *index <= active)
        })
        .map(|(_, revision)| revision.id)
        .next_back();
    let since_full = doc
        .revisions
        .iter()
        .rposition(|revision| revision.full_draft)
        .unwrap_or(0);
    let mut displays = HashMap::new();
    for page in &mut layout.pages {
        let mut highest = full;
        for line in page.lines.iter_mut().filter(|line| !line.generated) {
            if has_revisions && let Some(&(paragraph, len)) = paragraphs.get(&line.paragraph) {
                line.revisions =
                    doc.revision_at_with_len(paragraph, line.source_start, line.source_end, len);
                for &id in &line.revisions {
                    if highest.is_none_or(|old| rank(id) > rank(old)) {
                        highest = Some(id);
                    }
                }
            }
        }
        page.revision = highest;
        let visible = |id| match doc.revision_settings.display {
            RevisionDisplay::None => false,
            RevisionDisplay::Active => doc.active_revision == Some(id),
            RevisionDisplay::All => true,
            RevisionDisplay::Collated => highest == Some(id),
            RevisionDisplay::SinceFullDraft => rank(id).is_some_and(|index| index >= since_full),
        };
        for line in &mut page.lines {
            line.revisions.retain(|id| visible(*id));
            line.revision = line.revisions.iter().copied().max_by_key(|id| rank(*id));
            let Some(&(paragraph, _)) = paragraphs.get(&line.paragraph).filter(|_| !line.generated)
            else {
                if has_revisions {
                    line.runs = vec![LineRun {
                        text: line.text.clone(),
                        style: None,
                        revision: None,
                    }];
                }
                continue;
            };
            if line.text.is_empty() {
                continue;
            }
            if paragraph.style_ranges.is_empty()
                && !emphasis::may_contain(&paragraph.text)
                && (!has_revisions
                    || paragraph.revision_ranges.is_empty()
                    || doc.revision_settings.display == RevisionDisplay::None)
            {
                if has_revisions {
                    line.runs = vec![LineRun {
                        text: line.text.clone(),
                        style: None,
                        revision: paragraph.revision.filter(|id| visible(*id)),
                    }];
                }
                continue;
            }
            let display = displays
                .entry(paragraph.id)
                .or_insert_with(|| RevisionText::new(doc, paragraph));
            line.runs = display.runs(paragraph, line, visible);
        }
    }
}
