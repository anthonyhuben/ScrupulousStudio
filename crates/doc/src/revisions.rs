//! Production revision annotations use Unicode scalar offsets, never byte offsets.
use crate::{Color, Document, Element, Error, Id, Paragraph, Revision, TextStyle};
use serde::{Deserialize, Serialize};

/// Controls the automatic page markers used for dialogue and continued scenes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MoreContinuesSettings {
    pub dialogue_more: bool,
    pub dialogue_more_text: String,
    pub dialogue_continued: bool,
    pub dialogue_continued_text: String,
    pub automatic_character_continued: bool,
    pub scene_bottom: bool,
    pub scene_bottom_text: String,
    pub scene_top: bool,
    pub scene_top_text: String,
    pub scene_number: bool,
    pub font_family: String,
}

impl Default for MoreContinuesSettings {
    fn default() -> Self {
        Self {
            dialogue_more: true,
            dialogue_more_text: "(MORE)".into(),
            dialogue_continued: true,
            dialogue_continued_text: "(CONT'D)".into(),
            automatic_character_continued: true,
            scene_bottom: false,
            scene_bottom_text: "(CONTINUED)".into(),
            scene_top: false,
            scene_top_text: "CONTINUED:".into(),
            scene_number: false,
            font_family: "Courier Prime".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevisionRange {
    pub start: usize,
    pub end: usize,
    pub revision: Id,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeletionMark {
    pub offset: usize,
    pub revision: Id,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RevisionDisplay {
    #[default]
    Active,
    All,
    Collated,
    SinceFullDraft,
    None,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RevisionSettings {
    pub enabled: bool,
    pub display: RevisionDisplay,
    pub show_page_colors: bool,
    pub mark_location: f32,
    pub pdf_page_colors: bool,
    pub revised_pages_only: bool,
}
impl Default for RevisionSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            display: RevisionDisplay::Active,
            show_page_colors: true,
            mark_location: 7.75,
            pdf_page_colors: false,
            revised_pages_only: false,
        }
    }
}
impl Default for Revision {
    fn default() -> Self {
        Self {
            id: 0,
            name: "Revision".into(),
            date: String::new(),
            color: Color(255, 255, 255),
            text_color: None,
            style: TextStyle::default(),
            mark: "*".into(),
            full_draft: false,
            native_id: None,
        }
    }
}
impl Revision {
    pub fn label(&self) -> String {
        if self.date.is_empty() {
            self.name.clone()
        } else {
            format!("{} - {}", self.name, self.date)
        }
    }
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum NumberScheme {
    #[default]
    Suffix,
    Prefix,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SceneNumberSettings {
    pub scheme: NumberScheme,
    pub show_left: bool,
    pub show_right: bool,
    pub left: f32,
    pub right: f32,
    pub start: u32,
    pub keep_existing: bool,
    pub from_current: bool,
    pub restart_each_act: bool,
}
impl Default for SceneNumberSettings {
    fn default() -> Self {
        Self {
            scheme: NumberScheme::Suffix,
            show_left: true,
            show_right: true,
            left: 0.75,
            right: 7.38,
            start: 1,
            keep_existing: true,
            from_current: false,
            restart_each_act: false,
        }
    }
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockedPage {
    pub paragraph: Id,
    pub offset: usize,
    pub label: String,
    pub level: u32,
}

impl Paragraph {
    pub fn revision_for_offset(&self, offset: usize) -> Option<Id> {
        let index = self.revision_ranges.partition_point(|r| r.end <= offset);
        self.revision_ranges
            .get(index)
            .filter(|r| r.start <= offset)
            .map(|r| r.revision)
            .or(self.revision)
    }
    pub fn migrate_revision(&mut self) {
        if let Some(id) = self.revision.take() {
            if self.revision_ranges.is_empty() && !self.text.is_empty() {
                self.revision_ranges.push(RevisionRange {
                    start: 0,
                    end: self.text.chars().count(),
                    revision: id,
                });
            }
            if self.text.is_empty() && self.deletion_marks.is_empty() {
                self.deletion_marks.push(DeletionMark {
                    offset: 0,
                    revision: id,
                });
            }
        }
    }
    pub fn mark_range(&mut self, start: usize, end: usize, revision: Option<Id>) {
        self.migrate_revision();
        let mut out = Vec::new();
        for r in self.revision_ranges.drain(..) {
            if r.end <= start || r.start >= end {
                out.push(r);
                continue;
            }
            if r.start < start {
                out.push(RevisionRange {
                    end: start,
                    ..r.clone()
                });
            }
            if r.end > end {
                out.push(RevisionRange { start: end, ..r });
            }
        }
        if let Some(revision) = revision {
            if start < end {
                out.push(RevisionRange {
                    start,
                    end,
                    revision,
                });
            } else {
                self.deletion_marks.push(DeletionMark {
                    offset: start,
                    revision,
                });
            }
        } else {
            self.deletion_marks
                .retain(|m| m.offset < start || m.offset > end);
        }
        out.sort_by_key(|r| r.start);
        let mut joined: Vec<RevisionRange> = Vec::new();
        for r in out {
            if let Some(last) = joined.last_mut()
                && last.end == r.start
                && last.revision == r.revision
            {
                last.end = r.end;
            } else {
                joined.push(r);
            }
        }
        self.revision_ranges = joined;
        self.deletion_marks.sort_by_key(|m| (m.offset, m.revision));
        self.deletion_marks.dedup();
        self.sync_alternate_dialogue();
    }
    pub fn edit_annotation(
        &mut self,
        start: usize,
        end: usize,
        inserted: usize,
        revision: Option<Id>,
    ) {
        self.migrate_revision();
        let mut ranges = Vec::new();
        for r in self.revision_ranges.drain(..) {
            if r.start < start {
                let stop = r.end.min(start);
                if r.start < stop {
                    ranges.push(RevisionRange {
                        end: stop,
                        ..r.clone()
                    });
                }
            }
            if r.end > end {
                ranges.push(RevisionRange {
                    start: r.start.max(end) - (end - start) + inserted,
                    end: r.end - (end - start) + inserted,
                    revision: r.revision,
                });
            }
        }
        self.revision_ranges = ranges;
        for m in &mut self.deletion_marks {
            m.offset = transform_offset(m.offset, start, end, inserted);
        }
        if let Some(revision) = revision {
            if inserted > 0 {
                self.revision_ranges.push(RevisionRange {
                    start,
                    end: start + inserted,
                    revision,
                });
            }
            if end > start {
                self.deletion_marks.push(DeletionMark {
                    offset: start,
                    revision,
                });
            }
        }
        self.revision_ranges.sort_by_key(|r| r.start);
        self.deletion_marks.sort_by_key(|m| (m.offset, m.revision));
        self.deletion_marks.dedup();
        self.sync_alternate_dialogue();
    }
}
pub fn transform_offset(offset: usize, start: usize, end: usize, inserted: usize) -> usize {
    if offset <= start {
        offset
    } else if offset < end {
        start
    } else {
        offset - (end - start) + inserted
    }
}
impl Document {
    pub fn recording_revision(&self) -> Option<Id> {
        self.active_revision
            .filter(|_| self.revision_settings.enabled)
    }
    pub fn migrate_production(&mut self, legacy: bool) {
        if legacy {
            self.revision_settings.enabled = self.active_revision.is_some();
        }
        for p in &mut self.paragraphs {
            p.migrate_revision();
        }
    }
    pub fn revision_index(&self, id: Id) -> Option<usize> {
        self.revisions.iter().position(|r| r.id == id)
    }
    pub fn visible_revision(&self, id: Id, page_revision: Option<Id>) -> bool {
        match self.revision_settings.display {
            RevisionDisplay::None => false,
            RevisionDisplay::Active => self.active_revision == Some(id),
            RevisionDisplay::All => true,
            RevisionDisplay::Collated => page_revision == Some(id),
            RevisionDisplay::SinceFullDraft => self.revision_index(id).is_some_and(|i| {
                i >= self
                    .revisions
                    .iter()
                    .rposition(|r| r.full_draft)
                    .unwrap_or(0)
            }),
        }
    }
    pub fn revision_at(&self, p: &Paragraph, start: usize, end: usize) -> Vec<Id> {
        self.revision_at_with_len(p, start, end, p.text.chars().count())
    }
    pub fn revision_at_with_len(
        &self,
        p: &Paragraph,
        start: usize,
        end: usize,
        len: usize,
    ) -> Vec<Id> {
        let mut ids: Vec<_> = p
            .revision_ranges
            .iter()
            .skip(
                p.revision_ranges
                    .partition_point(|range| range.end <= start),
            )
            .take_while(|range| range.start < end)
            .map(|r| r.revision)
            .collect();
        ids.extend(
            p.deletion_marks
                .iter()
                .filter(|m| m.offset >= start && (m.offset < end || end == len && m.offset == end))
                .map(|m| m.revision),
        );
        if let Some(id) = p.revision {
            ids.push(id);
        }
        ids.sort_unstable();
        ids.dedup();
        ids
    }
    pub fn edit_text(&mut self, id: Id, new: String) -> Result<(), Error> {
        let recording = self.recording_revision();
        let p = self
            .paragraphs
            .iter_mut()
            .find(|p| p.id == id)
            .ok_or_else(|| Error("Element not found".into()))?;
        if p.text == new {
            return Ok(());
        }
        if recording.is_none()
            && p.revision.is_none()
            && p.style_ranges.is_empty()
            && p.revision_ranges.is_empty()
            && p.deletion_marks.is_empty()
            && !self.locked_pages.iter().any(|lock| lock.paragraph == id)
        {
            p.text = new;
            p.sync_alternate_dialogue();
            return Ok(());
        }
        let start = p
            .text
            .chars()
            .zip(new.chars())
            .take_while(|(a, b)| a == b)
            .count();
        let old_len = p.text.chars().count();
        let new_len = new.chars().count();
        let suffix = p
            .text
            .chars()
            .rev()
            .zip(new.chars().rev())
            .take(old_len.min(new_len) - start)
            .take_while(|(a, b)| a == b)
            .count();
        let end = old_len - suffix;
        let inserted = new_len - start - suffix;
        crate::TextStyleRange::replace(&mut p.style_ranges, start, end, inserted);
        p.edit_annotation(start, end, inserted, recording);
        p.text = new;
        for lock in &mut self.locked_pages {
            if lock.paragraph == id {
                lock.offset = transform_offset(lock.offset, start, end, inserted);
            }
        }
        p.sync_alternate_dialogue();
        Ok(())
    }
    pub fn standard_revision_sets(&mut self) -> Result<(), Error> {
        if !self.revisions.is_empty() {
            return Ok(());
        }
        for (name, color) in [
            ("Production White", Color(255, 255, 255)),
            ("Blue", Color(198, 237, 254)),
            ("Pink", Color(253, 204, 212)),
            ("Yellow", Color(253, 255, 171)),
            ("Green", Color(209, 254, 208)),
            ("Goldenrod", Color(250, 205, 57)),
            ("Buff", Color(252, 237, 157)),
            ("Salmon", Color(248, 174, 142)),
            ("Cherry", Color(251, 164, 180)),
        ] {
            let id = self.allocate_id()?;
            self.revisions.push(Revision {
                id,
                name: name.into(),
                color,
                ..Default::default()
            });
        }
        self.active_revision = self.revisions.first().map(|r| r.id);
        Ok(())
    }
    pub(crate) fn validate_revisions(&self) -> Result<(), Error> {
        if self.revision_settings.enabled && self.active_revision.is_none() {
            return Err(Error("Revision Mode requires an active set".into()));
        }
        let settings = &self.revision_settings;
        let numbers = &self.scene_number_settings;
        if !settings.mark_location.is_finite()
            || !(0.0..=8.5).contains(&settings.mark_location)
            || !numbers.left.is_finite()
            || !numbers.right.is_finite()
            || !(0.0..=8.5).contains(&numbers.left)
            || !(0.0..=8.5).contains(&numbers.right)
            || numbers.start == 0
        {
            return Err(Error(
                "Invalid production margins or starting number".into(),
            ));
        }
        for r in &self.revisions {
            if r.name.trim().is_empty()
                || r.name.len() > 512
                || r.date.len() > 128
                || r.mark.chars().count() > 2
                || r.mark.contains(['\n', '\0'])
            {
                return Err(Error(
                    "Invalid revision label or mark (maximum two characters)".into(),
                ));
            }
        }
        for p in &self.paragraphs {
            let len = p.text.chars().count();
            let mut end = 0;
            if p.revision_ranges.len() + p.deletion_marks.len() > 50_000 {
                return Err(Error("Too many revision annotations".into()));
            }
            for r in &p.revision_ranges {
                if r.start < end
                    || r.start >= r.end
                    || r.end > len
                    || self.revision_index(r.revision).is_none()
                {
                    return Err(Error("Invalid revision range".into()));
                }
                end = r.end;
            }
            if p.deletion_marks
                .iter()
                .any(|m| m.offset > len || self.revision_index(m.revision).is_none())
            {
                return Err(Error("Invalid deletion marker".into()));
            }
            if p.scene_number
                .as_ref()
                .is_some_and(|n| n.is_empty() || n.len() > 32 || n.contains(['\n', '\0']))
            {
                return Err(Error("Invalid scene number".into()));
            }
        }
        if self.locked_pages.len() > 50_000 {
            return Err(Error("Too many locked pages".into()));
        }
        let mut previous = None;
        let mut labels = std::collections::BTreeSet::new();
        let paragraph_indices: std::collections::HashMap<_, _> = if self.locked_pages.is_empty() {
            Default::default()
        } else {
            self.paragraphs
                .iter()
                .enumerate()
                .map(|(i, p)| (p.id, i))
                .collect()
        };
        for lock in &self.locked_pages {
            let Some(&i) = paragraph_indices.get(&lock.paragraph) else {
                return Err(Error("Locked page references missing text".into()));
            };
            if lock.offset > self.paragraphs[i].text.chars().count()
                || lock.label.is_empty()
                || lock.label.len() > 32
                || lock.label.contains(['\n', '\0'])
                || !labels.insert(&lock.label)
                || previous.is_some_and(|v| v > (i, lock.offset))
            {
                return Err(Error("Invalid locked page boundary or label".into()));
            }
            previous = Some((i, lock.offset));
        }
        Ok(())
    }
}
/// Excel-style alphabetic sequences: A..Z, AA..AZ, BA..
pub fn letter_suffix(mut n: usize) -> String {
    let mut result = Vec::new();
    while n > 0 {
        n -= 1;
        result.push(char::from(b'A' + (n % 26) as u8));
        n /= 26;
    }
    result.iter().rev().collect()
}
pub fn inserted_scene_number(d: &Document, at: usize) -> String {
    let previous = d.paragraphs[..at]
        .iter()
        .rev()
        .find(|p| p.kind == Element::SceneHeading && p.scene_number.is_some())
        .and_then(|p| p.scene_number.as_deref())
        .unwrap_or("0");
    let next = d.paragraphs[at..]
        .iter()
        .find(|p| p.kind == Element::SceneHeading && p.scene_number.is_some())
        .and_then(|p| p.scene_number.as_deref())
        .unwrap_or("1");
    let base = match d.scene_number_settings.scheme {
        NumberScheme::Suffix => previous.trim_end_matches(|c: char| c.is_ascii_alphabetic()),
        NumberScheme::Prefix => next.trim_start_matches(|c: char| c.is_ascii_alphabetic()),
    };
    for n in 1..=50_001 {
        let letters = letter_suffix(n);
        let number = match d.scene_number_settings.scheme {
            NumberScheme::Suffix if previous == "0" => format!(
                "{letters}{}",
                next.trim_start_matches(|c: char| c.is_ascii_alphabetic())
            ),
            NumberScheme::Suffix => format!("{base}{letters}"),
            NumberScheme::Prefix => format!("{letters}{base}"),
        };
        if !d
            .paragraphs
            .iter()
            .any(|p| p.scene_number.as_deref() == Some(&number))
        {
            return number;
        }
    }
    format!("{base}NEW")
}
