//! Revision 6 fields carried by the Scrupulous extension when writing revision 5.
use super::{Child, Node, PARAGRAPH_SECTIONS, metadata_id};
use scrupulous_studio_doc::Id;
use std::collections::BTreeMap;

const ELEMENT: &str = "ScriptCraftFdx13";
const TABLE_SECTIONS: &[&str] = &["ScriptNavigatorPreferences", "Characters", "ScriptNotes"];
const VIEW_ATTRIBUTES: &[(&str, &str)] = &[
    ("Outlines", "StructureLines"),
    ("SceneNumberOptions", "AutoHideNumbersOnRight"),
];

pub(in crate::fdx) fn take(root: &mut Node) -> Option<Node> {
    let mut saved = None;
    root.children.retain_mut(|child| {
        if let Child::Element(node) = child
            && node.name == ELEMENT
        {
            if saved.is_none() && node.attr("Version") == Some("1") {
                saved = Some(std::mem::replace(node, Node::new(ELEMENT)));
            }
            false
        } else {
            true
        }
    });
    saved
}

pub(in crate::fdx) fn capture(root: &mut Node) -> Node {
    let mut saved = Node::new(ELEMENT);
    saved.set("Version", "1");
    for name in ["DocumentRef", "Navigator"] {
        if let Some(node) = root.child(name) {
            saved.put(node.clone());
        }
    }
    for &(name, key) in VIEW_ATTRIBUTES {
        if let Some(value) = root.child(name).and_then(|node| node.attr(key)) {
            let mut view = Node::new(name);
            view.set(key, value);
            saved.put(view);
        }
    }
    for &name in TABLE_SECTIONS {
        let Some(section) = root.child(name) else {
            continue;
        };
        let mut preferences = Node::new(name);
        if name == "ScriptNavigatorPreferences" {
            preferences.attrs.clone_from(&section.attrs);
        }
        for table in section
            .elements()
            .filter(|n| n.name == "TableColumnSettings")
        {
            let mut stored = table.clone();
            if shared_table(name, table) {
                stored.attrs.retain(|(key, _)| {
                    matches!(key.as_str(), "TableIdentifier" | "id" | "Filter" | "Label")
                });
                stored.children.clear();
            }
            preferences.children.push(Child::Element(stored));
        }
        if !preferences.children.is_empty() || !preferences.attrs.is_empty() {
            saved.put(preferences);
        }
    }
    let mut boards = Node::new("DisplayBoards");
    for board in root
        .child("DisplayBoards")
        .into_iter()
        .flat_map(Node::elements)
    {
        if let (Some(id), Some(lanes)) = (board.attr("Id"), board.child("Lanes")) {
            let mut entry = Node::new("DisplayBoard");
            entry.set("Id", id);
            entry.put(lanes.clone());
            boards.children.push(Child::Element(entry));
        }
    }
    if !boards.children.is_empty() {
        saved.put(boards);
    }
    let mut tab_keys = Node::new("TabKeys");
    for element in root.elements().filter(|n| n.name == "ElementSettings") {
        if let Some(kind) = element.attr("Type")
            && let Some(key) = element.child("Behavior").and_then(|n| n.attr("TabKey"))
            && !key.is_empty()
        {
            let mut entry = Node::new("TabKey");
            entry.set("Type", kind);
            entry.set("Value", key);
            tab_keys.children.push(Child::Element(entry));
        }
    }
    if !tab_keys.children.is_empty() {
        saved.put(tab_keys);
    }
    if let Some(content) = root.child("Content") {
        let mut refs = Node::new("ParagraphRefs");
        capture_refs(content, &mut refs);
        if !refs.children.is_empty() {
            saved.put(refs);
        }
    }
    let mut auxiliary = Node::new("AuxiliaryParagraphRefs");
    visit_auxiliary_paragraphs(root, |path, paragraph| {
        if paragraph.attr("id").is_none() && paragraph.attr("OutlineLevel").is_none() {
            return;
        }
        let mut entry = Node::new("Ref");
        entry.set("Path", metadata_id(path).to_string());
        entry.set("Signature", auxiliary_signature(paragraph));
        copy_attrs(paragraph, &mut entry, &["id", "OutlineLevel"]);
        auxiliary.children.push(Child::Element(entry));
    });
    if !auxiliary.children.is_empty() {
        saved.put(auxiliary);
    }
    saved
}

