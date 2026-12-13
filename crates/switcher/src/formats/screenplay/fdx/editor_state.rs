//! Final Draft's document-level selection uses offsets into the UTF-16 script buffer.
use super::{FdxIssue, Node, issue, positions};
use positions::Locations;
use scrupulous_studio_doc::{Document, SavedCursorPosition};

fn selection(root: &Node) -> Option<(usize, usize)> {
    let (start, end) = root
        .child("TextState")?
        .attr("Selection")?
        .split_once(',')?;
    let start = start.trim().parse().ok()?;
    let end = end.trim().parse().ok()?;
    (start <= end).then_some((start, end))
}

pub(super) fn has_selection(root: &Node) -> bool {
    selection(root).is_some_and(|range| range != (0, 0))
}

fn cursor(entries: &Locations<'_>, offset: usize) -> Option<SavedCursorPosition> {
    let (paragraph, _, relative, value) = positions::anchor(entries, offset)?;
    let offset = positions::scalar_offset(value, relative)?;
    Some(SavedCursorPosition { paragraph, offset })
}

pub(super) fn read(root: &Node, document: &mut Document, issues: &mut Vec<FdxIssue>) {
    match root
        .child("PageLayout")
        .and_then(|layout| layout.attr("UsesSmartQuotes"))
    {
        Some("Yes") => document.writer_preferences.smart_quotes = true,
        Some("No") => document.writer_preferences.smart_quotes = false,
        _ => {}
    }
    if root
        .child("TextState")
        .and_then(|state| state.attr("Selection"))
        .is_none()
    {
        return;
    }
    // Final Draft writes 0,0 for a default selection (including an empty script).
    let range = selection(root);
    if range == Some((0, 0)) {
        return;
    }
    let entries = positions::locations(root.child("Content"), &document.paragraphs);
    if let Some((start, end)) = range
        && cursor(&entries, end).is_some()
        && let Some(mut position) = cursor(&entries, start)
        && let Some(paragraph) = document.paragraph(position.paragraph)
    {
        position.offset = position.offset.min(paragraph.text.chars().count());
        document.saved_cursor_position = Some(position);
    } else {
        issues.push(issue(
            "invalid_fdx_text_selection",
            "warning",
            "Ignored a Final Draft text selection with invalid UTF-16 offsets.",
            1,
            None,
        ));
    }
}

fn set_selection(root: &mut Node, start: usize, end: usize) {
    if selection(root) == Some((start, end)) {
        return;
    }
    if let Some(state) = root.elements_mut().find(|node| node.name == "TextState") {
        state.set("Selection", format!("{start},{end}"));
    } else {
        let mut state = Node::new("TextState");
        state.set("Scaling", "100");
        state.set("Selection", format!("{start},{end}"));
        state.set("ShowInvisibles", "No");
        root.put(state);
    }
}

pub(super) fn write(
    root: &mut Node,
    document: &Document,
    before: &Locations<'_>,
    after: &Locations<'_>,
) {
    if !document.writer_preferences.save_cursor_position {
        set_selection(root, 0, 0);
        return;
    }
    let native = selection(root);
    let current = document.saved_cursor_position;
    if let Some((start, end)) = native.filter(|range| *range != (0, 0))
        && let Some(anchor) = cursor(before, start)
        && current == Some(anchor)
        && cursor(before, end).is_some()
    {
        let after_index = positions::index(after);
        if let Some(start) = positions::remap(before, &after_index, start) {
            let end = positions::remap(before, &after_index, end).unwrap_or(start);
            set_selection(root, start, end.max(start));
            return;
        }
    }
    if let Some(current) = current {
        let offset = after
            .iter()
            .find(|(id, _, _)| *id == current.paragraph)
            .map(|(_, start, text)| {
                start
                    + text
                        .chars()
                        .take(current.offset)
                        .map(char::len_utf16)
                        .sum::<usize>()
            })
            .unwrap_or(0);
        set_selection(root, offset, offset);
    } else {
        set_selection(root, 0, 0);
    }
}

pub(super) fn relocate(
    root: &mut Node,
    saved_cursor: &mut Option<SavedCursorPosition>,
    before: &Locations<'_>,
    after: &Locations<'_>,
) {
    let Some((start, end)) = selection(root).filter(|range| *range != (0, 0)) else {
        return;
    };
    if cursor(before, start).is_none() || cursor(before, end).is_none() {
        return;
    }
    let after_index = positions::index(after);
    if let Some(new_start) = positions::remap(before, &after_index, start) {
        let new_end = positions::remap(before, &after_index, end).unwrap_or(new_start);
        if *saved_cursor == cursor(before, start) {
            *saved_cursor = cursor(after, new_start);
        }
        set_selection(root, new_start, new_end.max(new_start));
    }
}
