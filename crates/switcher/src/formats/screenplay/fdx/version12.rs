//! Version 5 FDX output with revision 6-only fields removed or translated.
use super::{Child, Node, interchange};
use std::collections::BTreeMap;

pub(super) fn compact_body_runs(root: &mut Node, merge_runs: bool) {
    let formats: BTreeMap<_, _> = root
        .elements()
        .filter(|node| node.name == "ElementSettings")
        .filter_map(|node| {
            let spec = node.child("FontSpec")?;
            Some((
                node.attr("Type")?.to_owned(),
                (
                    spec.attr("Font")?.to_owned(),
                    spec.attr("Size")?.parse::<f32>().ok(),
                ),
            ))
        })
        .collect();
    if let Some(content) = root.elements_mut().find(|node| node.name == "Content") {
        compact_paragraphs(content, &formats, merge_runs);
    }
}

fn compact_paragraphs(
    node: &mut Node,
    formats: &BTreeMap<String, (String, Option<f32>)>,
    merge_runs: bool,
) {
    if node.name == "Paragraph"
        && let Some((font, size)) = node.attr("Type").and_then(|kind| formats.get(kind))
    {
        for run in node.elements_mut().filter(|node| node.name == "Text") {
            if run.attr("Font").is_some_and(|run_font| {
                run_font == font || font == "Courier Prime" && run_font == "Courier Final Draft"
            }) {
                run.remove("Font");
            }
            if run.attr("Font").is_none()
                && run
                    .attr("Size")
                    .and_then(|size| size.parse().ok())
                    .is_some_and(|run_size| *size == Some(run_size))
            {
                run.remove("Size");
            }
        }
        if merge_runs {
            merge_plain_runs(node);
        }
    }
    for child in node.elements_mut().filter(|node| {
        matches!(
            node.name.as_str(),
            "Paragraph" | "DualDialogue" | "OmittedScene"
        )
    }) {
        compact_paragraphs(child, formats, merge_runs);
    }
}

fn merge_plain_runs(paragraph: &mut Node) {
    let preserve_space = paragraph.attr("xml:space") == Some("preserve");
    let mut children = Vec::with_capacity(paragraph.children.len());
    let mut previous: Option<usize> = None;
    for child in std::mem::take(&mut paragraph.children) {
        match child {
            Child::Element(mut run)
                if run.name == "Text"
                    && run
                        .attrs
                        .iter()
                        .all(|(name, _)| matches!(name.as_str(), "Style" | "Font" | "Size"))
                    && run
                        .children
                        .iter()
                        .all(|child| matches!(child, Child::Text(_))) =>
            {
                if let Some(Child::Element(last)) = previous.and_then(|i| children.get_mut(i))
                    && last.attrs == run.attrs
                {
                    last.children.append(&mut run.children);
                } else {
                    previous = Some(children.len());
                    children.push(Child::Element(run));
                }
            }
            other => {
                if preserve_space
                    || !matches!(&other, Child::Text(value) if value.contains('\n') && value.trim().is_empty())
                {
                    previous = None;
                }
                children.push(other);
            }
        }
    }
    paragraph.children = children;
}

pub(super) fn finish_export(root: &mut Node, source_revision6: bool) -> usize {
    let mut dropped_outline_metadata = 0;
    split_navigator_preferences(root);
    if source_revision6 {
        restore_version5_outline_names(root);
        super::version13::remove_unused_sequence(root);
    }
    restore_version5_page_layout(root);
    remove_version6_note_table_preferences(root);
    root.children.retain(|child| {
        !matches!(child, Child::Element(node) if matches!(node.name.as_str(), "DocumentRef" | "Navigator" | "ScriptNavigatorPreferences"))
    });

    if let Some(outlines) = root.elements_mut().find(|node| node.name == "Outlines") {
        let visible = match outlines.attr("Paragraphs") {
            Some("Hide") => Some("Yes"),
            Some("Show") => Some("No"),
            _ => None,
        };
        outlines.remove("Paragraphs");
        outlines.remove("StructureLines");
        if let Some(hidden) = visible {
            outlines.set("Hidden", hidden);
        }
    }

    for section in root.elements_mut() {
        match section.name.as_str() {
            "ElementSettings" => {
                let kind = section.attr("Type").unwrap_or_default().to_owned();
                for setting in section.elements_mut() {
                    match setting.name.as_str() {
                        "ParagraphSpec" => setting.remove("Type"),
                        "Behavior" => {
                            setting.remove("TabKey");
                            if kind == "Outline Body" {
                                setting.set("PaginateAs", "Outline Body");
                            } else if matches!(
                                kind.as_str(),
                                "Outline 1" | "Outline 2" | "Outline 3" | "Outline 4"
                            ) {
                                setting.set("PaginateAs", "Outline 1");
                            } else if setting.attr("PaginateAs") == Some("Outline") {
                                // Note is a synopsis in version 13; map it to the version 12
                                // synopsis behavior so importing the downgraded file keeps it.
                                setting.set(
                                    "PaginateAs",
                                    if kind == "Note" {
                                        "Outline Body"
                                    } else {
                                        "Outline 1"
                                    },
                                );
                            } else if setting.attr("PaginateAs").is_none_or(str::is_empty)
                                && matches!(kind.as_str(), "Shot" | "Lyrics")
                            {
                                // Revision 6 leaves these standard elements' pagination
                                // unset; revision 5 stores their explicit element names.
                                setting.set("PaginateAs", &kind);
                            }
                        }
                        "Outline" if source_revision6 => {
                            let level = match (kind.as_str(), setting.attr("Level")) {
                                ("Outline 1", Some("7")) => Some("4"),
                                ("Outline 2", Some("5")) => Some("3"),
                                ("Outline 3", Some("3")) => Some("2"),
                                ("New Act" | "End of Act", Some("6")) => Some("4"),
                                _ => None,
                            };
                            if let Some(level) = level {
                                setting.set("Level", level);
                            }
                        }
                        _ => {}
                    }
                }
            }
            "SceneNumberOptions" => section.remove("AutoHideNumbersOnRight"),
            "DisplayBoards" => {
                for board in section
                    .elements_mut()
                    .filter(|node| node.name == "DisplayBoard")
                {
                    if board.attr("Type") == Some("StoryMap")
                        && board.attr("Height") == Some("90")
                        && board.child("Lanes").is_some()
                    {
                        board.set("Height", "76");
                    }
                    dropped_outline_metadata += board
                        .child("Lanes")
                        .into_iter()
                        .flat_map(Node::elements)
                        .filter(|node| node.name == "Lane")
                        .count();
                    board.children.retain(
                        |child| !matches!(child, Child::Element(node) if node.name == "Lanes"),
                    );
                }
            }
            _ => {}
        }
    }

    strip_revision6_paragraph_fields(root, &mut dropped_outline_metadata);
    root.set("Version", "5");
    dropped_outline_metadata
}

