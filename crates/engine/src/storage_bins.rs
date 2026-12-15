use super::*;
use scrupulous_studio_doc::{
    StorageBin, StorageBinBlock, StorageBinKind, StorageBinTodo, TextStyleRange,
};
use std::sync::Arc;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum StorageBinEdit {
    Store {
        start: (Id, usize),
        end: (Id, usize),
        before: Option<Id>,
        copy: bool,
    },
    SetText {
        id: Id,
        block: usize,
        text: String,
    },
    CreateNote,
    SetNote {
        id: Id,
        text: String,
    },
    CreateTodo,
    AddTodoItem {
        id: Id,
        text: String,
    },
    SetTodoDone {
        id: Id,
        item: usize,
        done: bool,
    },
    DeleteTodoItem {
        id: Id,
        item: usize,
    },
    Reorder {
        id: Id,
        before: Option<Id>,
    },
    Insert {
        id: Id,
        at: (Id, usize),
    },
    InsertCopy {
        id: Id,
        at: (Id, usize),
    },
    Delete {
        id: Id,
    },
}

pub(super) fn apply(d: &mut Document, selected: &mut Id, edit: StorageBinEdit) -> Result<()> {
    match edit {
        StorageBinEdit::Store {
            start,
            end,
            before,
            copy,
        } => {
            let at = bin_position(d, before)?;
            let bin = capture(d, start, end)?;
            if !copy {
                cut(d, selected, start, end)?;
            }
            d.storage_bins.insert(at, bin);
        }
        StorageBinEdit::SetText { id, block, text } => {
            let at = bin_index(d, id)?;
            let block = Arc::make_mut(&mut d.storage_bins[at].blocks)
                .get_mut(block)
                .ok_or_else(|| Error::Invalid("Storage Bin block not found".into()))?;
            let prefix = block
                .text
                .chars()
                .zip(text.chars())
                .take_while(|(a, b)| a == b)
                .count();
            let old_len = block.text.chars().count();
            let new_len = text.chars().count();
            let suffix = block
                .text
                .chars()
                .rev()
                .zip(text.chars().rev())
                .take(old_len.min(new_len) - prefix)
                .take_while(|(a, b)| a == b)
                .count();
            TextStyleRange::replace(
                &mut block.style_ranges,
                prefix,
                old_len - suffix,
                new_len - prefix - suffix,
            );
            block.text = text;
        }
        StorageBinEdit::CreateNote => {
            let id = d.allocate_id()?;
            d.storage_bins.insert(
                0,
                StorageBin {
                    id,
                    starts_inline: false,
                    ends_inline: false,
                    blocks: Arc::new(Vec::new()),
                    kind: StorageBinKind::Note,
                    note: String::new(),
                    todos: Vec::new(),
                    source_scene: None,
                    created_at: current_timestamp(),
                },
            );
        }
        StorageBinEdit::SetNote { id, text } => {
            let at = bin_index(d, id)?;
            let bin = &mut d.storage_bins[at];
            if bin.kind != StorageBinKind::Note {
                return Err(Error::Invalid("Storage Bin card is not a note".into()));
            }
            if text.len() > 512 * 1024 || text.contains('\0') {
                return Err(Error::Invalid(
                    "Storage Bin note is too long or invalid".into(),
                ));
            }
            bin.note = text;
        }
        StorageBinEdit::CreateTodo => {
            let id = d.allocate_id()?;
            d.storage_bins.insert(
                0,
                StorageBin {
                    id,
                    starts_inline: false,
                    ends_inline: false,
                    blocks: Arc::new(Vec::new()),
                    kind: StorageBinKind::Todo,
                    note: String::new(),
                    todos: Vec::new(),
                    source_scene: None,
                    created_at: current_timestamp(),
                },
            );
        }
        StorageBinEdit::AddTodoItem { id, text } => {
            if text.trim().is_empty() || text.len() > 4096 || text.contains('\0') {
                return Err(Error::Invalid("Enter a valid checklist item".into()));
            }
            let at = bin_index(d, id)?;
            let bin = &mut d.storage_bins[at];
            if bin.kind != StorageBinKind::Todo {
                return Err(Error::Invalid("Storage Bin card is not a checklist".into()));
            }
            bin.todos.push(StorageBinTodo { text, done: false });
        }
        StorageBinEdit::SetTodoDone { id, item, done } => {
            let at = bin_index(d, id)?;
            let bin = &mut d.storage_bins[at];
            let todo = bin
                .todos
                .get_mut(item)
                .ok_or_else(|| Error::Invalid("Storage Bin checklist item not found".into()))?;
            todo.done = done;
        }
        StorageBinEdit::DeleteTodoItem { id, item } => {
            let at = bin_index(d, id)?;
            let bin = &mut d.storage_bins[at];
            if item >= bin.todos.len() {
                return Err(Error::Invalid(
                    "Storage Bin checklist item not found".into(),
                ));
            }
            bin.todos.remove(item);
        }
        StorageBinEdit::Reorder { id, before } => {
            let from = bin_index(d, id)?;
            let to = bin_position(d, before)?;
            let bin = d.storage_bins.remove(from);
            d.storage_bins.insert(to - usize::from(from < to), bin);
        }
        StorageBinEdit::Insert { id, at } => {
            let from = bin_index(d, id)?;
            let bin = d.storage_bins.remove(from);
            insert(d, selected, &bin, at)?;
        }
        StorageBinEdit::InsertCopy { id, at } => {
            let bin = d.storage_bins[bin_index(d, id)?].clone();
            if bin.kind != StorageBinKind::Snippet {
                return Err(Error::Invalid(
                    "Only snippets can be inserted into the script".into(),
                ));
            }
            insert(d, selected, &bin, at)?;
        }
        StorageBinEdit::Delete { id } => {
            let at = bin_index(d, id)?;
            d.storage_bins.remove(at);
        }
    }
    Ok(())
}

