use crate::{Command, Error, Result};
use scrupulous_studio_doc::{
    DeletionMark, Document, Element, Id, LockedPage, Paragraph, RevisionRange,
};
use scrupulous_studio_layout::paginate;

pub(super) fn apply(d: &mut Document, selected: Id, c: &Command) -> Result<bool> {
    match c {
        Command::SelectRevision { id } => {
            d.active_revision = Some(*id);
        }
        Command::ReorderRevisions { ids } => {
            if ids.len() != d.revisions.len()
                || ids.iter().collect::<std::collections::BTreeSet<_>>().len() != ids.len()
            {
                return Err(Error::Invalid("Invalid revision ordering".into()));
            }
            let sets = d.revisions.clone();
            d.revisions = ids
                .iter()
                .map(|id| {
                    sets.iter()
                        .find(|r| r.id == *id)
                        .cloned()
                        .ok_or_else(|| Error::Invalid("Revision not found".into()))
                })
                .collect::<Result<Vec<_>>>()?;
        }
        Command::StandardRevisions => d.standard_revision_sets()?,
        Command::SetRevisionMode { enabled } => {
            if *enabled {
                d.standard_revision_sets()?;
                if d.active_revision.is_none() {
                    d.active_revision = d.revisions.first().map(|r| r.id);
                }
            }
            d.revision_settings.enabled = *enabled;
        }
        Command::SetRevisionSettings { settings } => {
            if settings.enabled && d.active_revision.is_none() {
                d.standard_revision_sets()?;
                d.active_revision = d.revisions.first().map(|r| r.id);
            }
            d.revision_settings = settings.clone();
        }
        Command::UpdateRevision { revision } => {
            let r = d
                .revisions
                .iter_mut()
                .find(|r| r.id == revision.id)
                .ok_or_else(|| Error::Invalid("Revision not found".into()))?;
            *r = revision.clone();
        }
        Command::DeleteRevision { id } => {
            if d.active_revision == Some(*id) {
                return Err(Error::Invalid(
                    "Select another revision before deleting the active set".into(),
                ));
            }
            d.revisions.retain(|r| r.id != *id);
            for p in &mut d.paragraphs {
                if p.revision == Some(*id) {
                    p.revision = None;
                }
                p.revision_ranges.retain(|r| r.revision != *id);
                p.deletion_marks.retain(|r| r.revision != *id);
                if let Some(alternatives) = &mut p.alternate_dialogue {
                    for variant in &mut alternatives.variants {
                        variant
                            .revision_ranges
                            .retain(|range| range.revision != *id);
                        variant.deletion_marks.retain(|mark| mark.revision != *id);
                    }
                }
                p.sync_alternate_dialogue();
            }
        }
        Command::MarkRevision {
            id,
            start,
            end,
            clear,
        } => {
            if !*clear {
                d.standard_revision_sets()?;
            }
            let revision = if *clear { None } else { d.active_revision };
            let p = d
                .paragraphs
                .iter_mut()
                .find(|p| p.id == *id)
                .ok_or_else(|| Error::Invalid("Element not found".into()))?;
            if start > end || *end > p.text.chars().count() {
                return Err(Error::Invalid("Invalid revision selection".into()));
            }
            p.mark_range(*start, *end, revision);
        }
        Command::SetSceneNumberSettings { settings } => d.scene_number_settings = settings.clone(),
        Command::SetMoreContinuesSettings { settings } => {
            d.more_continues = settings.clone();
            d.writer_preferences.automatic_character_continued =
                settings.automatic_character_continued;
        }
        Command::SetHeaderFooterSettings { settings } => d.header_footer = settings.clone(),
        Command::SetSceneNumbersLocked { locked } => {
            if *locked {
                renumber(d, false, None, true);
            }
            d.scene_numbers_locked = *locked;
        }
        Command::RenumberScenes { remove, from } => {
            renumber(d, *remove, *from, d.scene_number_settings.keep_existing)
        }
        Command::EditSceneNumber { id, number } => {
            if number.as_ref().is_some_and(|n| {
                d.paragraphs
                    .iter()
                    .any(|p| p.id != *id && p.scene_number.as_ref() == Some(n))
            }) {
                return Err(Error::Invalid("Scene number already assigned".into()));
            }
            let p = d
                .paragraphs
                .iter_mut()
                .find(|p| p.id == *id && p.kind == Element::SceneHeading)
                .ok_or_else(|| Error::Invalid("Select a scene heading".into()))?;
            p.scene_number = number.clone();
        }
        Command::LockPages => {
            if d.locked_pages.is_empty() {
                capture(d, 0, None);
            }
        }
        Command::LockInsertedPages => {
            let level = d.locked_pages.iter().map(|p| p.level).max().unwrap_or(0) + 1;
            capture(d, level, None);
        }
        Command::UnlockInsertedPages => {
            if let Some(level) = d.locked_pages.iter().map(|p| p.level).max()
                && level > 0
            {
                d.locked_pages.retain(|p| p.level < level);
            }
        }
        Command::UnlockAllPages => d.locked_pages.clear(),
        Command::RelockPages { paragraph } => {
            let at = d
                .paragraphs
                .iter()
                .position(|p| p.id == *paragraph)
                .ok_or_else(|| Error::Invalid("Element not found".into()))?;
            let order: std::collections::BTreeMap<_, _> = d
                .paragraphs
                .iter()
                .enumerate()
                .map(|(i, p)| (p.id, i))
                .collect();
            d.locked_pages
                .retain(|p| order.get(&p.paragraph).is_some_and(|i| *i < at));
            capture(d, 0, Some(at));
        }
        Command::AdjustLockedPage {
            label,
            paragraph,
            offset,
        } => {
            let lock = d
                .locked_pages
                .iter_mut()
                .find(|p| p.label == *label)
                .ok_or_else(|| Error::Invalid("Locked page not found".into()))?;
            lock.paragraph = *paragraph;
            lock.offset = *offset;
            sort_locks(d);
        }
        Command::EditLockedPageNumber { label, number } => {
            let lock = d
                .locked_pages
                .iter_mut()
                .find(|p| p.label == *label)
                .ok_or_else(|| Error::Invalid("Locked page not found".into()))?;
            lock.label = number.clone();
        }
        Command::LockNewPage {
            paragraph,
            offset,
            label,
        } => {
            let level = d.locked_pages.iter().map(|p| p.level).max().unwrap_or(0);
            d.locked_pages.push(LockedPage {
                paragraph: *paragraph,
                offset: *offset,
                label: label.clone(),
                level,
            });
            sort_locks(d);
        }
        Command::UnlockPage { label } => d.locked_pages.retain(|p| p.label != *label),
        _ => return Ok(false),
    }
    let _ = selected;
    Ok(true)
}
fn renumber(d: &mut Document, remove: bool, from: Option<Id>, keep: bool) {
    let mut number = d.scene_number_settings.start;
    let mut started = from.is_none();
    let mut used: std::collections::BTreeSet<String> = if keep && !remove {
        d.paragraphs
            .iter()
            .filter_map(|p| p.scene_number.clone())
            .collect()
    } else {
        Default::default()
    };
    for i in 0..d.paragraphs.len() {
        let p = &d.paragraphs[i];
        if from == Some(p.id) {
            started = true;
        }
        if !started {
            continue;
        }
        if d.scene_number_settings.restart_each_act && p.definition.as_deref() == Some("New Act") {
            number = d.scene_number_settings.start;
            used.clear();
        }
        if p.kind != Element::SceneHeading || p.text.trim().is_empty() {
            continue;
        }
        if remove {
            d.paragraphs[i].scene_number = None;
        } else if !keep || p.scene_number.is_none() {
            let has_later_number = d.paragraphs[i + 1..]
                .iter()
                .take_while(|p| {
                    !d.scene_number_settings.restart_each_act
                        || p.definition.as_deref() != Some("New Act")
                })
                .any(|p| p.kind == Element::SceneHeading && p.scene_number.is_some());
            if keep && has_later_number {
                let inserted = scrupulous_studio_doc::inserted_scene_number(d, i);
                used.insert(inserted.clone());
                d.paragraphs[i].scene_number = Some(inserted);
                continue;
            }
            while used.contains(&number.to_string()) {
                number = number.saturating_add(1);
            }
            d.paragraphs[i].scene_number = Some(number.to_string());
            used.insert(number.to_string());
            number = number.saturating_add(1);
        } else if let Some(value) = p.scene_number.as_ref().and_then(|n| n.parse::<u32>().ok()) {
            number = number.max(value.saturating_add(1));
        }
    }
    d.show_scene_numbers = !remove;
}
fn capture(d: &mut Document, level: u32, from: Option<usize>) {
    let layout = paginate(d);
    let order: std::collections::BTreeMap<_, _> = d
        .paragraphs
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id, i))
        .collect();
    for page in layout.pages {
        if let Some(line) = page.lines.iter().find(|l| !l.generated) {
            if from.is_some_and(|at| order.get(&line.paragraph).is_none_or(|i| *i < at)) {
                continue;
            }
            if !d
                .locked_pages
                .iter()
                .any(|p| p.paragraph == line.paragraph && p.offset == line.source_start)
            {
                let label = if from.is_some() {
                    page.number.to_string()
                } else {
                    page.label
                };
                d.locked_pages.push(LockedPage {
                    paragraph: line.paragraph,
                    offset: line.source_start,
                    label,
                    level,
                });
            }
        }
    }
    sort_locks(d);
}
pub(super) fn sort_locks(d: &mut Document) {
    let order: std::collections::BTreeMap<_, _> = d
        .paragraphs
        .iter()
        .enumerate()
        .map(|(i, p)| (p.id, i))
        .collect();
    d.locked_pages.sort_by_key(|p| {
        (
            order.get(&p.paragraph).copied().unwrap_or(usize::MAX),
            p.offset,
        )
    });
}
pub(super) fn split_annotations(
    d: &mut Document,
    id: Id,
    original: &Paragraph,
    right: &mut Paragraph,
    offset: usize,
) {
    let mut old = original.clone();
    old.migrate_revision();
    if let Some(left) = d.paragraphs.iter_mut().find(|p| p.id == id) {
        let len = left.text.chars().count();
        left.style_ranges = original
            .style_ranges
            .iter()
            .filter_map(|range| range.clipped(0..len.min(offset), 0))
            .collect();
        left.revision_ranges = old
            .revision_ranges
            .iter()
            .filter(|r| r.start < len)
            .map(|r| RevisionRange {
                end: r.end.min(len),
                ..r.clone()
            })
            .collect();
        left.deletion_marks = old
            .deletion_marks
            .iter()
            .filter(|m| m.offset <= len)
            .cloned()
            .collect();
    }
    let removed = original.text.chars().nth(offset).is_some_and(|c| c == '\n') as usize;
    let cut = offset + removed;
    if original.style_override && original.kind == right.kind {
        right.style = original.style;
        right.style_override = true;
    }
    let right_len = right.text.chars().count();
    let prefix = usize::from(
        right.kind == Element::Parenthetical
            && right.text.starts_with('(')
            && original.text.chars().nth(cut) != Some('('),
    )
    .min(right_len);
    let style_ranges: Vec<_> = original
        .style_ranges
        .iter()
        .filter_map(|range| range.clipped(cut..cut + right_len - prefix, 0))
        .collect();
    if original.style_override || !style_ranges.is_empty() {
        right.append_style_ranges(prefix, right_len - prefix, original.style, &style_ranges);
    }
    right.revision_ranges = old
        .revision_ranges
        .iter()
        .filter(|r| r.end > cut)
        .map(|r| RevisionRange {
            start: r.start.max(cut) - cut,
            end: r.end - cut,
            revision: r.revision,
        })
        .collect();
    right.deletion_marks = old
        .deletion_marks
        .iter()
        .filter(|m| m.offset >= cut)
        .map(|m| DeletionMark {
            offset: m.offset - cut,
            revision: m.revision,
        })
        .collect();
    if offset < original.text.chars().count()
        && let Some(rev) = d.recording_revision()
    {
        right.deletion_marks.push(DeletionMark {
            offset: 0,
            revision: rev,
        });
    }
    for lock in &mut d.locked_pages {
        if lock.paragraph == id && lock.offset >= cut {
            lock.paragraph = right.id;
            lock.offset -= cut;
        }
    }
}
pub(super) fn merge_annotations(left: &mut Paragraph, right: &Paragraph, rev: Option<Id>) {
    left.migrate_revision();
    let mut right = right.clone();
    right.migrate_revision();
    let offset = left.text.chars().count();
    if right.style_override || !right.style_ranges.is_empty() {
        left.append_style_ranges(
            offset,
            right.text.chars().count(),
            right.style,
            &right.style_ranges,
        );
    }
    left.revision_ranges
        .extend(right.revision_ranges.iter().map(|r| RevisionRange {
            start: r.start + offset,
            end: r.end + offset,
            revision: r.revision,
        }));
    left.deletion_marks
        .extend(right.deletion_marks.iter().map(|m| DeletionMark {
            offset: m.offset + offset,
            revision: m.revision,
        }));
    if let Some(revision) = rev {
        left.deletion_marks.push(DeletionMark { offset, revision });
    }
}
pub(super) fn deleting(d: &mut Document, id: Id, at: usize) {
    if d.paragraphs.len() == 1 {
        return;
    }
    let target = if at + 1 < d.paragraphs.len() {
        at + 1
    } else {
        at - 1
    };
    let offset = if target > at {
        0
    } else {
        d.paragraphs[target].text.chars().count()
    };
    let target_id = d.paragraphs[target].id;
    if let Some(revision) = d.recording_revision() {
        d.paragraphs[target]
            .deletion_marks
            .push(DeletionMark { offset, revision });
    }
    for lock in &mut d.locked_pages {
        if lock.paragraph == id {
            lock.paragraph = target_id;
            lock.offset = offset;
        }
    }
}