fn restore_version5_page_layout(root: &mut Node) {
    if let Some(layout) = root.elements_mut().find(|node| node.name == "PageLayout") {
        // Final Draft 12 stores the default page colors explicitly. Preserve
        // authored colors when downgrading a version 12 document.
        if layout.attr("BackgroundColor").is_none() {
            layout.set("BackgroundColor", "#FFFFFFFFFFFF");
        }
        if layout.attr("ForegroundColor").is_none() {
            layout.set("ForegroundColor", "#000000000000");
        }
    }
}

fn remove_version6_note_table_preferences(root: &mut Node) {
    if let Some(notes) = root.elements_mut().find(|node| node.name == "ScriptNotes") {
        notes.children.retain(
            |child| !matches!(child, Child::Element(node) if node.name == "TableColumnSettings"),
        );
    }
}

fn restore_version5_outline_names(root: &mut Node) {
    for (new, old) in [("Summary", "Outline Body"), ("Note", "Outline 4")] {
        let defined = root
            .elements()
            .any(|node| node.name == "ElementSettings" && node.attr("Type") == Some(new));
        let legacy_defined = root
            .elements()
            .any(|node| node.name == "ElementSettings" && node.attr("Type") == Some(old));
        if !defined || legacy_defined || interchange::uses_paragraph_type(root, new) {
            continue;
        }
        interchange::rename_element_type(root, new, old);
        if old == "Outline 4"
            && let Some(behavior) = root
                .elements_mut()
                .find(|node| node.name == "ElementSettings" && node.attr("Type") == Some(old))
                .and_then(|settings| settings.elements_mut().find(|node| node.name == "Behavior"))
        {
            behavior.set("PaginateAs", "Outline 1");
        }
    }
}

fn split_navigator_preferences(root: &mut Node) {
    let Some(source) = root.child("ScriptNavigatorPreferences").cloned() else {
        return;
    };
    let scene_table = source
        .elements()
        .find(|node| {
            node.name == "TableColumnSettings"
                && node.attr("TableIdentifier") == Some("NavDynScenes")
        })
        .cloned();
    let tag_table = source
        .elements()
        .find(|node| {
            node.name == "TableColumnSettings" && node.attr("TableIdentifier") == Some("NavDynTags")
        })
        .cloned();
    let index = root
        .children
        .iter()
        .position(|child| matches!(child, Child::Element(node) if node.name == "ScriptNavigatorPreferences"))
        .unwrap_or(root.children.len());
    root.children.retain(|child| {
        !matches!(child, Child::Element(node) if matches!(node.name.as_str(), "ScriptNavigatorPreferences" | "SceneNavigatorPreferences" | "TagsNavigatorPreferences"))
    });

    let mut scene_preferences = Node::new("SceneNavigatorPreferences");
    if let Some(mut table) = scene_table {
        table
            .attrs
            .retain(|(name, _)| !matches!(name.as_str(), "id" | "Label" | "Filter"));
        scene_preferences.put(table);
    }
    let mut tag_preferences = Node::new("TagsNavigatorPreferences");
    if let Some(table) = tag_table {
        for name in ["IsSortAscending", "SortColumn"] {
            if let Some(value) = table.attr(name) {
                tag_preferences.set(name, value);
            }
        }
        for column in table.elements().filter(|node| node.name == "Column") {
            tag_preferences
                .children
                .push(Child::Element(column.clone()));
        }
    }

    let index = index.min(root.children.len());
    root.children
        .insert(index, Child::Element(scene_preferences));
    root.children
        .insert(index + 1, Child::Element(tag_preferences));
}

fn strip_revision6_paragraph_fields(node: &mut Node, dropped_outline_metadata: &mut usize) {
    if node.name == "Paragraph" {
        node.remove("id");
        if node.attr("OutlineLevel").is_some() {
            *dropped_outline_metadata += 1;
            node.remove("OutlineLevel");
        }
    }
    if node.name == "TableColumnSettings" {
        node.remove("id");
        node.remove("Filter");
        node.remove("Label");
    }
    for child in node.elements_mut() {
        strip_revision6_paragraph_fields(child, dropped_outline_metadata);
    }
}