fn bin_index(d: &Document, id: Id) -> Result<usize> {
    d.storage_bins
        .iter()
        .position(|bin| bin.id == id)
        .ok_or_else(|| Error::Invalid("Storage Bin card not found".into()))
}

fn bin_position(d: &Document, before: Option<Id>) -> Result<usize> {
    before.map_or(Ok(d.storage_bins.len()), |id| bin_index(d, id))
}

fn capture(d: &mut Document, start: (Id, usize), end: (Id, usize)) -> Result<StorageBin> {
    let first = index(d, start.0)?;
    let last = index(d, end.0)?;
    if first > last {
        return Err(Error::Invalid("Invalid Storage Bin selection".into()));
    }
    let paragraphs = &d.paragraphs[first..=last];
    let mut blocks = Vec::new();
    for (i, p) in paragraphs.iter().enumerate() {
        let len = p.text.chars().count();
        let a = if i == 0 { start.1 } else { 0 };
        let b = if i + first == last { end.1 } else { len };
        let text = p
            .text
            .get(byte_offset(&p.text, a)?..byte_offset(&p.text, b)?)
            .ok_or_else(|| Error::Invalid("Invalid Storage Bin selection".into()))?;
        if a == b && (a > 0 || len > 0 || first == last) {
            continue;
        }
        blocks.push(StorageBinBlock {
            kind: p.kind,
            text: text.to_owned(),
            definition: p.definition.clone(),
            style: d.paragraph_style(p),
            style_ranges: p
                .style_ranges
                .iter()
                .filter_map(|range| range.clipped(a..b, 0))
                .collect(),
            dual: p.dual && a == 0 && b == len,
        });
    }
    if blocks
        .iter()
        .all(|block| block.text.is_empty() && block.kind != Element::PageBreak)
    {
        return Err(Error::Invalid("Select text to store in the bin".into()));
    }
    let first_len = paragraphs[0].text.chars().count();
    let starts_inline = start.1 > 0 && start.1 < first_len;
    let ends_inline = end.1 > 0 && end.1 < paragraphs[paragraphs.len() - 1].text.chars().count();
    let source_scene = d.paragraphs[..=first]
        .iter()
        .rev()
        .find(|paragraph| paragraph.kind == Element::SceneHeading)
        .map(|paragraph| paragraph.text.clone());
    Ok(StorageBin {
        id: d.allocate_id()?,
        starts_inline,
        ends_inline,
        blocks: Arc::new(blocks),
        kind: StorageBinKind::Snippet,
        note: String::new(),
        todos: Vec::new(),
        source_scene,
        created_at: current_timestamp(),
    })
}

fn cut(d: &mut Document, selected: &mut Id, start: (Id, usize), end: (Id, usize)) -> Result<()> {
    let first = index(d, start.0)?;
    let last = index(d, end.0)?;
    let first_text = &d.paragraphs[first].text;
    let last_text = &d.paragraphs[last].text;
    let prefix = &first_text[..byte_offset(first_text, start.1)?];
    let suffix = &last_text[byte_offset(last_text, end.1)?..];
    if first == last && (!prefix.is_empty() || !suffix.is_empty()) {
        d.edit_text(start.0, format!("{prefix}{suffix}"))?;
        *selected = start.0;
        return Ok(());
    }
    let keep_first = !prefix.is_empty();
    let keep_last = !suffix.is_empty();
    let prefix = prefix.to_owned();
    let suffix = suffix.to_owned();
    let delete = d.paragraphs[first + usize::from(keep_first)..last + 1 - usize::from(keep_last)]
        .iter()
        .rev()
        .map(|p| p.id)
        .collect::<Vec<_>>();
    if keep_first {
        d.edit_text(start.0, prefix)?;
    }
    if keep_last {
        d.edit_text(end.0, suffix)?;
    }
    for id in delete {
        super::apply(d, selected, Command::Delete { id })?;
    }
    if keep_first
        && keep_last
        && para(d, start.0)?.alternate_dialogue.is_none()
        && para(d, end.0)?.alternate_dialogue.is_none()
    {
        let at = index(d, end.0)?;
        merge_adjacent_paragraphs(d, selected, at);
    } else if keep_first {
        *selected = start.0;
    } else if keep_last {
        *selected = end.0;
    }
    Ok(())
}

