//! Locations in the native Final Draft main script buffer.
use super::{Node, production::omitted_placeholder_text, script_nodes};
use scrupulous_studio_doc::{Element, Id, Paragraph};
use std::{borrow::Cow, collections::BTreeMap};

type Location<'a> = (Id, usize, Cow<'a, str>);
pub(super) type Locations<'a> = [Location<'a>];

pub(super) fn locations<'a>(
    content: Option<&Node>,
    paragraphs: &'a [Paragraph],
) -> Vec<Location<'a>> {
    let mut locations = Vec::new();
    let mut paragraphs = paragraphs.iter();
    let mut position = 0;
    let mut omitted = false;
    for node in content.into_iter().flat_map(Node::elements) {
        if node.name == "DualDialogue"
            || node.name == "Paragraph" && node.child("DualDialogue").is_some()
        {
            let mut members = Vec::new();
            script_nodes(node, &mut members, node.name == "DualDialogue");
            if !members.is_empty()
                && let Some(first) = paragraphs.next()
            {
                for _ in 1..members.len() {
                    paragraphs.next();
                }
                if !omitted {
                    // The main script buffer contains the two-character dual-dialogue
                    // placeholder, followed by its paragraph terminator.
                    locations.push((first.id, position, Cow::Borrowed("dd")));
                    position += 3;
                }
            }
        } else if node.name == "Paragraph"
            && let Some(paragraph) = paragraphs.next()
        {
            let placeholder = omitted_placeholder_text(node);
            if paragraph.kind == Element::SceneHeading
                || placeholder.is_some()
                || omitted && node.child("SceneProperties").is_some()
            {
                omitted = paragraph.omitted;
            } else if omitted {
                continue;
            }
            let value = if omitted {
                placeholder.map_or(Cow::Borrowed("Omitted"), |text| Cow::Owned(text.to_owned()))
            } else {
                Cow::Borrowed(paragraph.text.as_str())
            };
            let end = position + value.encode_utf16().count() + 1;
            locations.push((paragraph.id, position, value));
            position = end;
        }
    }
    locations
}

pub(super) fn anchor<'a>(
    locations: &'a Locations<'_>,
    offset: usize,
) -> Option<(Id, usize, usize, &'a str)> {
    let index = locations
        .partition_point(|(_, start, _)| *start <= offset)
        .checked_sub(1)?;
    let (id, start, value) = &locations[index];
    let relative = offset - start;
    (relative <= value.encode_utf16().count()).then_some((*id, *start, relative, value.as_ref()))
}

pub(super) fn index<'a>(locations: &'a Locations<'_>) -> BTreeMap<Id, (usize, &'a str)> {
    locations
        .iter()
        .map(|(id, start, text)| (*id, (*start, text.as_ref())))
        .collect()
}

pub(super) fn scalar_offset(text: &str, mut units: usize) -> Option<usize> {
    let mut offset = 0;
    for ch in text.chars() {
        if units == 0 {
            return Some(offset);
        }
        units = units.checked_sub(ch.len_utf16())?;
        offset += 1;
    }
    (units == 0).then_some(offset)
}

/// Remaps a UTF-16 offset through an edit using the original paragraph identity.
pub(super) fn remap(
    before: &Locations<'_>,
    after: &BTreeMap<Id, (usize, &str)>,
    offset: usize,
) -> Option<usize> {
    let (id, _, relative, old) = anchor(before, offset)?;
    scalar_offset(old, relative)?;
    let &(start, new) = after.get(&id)?;
    Some(start + translate_offset(old, new, relative))
}

fn translate_offset(old: &str, new: &str, offset: usize) -> usize {
    if old == new {
        return offset;
    }
    if let Some(offset) = translate_space_offset(old, new, offset) {
        return offset;
    }
    let prefix = old
        .chars()
        .zip(new.chars())
        .take_while(|(before, after)| before == after)
        .map(|(character, _)| character.len_utf16())
        .sum::<usize>();
    if offset < prefix {
        return offset;
    }
    let old_len = old.encode_utf16().count();
    let new_len = new.encode_utf16().count();
    let mut suffix = 0;
    for (before, after) in old.chars().rev().zip(new.chars().rev()) {
        if before != after || suffix + before.len_utf16() > old_len.min(new_len) - prefix {
            break;
        }
        suffix += before.len_utf16();
    }
    if offset >= old_len - suffix {
        new_len - (old_len - offset)
    } else {
        let limit = offset.min(new_len - suffix);
        let mut boundary = 0;
        for ch in new.chars() {
            if boundary + ch.len_utf16() > limit {
                break;
            }
            boundary += ch.len_utf16();
        }
        boundary
    }
}

// Sentence spacing can change several gaps in one paragraph. Map each gap so
// native selections, notes and production anchors stay on the same text.
fn translate_space_offset(old: &str, new: &str, offset: usize) -> Option<usize> {
    if old
        .chars()
        .filter(|&c| c != ' ')
        .ne(new.chars().filter(|&c| c != ' '))
    {
        return None;
    }
    let mut old = old.chars().peekable();
    let mut new = new.chars().peekable();
    let mut old_start = 0;
    let mut new_start = 0;
    loop {
        let old_spaces = std::iter::from_fn(|| old.next_if_eq(&' ')).count();
        let new_spaces = std::iter::from_fn(|| new.next_if_eq(&' ')).count();
        let old_end = old_start + old_spaces;
        let new_end = new_start + new_spaces;
        if offset == old_end {
            return Some(new_end);
        }
        if offset < old_end {
            return Some(new_start + (offset - old_start).min(new_spaces));
        }
        old_start = old_end + old.next()?.len_utf16();
        new_start = new_end + new.next()?.len_utf16();
    }
}