fn visit_auxiliary_paragraphs(root: &mut Node, mut visit: impl FnMut(&str, &mut Node)) {
    for section in root.elements_mut() {
        if section.name == "Content" {
            visit_scene_paragraphs(section, &mut visit);
        } else if PARAGRAPH_SECTIONS.contains(&section.name.as_str()) {
            let path = section.name.clone();
            visit_paragraphs(section, &path, &mut visit);
        }
    }
}

fn visit_scene_paragraphs(node: &mut Node, visit: &mut impl FnMut(&str, &mut Node)) {
    if let Some((id, scope)) = paragraph_key(node)
        && let Some(scene) = node
            .elements_mut()
            .find(|child| child.name == "SceneProperties")
    {
        visit_paragraphs(
            scene,
            &format!("Content/{id}/{scope}/SceneProperties"),
            visit,
        );
    }
    for child in node.elements_mut().filter(|child| {
        matches!(
            child.name.as_str(),
            "Paragraph" | "DualDialogue" | "OmittedScene"
        )
    }) {
        visit_scene_paragraphs(child, visit);
    }
}

fn visit_paragraphs(node: &mut Node, path: &str, visit: &mut impl FnMut(&str, &mut Node)) {
    if node.name == "Paragraph" {
        visit(path, node);
    }
    let mut positions = BTreeMap::<String, usize>::new();
    for child in node
        .elements_mut()
        .filter(|child| child.name == "Paragraph" || child.elements().next().is_some())
    {
        // Scene beats and boards have stable native keys. Ordinals distinguish
        // unkeyed siblings within the same element type.
        let anchor = child
            .attr("Id")
            .or_else(|| child.attr("Name"))
            .unwrap_or_default();
        let key = format!("{}:{}:{anchor}", child.name, anchor.len());
        let index = positions.entry(key.clone()).or_default();
        let path = format!("{path}/{key}/{index}");
        *index += 1;
        visit_paragraphs(child, &path, visit);
    }
}

fn auxiliary_signature(paragraph: &Node) -> String {
    let labels: Vec<_> = paragraph
        .elements()
        .filter(|child| child.name == "DynamicLabel")
        .map(|label| label.attr("Type"))
        .collect();
    // Only restore identity onto the same paragraph content. Run splitting and
    // font default changes during revision conversion do not change this match.
    metadata_id(&format!(
        "{:?}",
        (
            paragraph.attr("Type"),
            super::super::text(paragraph),
            labels
        )
    ))
    .to_string()
}

fn paragraph_key(node: &Node) -> Option<(Id, &'static str)> {
    if node.name != "Paragraph" {
        return None;
    }
    if let Some(group) = node.child("DualDialogue") {
        let first = group
            .elements()
            .find(|n| n.name == "Paragraph")
            .and_then(|n| n.attr("ScriptCraftId"))?
            .parse()
            .ok()?;
        return Some((first, "Dual"));
    }
    let scope = if node.child("OmittedScene").is_some() {
        "Omitted"
    } else {
        ""
    };
    Some((node.attr("ScriptCraftId")?.parse().ok()?, scope))
}

fn capture_refs(node: &Node, refs: &mut Node) {
    if let Some((id, scope)) = paragraph_key(node)
        && (node.attr("id").is_some() || node.attr("OutlineLevel").is_some())
    {
        let mut entry = Node::new("Ref");
        entry.set("Id", id.to_string());
        if !scope.is_empty() {
            entry.set("Scope", scope);
        }
        copy_attrs(node, &mut entry, &["id", "Type", "OutlineLevel"]);
        refs.children.push(Child::Element(entry));
    }
    for child in node.elements() {
        capture_refs(child, refs);
    }
}

fn shared_table(section: &str, table: &Node) -> bool {
    matches!(
        (section, table.attr("TableIdentifier")),
        (
            "ScriptNavigatorPreferences",
            Some("NavDynScenes" | "NavDynTags")
        ) | ("Characters", Some("NavDynCharacters"))
    )
}

fn copy_attrs(from: &Node, to: &mut Node, keys: &[&str]) {
    for key in keys {
        if let Some(value) = from.attr(key) {
            to.set(key, value);
        }
    }
}