fn insert(
    d: &mut Document,
    selected: &mut Id,
    bin: &StorageBin,
    (id, offset): (Id, usize),
) -> Result<()> {
    if bin
        .blocks
        .iter()
        .all(|block| block.text.is_empty() && block.kind != Element::PageBreak)
    {
        return Err(Error::Invalid(
            "This Storage Bin card has no text to insert".into(),
        ));
    }
    let at = index(d, id)?;
    let target = &d.paragraphs[at];
    let len = target.text.chars().count();
    let byte = byte_offset(&target.text, offset)?;
    if target.omitted {
        return Err(Error::Invalid(
            "Cannot drop text into an omitted scene".into(),
        ));
    }
    if let [block] = bin.blocks.as_slice()
        && (bin.starts_inline || bin.ends_inline)
    {
        insert_inline(d, id, offset, block)?;
        *selected = id;
        return Ok(());
    }

    let mut after = at + usize::from(offset > 0);
    let mut right = (offset < len).then_some(id);
    if offset > 0 && offset < len {
        if target.alternate_dialogue.is_some() {
            return Err(Error::Invalid(
                "Drop a block before or after dialogue with alternate takes".into(),
            ));
        }
        let original = target.clone();
        let mut tail = Paragraph {
            id: d.allocate_id()?,
            text: original.text[byte..].into(),
            style_ranges: Vec::new(),
            revision_ranges: Vec::new(),
            deletion_marks: Vec::new(),
            scene_number: None,
            dual: false,
            ..original.clone()
        };
        if tail.kind == Element::SceneHeading && d.scene_numbers_locked {
            tail.scene_number = Some(inserted_number(d, after));
        }
        d.paragraphs[at].migrate_revision();
        d.paragraphs[at].text.truncate(byte);
        production_edit::split_annotations(d, id, &original, &mut tail, offset, offset, 0);
        right = Some(tail.id);
        d.paragraphs.insert(after, tail);
    }
    let mut blocks = bin.blocks.iter().peekable();
    if offset > 0
        && bin.starts_inline
        && let Some(block) = blocks.next()
    {
        insert_inline(d, id, offset, block)?;
        *selected = id;
    }
    while let Some(block) = blocks.next() {
        if blocks.peek().is_none()
            && bin.ends_inline
            && let Some(tail) = right
        {
            insert_inline(d, tail, 0, block)?;
            *selected = tail;
            break;
        }
        let reuse = d.paragraphs.len() == 1
            && len == 0
            && after == at
            && matches!(d.paragraphs[at].kind, Element::Action | Element::General)
            && d.paragraphs[at].alternate_dialogue.is_none();
        let new_id = if reuse { id } else { d.allocate_id()? };
        let mut p = Paragraph::new(new_id, block.kind, &block.text);
        p.definition = block.definition.clone().filter(|name| {
            d.element_definitions
                .iter()
                .any(|definition| definition.name == *name && definition.kind() == block.kind)
        });
        p.style = block.style;
        p.style_override = true;
        p.style_ranges.clone_from(&block.style_ranges);
        p.dual = block.dual;
        if p.kind == Element::SceneHeading && d.scene_numbers_locked {
            p.scene_number = Some(inserted_number(d, after));
        }
        if let Some(revision) = d.recording_revision() {
            p.mark_range(0, p.text.chars().count(), Some(revision));
        }
        if reuse {
            d.paragraphs[at] = p;
        } else {
            d.paragraphs.insert(after, p);
        }
        after += 1;
        *selected = new_id;
    }
    production_edit::sort_locks(d);
    Ok(())
}

fn insert_inline(d: &mut Document, id: Id, offset: usize, block: &StorageBinBlock) -> Result<()> {
    let original = d
        .paragraph(id)
        .ok_or_else(|| Error::Invalid("Element not found".into()))?;
    let byte = byte_offset(&original.text, offset)?;
    let base = d.paragraph_style(original);
    let len = original.text.chars().count();
    let added = block.text.chars().count();
    let styles = original.style_ranges.clone();
    let text = format!(
        "{}{}{}",
        &original.text[..byte],
        block.text,
        &original.text[byte..]
    );
    d.edit_text(id, text)?;
    let p = para(d, id)?;
    p.style = base;
    p.style_ranges = styles
        .iter()
        .filter_map(|range| range.clipped(0..offset, 0))
        .collect();
    p.append_style_ranges(offset, added, block.style, &block.style_ranges);
    p.style_ranges.extend(
        styles
            .iter()
            .filter_map(|range| range.clipped(offset..len, offset + added)),
    );
    p.sync_alternate_dialogue();
    Ok(())
}
