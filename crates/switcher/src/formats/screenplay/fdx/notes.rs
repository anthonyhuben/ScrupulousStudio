//! Final Draft stores ScriptNotes in a position-indexed table beside Content.
use super::positions::{Locations, anchor, locations, remap};
use super::{Child, FdxIssue, Node, Result, issue, patch_text, text, text_node};
use scrupulous_studio_doc::{Document, Id, Note, Paragraph, TextStyle};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

pub(super) fn script_note_text(note: &Node) -> String {
    note.elements()
        .filter(|paragraph| paragraph.name == "Paragraph")
        .map(|paragraph| {
            let mut value = String::new();
            for run in paragraph.elements().filter(|node| node.name == "Text") {
                let run_text = run.text();
                if !value.is_empty()
                    && run.attr("AdornmentStyle") == Some("0")
                    && run_text.is_empty()
                    && !value.ends_with('\n')
                {
                    value.push('\n');
                } else {
                    value.push_str(&run_text);
                }
            }
            value.replace('\u{2028}', "\n")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn strip_inline_notes(paragraph: &mut Node) {
    paragraph.children.retain(|child| {
        !matches!(child, Child::Element(note) if note.name == "ScriptNote" && !script_note_text(note).trim().is_empty())
    });
    for wrapper in paragraph
        .elements_mut()
        .filter(|child| child.name == "ScriptNotes")
    {
        wrapper.children.retain(|child| {
            !matches!(child, Child::Element(note) if note.name == "ScriptNote" && !script_note_text(note).trim().is_empty())
        });
    }
}

fn patch_script_note(existing: Option<&Node>, value: &str) -> Node {
    if let Some(note) = existing.filter(|note| script_note_text(note) == value) {
        return note.clone();
    }
    let mut note = existing.cloned().unwrap_or_else(|| Node::new("ScriptNote"));
    let original_paragraphs: Vec<Node> = note
        .elements()
        .filter(|paragraph| paragraph.name == "Paragraph")
        .cloned()
        .collect();
    let mut paragraphs = Vec::new();
    for (index, line) in value.split('\n').enumerate() {
        let mut paragraph = original_paragraphs
            .get(index)
            .or_else(|| original_paragraphs.first())
            .cloned()
            .unwrap_or_else(|| Node::new("Paragraph"));
        if index >= original_paragraphs.len() {
            paragraph.remove("id");
        }
        if text(&paragraph) != line {
            patch_text(&mut paragraph, line);
        }
        for run in paragraph.elements_mut().filter(|node| node.name == "Text") {
            run.set("AdornmentStyle", "0");
        }
        if !paragraph.elements().any(|child| child.name == "Text") {
            let mut run = text_node(line, &TextStyle::default());
            run.set("AdornmentStyle", "0");
            paragraph.children.push(Child::Element(run));
        }
        paragraphs.push(Child::Element(paragraph));
    }
    let mut children = Vec::new();
    let mut inserted = false;
    for child in std::mem::take(&mut note.children) {
        if matches!(&child, Child::Element(node) if node.name == "Paragraph") {
            if !inserted {
                children.append(&mut paragraphs);
                inserted = true;
            }
        } else {
            children.push(child);
        }
    }
    if !inserted {
        children.append(&mut paragraphs);
    }
    note.children = children;
    note
}

struct SourceNote<'a> {
    node: &'a Node,
    table_index: Option<usize>,
    paragraph: Id,
    range: Option<(usize, usize)>,
    value: String,
}

fn native_id(node: &Node) -> Option<&str> {
    node.attr("Id")
        .or_else(|| node.attr("ID"))
        .filter(|id| !id.is_empty())
}

fn range(node: &Node) -> Option<(usize, usize)> {
    let (start, end) = node.attr("Range")?.split_once(',')?;
    let start = start.trim().parse::<usize>().ok()?;
    let end = end.trim().parse::<usize>().ok()?;
    (start <= end).then_some((start, end))
}

fn collect<'a>(
    table: Option<&'a Node>,
    paragraphs: &[Paragraph],
    nodes: &[(&'a Node, bool)],
    locations: &Locations<'_>,
    include_blank_native: bool,
) -> (Vec<SourceNote<'a>>, usize) {
    let mut found = Vec::new();
    let mut missing = 0;
    let mut native = BTreeSet::new();
    for (table_index, node) in table
        .into_iter()
        .flat_map(Node::elements)
        .filter(|node| node.name == "ScriptNote")
        .enumerate()
    {
        let Some((start, end)) = range(node) else {
            missing += 1;
            continue;
        };
        let Some((paragraph, _, _, _)) = anchor(locations, start) else {
            missing += 1;
            continue;
        };
        let value = script_note_text(node);
        if include_blank_native || !value.trim().is_empty() {
            native.insert((paragraph, value.clone()));
            found.push(SourceNote {
                node,
                table_index: Some(table_index),
                paragraph,
                range: Some((start, end)),
                value,
            });
        }
    }
    for (paragraph, (node, _)) in paragraphs.iter().zip(nodes) {
        let mut inline_notes = Vec::new();
        for child in node.elements() {
            match child.name.as_str() {
                "ScriptNote" => inline_notes.push(child),
                "ScriptNotes" => {
                    inline_notes.extend(child.elements().filter(|note| note.name == "ScriptNote"))
                }
                _ => {}
            }
        }
        for note in inline_notes {
            let value = script_note_text(note);
            if !value.trim().is_empty() && !native.contains(&(paragraph.id, value.clone())) {
                found.push(SourceNote {
                    node: note,
                    table_index: None,
                    paragraph: paragraph.id,
                    range: None,
                    value,
                });
            }
        }
    }
    (found, missing)
}

pub(super) fn read(
    root: &Node,
    nodes: &[(&Node, bool)],
    document: &mut Document,
    issues: &mut Vec<FdxIssue>,
    saved_native_ids: &BTreeMap<String, Id>,
) -> Result<Vec<(usize, Id)>> {
    let locations = locations(root.child("Content"), &document.paragraphs);
    let (source, missing) = collect(
        root.child("ScriptNotes"),
        &document.paragraphs,
        nodes,
        &locations,
        root.attr("Version") == Some(super::version13::REVISION),
    );
    let mapped: BTreeSet<_> = saved_native_ids.values().copied().collect();
    let mut saved = BTreeMap::<(Id, String), VecDeque<Id>>::new();
    let mut note_indices = BTreeMap::new();
    for (index, note) in document.notes.iter().enumerate() {
        note_indices.insert(note.id, index);
        if !mapped.contains(&note.id) {
            saved
                .entry((note.paragraph, note.text.clone()))
                .or_default()
                .push_back(note.id);
        }
    }
    let mut native_counts = BTreeMap::<&str, usize>::new();
    for id in root
        .child("ScriptNotes")
        .into_iter()
        .flat_map(Node::elements)
        .filter(|node| node.name == "ScriptNote")
        .filter_map(native_id)
    {
        *native_counts.entry(id).or_default() += 1;
    }
    let mut used = BTreeSet::new();
    let mut bindings = Vec::new();
    for note in source {
        let known = note
            .table_index
            .and_then(|_| native_id(note.node))
            .filter(|&id| native_counts[id] == 1)
            .and_then(|id| saved_native_ids.get(id).copied())
            .filter(|id| note_indices.contains_key(id) && !used.contains(id))
            .or_else(|| {
                saved
                    .get_mut(&(note.paragraph, note.value.clone()))
                    .and_then(VecDeque::pop_front)
            });
        let id = if let Some(id) = known {
            let saved = &mut document.notes[note_indices[&id]];
            saved.paragraph = note.paragraph;
            saved.text = note.value;
            id
        } else {
            let id = document.allocate_id()?;
            document.notes.push(Note {
                id,
                paragraph: note.paragraph,
                text: note.value,
                resolved: false,
            });
            id
        };
        used.insert(id);
        if let Some(index) = note.table_index {
            bindings.push((index, id));
        }
    }
    // A native note deleted by another FDX editor must stay deleted. Notes that
    // were stored only in private metadata have no binding and remain editable.
    document
        .notes
        .retain(|note| !mapped.contains(&note.id) || used.contains(&note.id));
    if missing > 0 {
        issues.push(issue("invalid_fdx_script_note_anchor", "flattened", format!(
            "{missing} ScriptNote(s) have invalid text offsets. FDX export will retain them as unanchored notes."
        ), missing, None));
    }
    Ok(bindings)
}

/// Marks retained XML so edits can match the same native note even when text and anchors change.
pub(super) fn bind(root: &mut Node, bindings: &[(usize, Id)]) {
    let Some(table) = root.elements_mut().find(|node| node.name == "ScriptNotes") else {
        return;
    };
    let mut bindings = bindings.iter().peekable();
    for (index, note) in table
        .elements_mut()
        .filter(|node| node.name == "ScriptNote")
        .enumerate()
    {
        note.remove("ScriptCraftNoteId");
        if let Some(&&(bound, id)) = bindings.peek()
            && index == bound
        {
            note.set("ScriptCraftNoteId", id.to_string());
            bindings.next();
        }
    }
}

fn remap_range(
    before: &Locations<'_>,
    after: &BTreeMap<Id, (usize, &str)>,
    (start, end): (usize, usize),
) -> Option<(usize, usize)> {
    let start = remap(before, after, start)?;
    let end = remap(before, after, end)?;
    (start <= end).then_some((start, end))
}

fn take_unmapped(table: &mut Node, locations: &Locations<'_>) -> Vec<Node> {
    let mut unmapped = Vec::new();
    table.children.retain(|child| {
        let Child::Element(note) = child else {
            return true;
        };
        if note.name != "ScriptNote"
            || range(note).is_some_and(|(start, _)| anchor(locations, start).is_some())
        {
            return true;
        }
        let mut note = note.clone();
        if let Some(original) = note.attr("Range").map(str::to_owned) {
            note.remove("Range");
            note.set("ScriptCraftOriginalRange", original);
        }
        unmapped.push(note);
        false
    });
    unmapped
}

pub(super) fn write_unanchored(root: &mut Node, notes: Vec<Node>) {
    if notes.is_empty() {
        return;
    }
    let mut table = root
        .child("UnanchoredScriptNotes")
        .cloned()
        .unwrap_or_else(|| Node::new("UnanchoredScriptNotes"));
    table.children.extend(notes.into_iter().map(Child::Element));
    root.put(table);
}

pub(super) fn relocate(
    table: &mut Node,
    before: &Locations<'_>,
    after: &Locations<'_>,
) -> Vec<Node> {
    let unmapped = take_unmapped(table, before);
    let after = super::positions::index(after);
    for note in table
        .elements_mut()
        .filter(|node| node.name == "ScriptNote")
    {
        if let Some((start, end)) = range(note).and_then(|range| remap_range(before, &after, range))
        {
            note.set("Range", format!("{start},{end}"));
        }
    }
    unmapped
}

#[derive(Default)]
pub(super) struct WrittenNotes {
    pub table: Option<Node>,
    pub unanchored: Vec<Node>,
    pub private_count: usize,
    pub native_ids: BTreeMap<String, Id>,
}

pub(super) fn write(
    document: &Document,
    root: &Node,
    old_paragraphs: &[Paragraph],
    old_nodes: &[(&Node, bool)],
    content: &Node,
) -> WrittenNotes {
    let table = root.child("ScriptNotes");
    if document.notes.is_empty() && table.is_none_or(|node| node.child("ScriptNote").is_none()) {
        return WrittenNotes::default();
    }
    let old_locations = locations(root.child("Content"), old_paragraphs);
    let revision6 = root.attr("Version") == Some(super::version13::REVISION);
    let (source, _) = collect(table, old_paragraphs, old_nodes, &old_locations, revision6);
    let new_locations = locations(Some(content), &document.paragraphs);
    let positions = super::positions::index(&new_locations);

    // Match unchanged notes first so editing one cannot take the native ID or
    // formatting of another note on the same paragraph.
    let mut exact = BTreeMap::<_, VecDeque<_>>::new();
    let mut by_paragraph = BTreeMap::<_, VecDeque<_>>::new();
    let mut by_id = BTreeMap::new();
    for (index, note) in source.iter().enumerate() {
        if let Some(id) = note
            .node
            .attr("ScriptCraftNoteId")
            .and_then(|id| id.parse::<Id>().ok())
        {
            by_id.insert(id, index);
            continue;
        }
        exact
            .entry((note.paragraph, note.value.as_str()))
            .or_default()
            .push_back(index);
        by_paragraph
            .entry(note.paragraph)
            .or_default()
            .push_back(index);
    }
    let mut used = BTreeSet::new();
    let matches: Vec<_> = document
        .notes
        .iter()
        .map(|note| {
            let index = by_id.get(&note.id).copied().or_else(|| {
                exact
                    .get_mut(&(note.paragraph, note.text.as_str()))?
                    .pop_front()
            })?;
            used.insert(index);
            Some(index)
        })
        .collect();
    let mut result = table.cloned().unwrap_or_else(|| Node::new("ScriptNotes"));
    let unmapped = take_unmapped(&mut result, &old_locations);
    result.children.retain(|child| {
        !matches!(child, Child::Element(node) if node.name == "ScriptNote"
        && range(node).and_then(|(start, _)| anchor(&old_locations, start)).is_some()
        && (revision6 || !script_note_text(node).trim().is_empty()))
    });
    let mut next = table
        .into_iter()
        .chain(root.child("UnanchoredScriptNotes"))
        .flat_map(Node::elements)
        .filter_map(|node| native_id(node)?.parse::<u32>().ok())
        .map(u64::from)
        .max()
        .unwrap_or(0)
        + 1;
    let mut private = 0;
    let mut native_ids = BTreeMap::new();
    for (note, matched) in document.notes.iter().zip(matches) {
        let Some(&(position, _)) = positions.get(&note.paragraph) else {
            private += 1;
            continue;
        };
        let original = matched
            .or_else(|| {
                let candidates = by_paragraph.get_mut(&note.paragraph)?;
                while let Some(index) = candidates.pop_front() {
                    if used.insert(index) {
                        return Some(index);
                    }
                }
                None
            })
            .and_then(|index| source.get(index));
        let (start, end) = original
            .filter(|source| source.paragraph == note.paragraph)
            .and_then(|note| note.range)
            .and_then(|range| remap_range(&old_locations, &positions, range))
            .unwrap_or((position, position));
        let mut native = patch_script_note(original.map(|note| note.node), &note.text);
        native.remove("ScriptCraftNoteId");
        if original.is_none_or(|note| note.range.is_none())
            || native_id(&native).is_none_or(|id| native_ids.contains_key(id))
        {
            native.remove("ID");
            native.set("Id", next.to_string());
            next += 1;
        }
        if let Some(id) = native_id(&native) {
            native_ids.insert(id.to_owned(), note.id);
        }
        native.set("Range", format!("{start},{end}"));
        for (key, default) in [("Color", "#RRRRGGGGBBBB"), ("Name", ""), ("Type", "")] {
            if native.attr(key).is_none() {
                native.set(key, default);
            }
        }
        result.children.push(Child::Element(native));
    }
    WrittenNotes {
        table: Some(result),
        unanchored: unmapped,
        private_count: private,
        native_ids,
    }
}