pub(super) fn restore(root: &mut Node, saved: &Node) {
    let mut table_ids = BTreeMap::new();
    for section in root
        .elements_mut()
        .filter(|n| TABLE_SECTIONS.contains(&n.name.as_str()))
    {
        let Some(preferences) = saved.child(&section.name) else {
            continue;
        };
        if section.name == "ScriptNavigatorPreferences" {
            for (key, value) in &preferences.attrs {
                section.set(key, value);
            }
        }
        for saved_table in preferences
            .elements()
            .filter(|n| n.name == "TableColumnSettings")
        {
            let existing = section.elements_mut().find(|n| {
                n.name == "TableColumnSettings"
                    && n.attr("TableIdentifier") == saved_table.attr("TableIdentifier")
            });
            if let Some(table) = existing {
                if let (Some(old), Some(new)) = (table.attr("id"), saved_table.attr("id")) {
                    table_ids.insert(old.to_owned(), new);
                }
                if shared_table(&preferences.name, table) {
                    // Column widths and sort order may have changed in Final Draft 12.
                    copy_attrs(saved_table, table, &["id", "Filter", "Label"]);
                } else {
                    *table = saved_table.clone();
                }
            } else {
                section.children.push(Child::Element(saved_table.clone()));
            }
        }
    }
    if let Some(navigator) = saved.child("Navigator") {
        root.put(navigator.clone());
    } else if let Some(tabs) = root
        .elements_mut()
        .find(|n| n.name == "Navigator")
        .and_then(|navigator| navigator.elements_mut().find(|n| n.name == "Tabs"))
    {
        for tab in tabs.elements_mut().filter(|n| n.name == "Tab") {
            if let Some(id) = tab.attr("id").and_then(|id| table_ids.get(id)) {
                tab.set("id", *id);
            }
        }
    }
    for &(name, key) in VIEW_ATTRIBUTES {
        if let Some(view) = saved.child(name)
            && let Some(current) = root.elements_mut().find(|n| n.name == name)
        {
            copy_attrs(view, current, &[key]);
        }
    }
    if let Some(keys) = saved.child("TabKeys") {
        for element in root.elements_mut().filter(|n| n.name == "ElementSettings") {
            let kind = element.attr("Type");
            if let Some(key) = keys
                .elements()
                .find(|n| n.name == "TabKey" && n.attr("Type") == kind)
                .and_then(|n| n.attr("Value"))
                && let Some(behavior) = element.elements_mut().find(|n| n.name == "Behavior")
            {
                behavior.set("TabKey", key);
            }
        }
    }
    if let Some(boards) = root.elements_mut().find(|n| n.name == "DisplayBoards")
        && let Some(saved_boards) = saved.child("DisplayBoards")
    {
        for board in boards.elements_mut().filter(|n| n.name == "DisplayBoard") {
            if let Some(id) = board.attr("Id")
                && let Some(lanes) = saved_boards
                    .elements()
                    .find(|n| n.name == "DisplayBoard" && n.attr("Id") == Some(id))
                    .and_then(|n| n.child("Lanes"))
            {
                board.put(lanes.clone());
            }
        }
    }
    if let Some(content) = root.elements_mut().find(|n| n.name == "Content")
        && let Some(refs) = saved.child("ParagraphRefs")
    {
        let refs: BTreeMap<_, _> = refs
            .elements()
            .filter(|n| n.name == "Ref")
            .filter_map(|n| {
                Some((
                    (n.attr("Id")?.parse().ok()?, n.attr("Scope").unwrap_or("")),
                    n,
                ))
            })
            .collect();
        restore_refs(content, &refs);
    }
    if let Some(auxiliary) = saved.child("AuxiliaryParagraphRefs") {
        let refs: BTreeMap<_, _> = auxiliary
            .elements()
            .filter(|node| node.name == "Ref")
            .filter_map(|node| Some((node.attr("Path")?, node)))
            .collect();
        visit_auxiliary_paragraphs(root, |path, paragraph| {
            if let Some(entry) = refs.get(metadata_id(path).to_string().as_str())
                && entry.attr("Signature") == Some(auxiliary_signature(paragraph).as_str())
            {
                copy_attrs(entry, paragraph, &["id", "OutlineLevel"]);
            }
        });
    }
}

fn restore_refs(node: &mut Node, refs: &BTreeMap<(Id, &str), &Node>) {
    if let Some(saved) = paragraph_key(node).and_then(|key| refs.get(&key)) {
        copy_attrs(saved, node, &["id"]);
        if saved.attr("Type") == node.attr("Type") {
            copy_attrs(saved, node, &["OutlineLevel"]);
        }
    }
    for child in node.elements_mut() {
        restore_refs(child, refs);
    }
}
