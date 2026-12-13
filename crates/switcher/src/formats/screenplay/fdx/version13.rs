//! Revision 6 document identity, layout, and navigator metadata.
pub(super) mod metadata;
use super::{
    Child, Node,
    interchange::{self, metadata_id},
};
use scrupulous_studio_doc::{Document, ElementDefinition, ElementOutline, Id};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::{SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

pub(super) const REVISION: &str = "6";
const OUTLINE_PRESETS: [&str; 3] = ["Summary", "Note", "Sequence"];
const PARAGRAPH_SECTIONS: &[&str] = &[
    "Content",
    "TitlePage",
    "HeaderAndFooter",
    "Watermarking",
    "ScriptNotes",
    "UnanchoredScriptNotes",
    "DisplayBoards",
    "Outlines",
    "AltCollection",
];

pub(super) fn complete_import_presets(root: &mut Node) {
    let mut paragraphs = Vec::new();
    if let Some(content) = root.child("Content") {
        super::script_nodes(content, &mut paragraphs, false);
    }
    let missing_presets: Vec<_> = OUTLINE_PRESETS
        .into_iter()
        .filter(|&name| {
            !has_element(root, name)
                && paragraphs
                    .iter()
                    .any(|(node, _)| node.attr("Type") == Some(name))
        })
        .collect();
    for name in missing_presets {
        insert_element(root, native_outline_preset(name));
    }
}

pub(super) fn page_goal(root: &Node) -> Option<usize> {
    root.child("TargetScriptLength")?
        .text()
        .trim()
        .parse::<usize>()
        .ok()
        .filter(|&pages| pages > 0)
}

pub(super) fn read_element_outline(node: &Node) -> Option<ElementOutline> {
    let level = node.attr("Level")?.parse().ok()?;
    let can_hide = match node.attr("CanHide")? {
        "Yes" => true,
        "No" => false,
        _ => return None,
    };
    Some(ElementOutline { level, can_hide })
}

pub(super) fn write_element_outline(
    element: &mut Node,
    outline: Option<ElementOutline>,
    baseline: Option<ElementOutline>,
) {
    if outline == baseline {
        return;
    }
    let mut node = element
        .child("Outline")
        .cloned()
        .unwrap_or_else(|| Node::new("Outline"));
    if let Some(outline) = outline {
        if baseline.is_none_or(|previous| previous.level != outline.level) {
            node.set("Level", outline.level.to_string());
        }
        if baseline.is_none_or(|previous| previous.can_hide != outline.can_hide) {
            node.set("CanHide", if outline.can_hide { "Yes" } else { "No" });
        }
    } else {
        node.remove("Level");
        node.remove("CanHide");
    }
    if node.attrs.is_empty() && node.children.is_empty() {
        element
            .children
            .retain(|child| !matches!(child, Child::Element(node) if node.name == "Outline"));
    } else {
        element.put(node);
    }
}

pub(super) fn element_layout_changed(
    current: &[ElementDefinition],
    previous: &[ElementDefinition],
) -> bool {
    current.len() != previous.len()
        || current
            .iter()
            .zip(previous)
            .any(|(current, previous)| !current.eq_ignoring_outline(previous))
}

pub(super) fn finish_export(
    root: &mut Node,
    document: &Document,
    source_revision6: bool,
    store_bindings: bool,
    old_definitions: &[ElementDefinition],
    retained_metadata: Option<&Node>,
) -> BTreeMap<String, Id> {
    let mut reference = root
        .child("DocumentRef")
        .or_else(|| retained_metadata.and_then(|saved| saved.child("DocumentRef")))
        .cloned()
        .unwrap_or_else(|| Node::new("DocumentRef"));
    if reference.attr("id").is_none_or(str::is_empty) {
        reference.set("id", Uuid::new_v4().to_string());
    }
    if reference.attr("DateTime").is_none_or(str::is_empty) {
        reference.set("DateTime", timestamp());
    }
    let namespace = reference.attr("id").unwrap_or_default().to_owned();
    put_before(root, reference, "Content");

    complete_navigator(root, &namespace);
    let mut available_types = 128usize.saturating_sub(document.element_definitions.len());
    if !source_revision6 {
        upgrade_outline_elements(root, &mut available_types);
    }
    if document.fdx_source.is_none() {
        complete_new_template(root, document, &mut available_types);
    } else if !source_revision6 && available_types > 0 && !has_element(root, "Sequence") {
        insert_element(root, native_outline_preset("Sequence"));
    }
    let level_changes = if source_revision6 {
        old_definitions
            .iter()
            .filter_map(|old| {
                let before = old.outline?.level;
                let after = document.element_definition(&old.name)?.outline?.level;
                (before != after).then_some((old.name.as_str(), (before, after)))
            })
            .collect()
    } else {
        BTreeMap::new()
    };
    complete_outlines(root, &namespace, source_revision6, &level_changes);
    if let Some(saved) = retained_metadata {
        metadata::restore(root, saved);
    }

    let element_fonts = root
        .elements()
        .filter(|node| node.name == "ElementSettings")
        .filter_map(|node| {
            let kind = node.attr("Type")?;
            let font = node.child("FontSpec")?.attr("Font")?;
            (!matches!(font, "" | "Courier Prime")).then(|| (kind.to_owned(), font.to_owned()))
        })
        .collect();
    let mut ids = ParagraphIds {
        namespace: &namespace,
        reserved: BTreeSet::new(),
        claimed: BTreeSet::new(),
        bindings: store_bindings.then(BTreeMap::new),
        element_fonts,
    };
    collect_paragraph_ids(root, &mut ids.reserved);
    for section in root
        .elements_mut()
        .filter(|section| PARAGRAPH_SECTIONS.contains(&section.name.as_str()))
    {
        let path = format!("{namespace}/{}", section.name);
        ids.complete(section, &path, None);
    }
    ids.bindings.unwrap_or_default()
}

fn timestamp() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let (year, month, day) = crate::utc_date_parts(seconds / 86_400);
    let hour = seconds / 3_600 % 24;
    let minute = seconds / 60 % 60;
    let second = seconds % 60;
    format!("{year:04}{month:02}{day:02}T{hour:02}{minute:02}{second:02}")
}

fn put_before(parent: &mut Node, node: Node, before: &str) {
    if parent.child(&node.name).is_some() {
        parent.put(node);
    } else {
        let index = parent
            .children
            .iter()
            .position(|child| matches!(child, Child::Element(other) if other.name == before))
            .unwrap_or(parent.children.len());
        parent.children.insert(index, Child::Element(node));
    }
}

fn complete_table(
    parent: &mut Node,
    mut fallback: Node,
    namespace: &str,
    identifier: &str,
    label: &str,
    sort: &str,
) -> String {
    let index = parent.children.iter().position(|child| {
        matches!(child, Child::Element(table) if table.name == "TableColumnSettings"
            && table.attr("TableIdentifier") == Some(identifier))
    });
    let index = index.unwrap_or_else(|| {
        fallback.name = "TableColumnSettings".into();
        fallback.set("TableIdentifier", identifier);
        parent.children.insert(0, Child::Element(fallback));
        0
    });
    let Child::Element(table) = &mut parent.children[index] else {
        return String::new();
    };
    for (key, value) in [
        ("Label", label),
        ("Filter", ""),
        ("IsSortAscending", "Yes"),
        ("SortColumn", sort),
    ] {
        fill(table, key, value);
    }
    if table.attr("id").is_none_or(str::is_empty) {
        table.set(
            "id",
            metadata_id(&format!("{namespace}/{identifier}")).to_string(),
        );
    }
    table.attr("id").unwrap_or_default().to_owned()
}

fn complete_navigator(root: &mut Node, namespace: &str) {
    let mut preferences = root
        .child("ScriptNavigatorPreferences")
        .cloned()
        .unwrap_or_else(|| Node::new("ScriptNavigatorPreferences"));
    let scenes = root
        .child("SceneNavigatorPreferences")
        .and_then(|node| node.child("TableColumnSettings"))
        .cloned()
        .unwrap_or_else(|| Node::new("TableColumnSettings"));
    let tags = root
        .child("TagsNavigatorPreferences")
        .cloned()
        .unwrap_or_else(|| Node::new("TableColumnSettings"));
    let tags_id = complete_table(&mut preferences, tags, namespace, "NavDynTags", "", "Order");
    let scenes_id = complete_table(
        &mut preferences,
        scenes,
        namespace,
        "NavDynScenes",
        "Scenes",
        "",
    );
    put_before(root, preferences, "AltCollection");
    root.children.retain(|child| {
        !matches!(child, Child::Element(node) if matches!(node.name.as_str(), "SceneNavigatorPreferences" | "TagsNavigatorPreferences"))
    });

    let mut characters = root
        .child("Characters")
        .cloned()
        .unwrap_or_else(|| Node::new("Characters"));
    let characters_id = complete_table(
        &mut characters,
        Node::new("TableColumnSettings"),
        namespace,
        "NavDynCharacters",
        "",
        "Character",
    );
    root.put(characters);

    let mut notes = root
        .child("ScriptNotes")
        .cloned()
        .unwrap_or_else(|| Node::new("ScriptNotes"));
    let mut columns = Node::new("TableColumnSettings");
    for (name, width) in [
        ("Order", "65"),
        ("Page", "0"),
        ("Title", "250"),
        ("Note", "250"),
        ("Color", "63"),
        ("Type", "90"),
    ] {
        let mut column = Node::new("Column");
        column.set("Width", width);
        column.children.push(Child::Text(name.into()));
        columns.children.push(Child::Element(column));
    }
    let notes_id = complete_table(
        &mut notes,
        columns,
        namespace,
        "NavDynScriptNotes",
        "",
        "Order",
    );
    put_before(root, notes, "Images");

    let mut navigator = root
        .child("Navigator")
        .cloned()
        .unwrap_or_else(|| Node::new("Navigator"));
    if navigator.child("Tabs").is_none() {
        let mut tabs = Node::new("Tabs");
        for id in [scenes_id, tags_id, characters_id, notes_id] {
            let mut tab = Node::new("Tab");
            tab.set("id", id);
            tabs.children.push(Child::Element(tab));
        }
        navigator.put(tabs);
        put_before(root, navigator, "Images");
    }
}

fn has_element(root: &Node, name: &str) -> bool {
    root.elements()
        .any(|node| node.name == "ElementSettings" && node.attr("Type") == Some(name))
}

fn insert_element(root: &mut Node, element: Node) {
    let index = root
        .children
        .iter()
        .rposition(|child| matches!(child, Child::Element(node) if node.name == "ElementSettings"))
        .map_or_else(
            || {
                root.children
                    .iter()
                    .position(
                        |child| matches!(child, Child::Element(node) if node.name == "TitlePage"),
                    )
                    .unwrap_or(root.children.len())
            },
            |index| index + 1,
        );
    root.children.insert(index, Child::Element(element));
}

fn upgrade_outline_elements(root: &mut Node, available_types: &mut usize) {
    // Keep legacy outline types when the script contains authored paragraphs of that type.
    // In an unused stock template, use the names supplied by Final Draft 13.
    for (old, new) in [("Outline Body", "Summary"), ("Outline 4", "Note")] {
        if *available_types > 0
            && has_element(root, old)
            && !has_element(root, new)
            && !interchange::uses_paragraph_type(root, old)
        {
            interchange::rename_element_type(root, old, new);
            // Older built-ins are also available in the editor, so importing the
            // renamed settings will add this definition to the model.
            *available_types -= 1;
        }
    }
}

fn complete_new_template(root: &mut Node, document: &Document, available_types: &mut usize) {
    let stock = scrupulous_studio_doc::standard_elements();
    for (name, legacy) in [
        ("Summary", Some("Outline Body")),
        ("Note", Some("Outline 4")),
        ("Sequence", None),
    ] {
        if document.element_definition(name).is_some() {
            continue;
        }
        let existing = root.children.iter().position(|child| {
            matches!(child, Child::Element(node) if node.name == "ElementSettings" && node.attr("Type") == Some(name))
        });
        if let Some(index) = existing {
            // Retain the old element's authored layout when its name was migrated.
            if legacy.is_some_and(|legacy| {
                document.element_definition(legacy) == stock.iter().find(|d| d.name == legacy)
            }) {
                root.children[index] = Child::Element(native_outline_preset(name));
            }
        } else if *available_types > 0 {
            insert_element(root, native_outline_preset(name));
            *available_types -= 1;
        }
    }
}

pub(super) fn remove_unused_sequence(root: &mut Node) {
    fn references_sequence(node: &Node) -> bool {
        let attributes: &[&str] = match node.name.as_str() {
            "Paragraph" => &["Type"],
            "Behavior" => &["ReturnKey", "TabKey"],
            "Macro" | "ActivateIn" => &["Element"],
            _ => &[],
        };
        attributes
            .iter()
            .any(|key| node.attr(key) == Some("Sequence"))
            || node.elements().any(references_sequence)
    }

    if references_sequence(root) {
        return;
    }

    fn matches_preset(actual: &Node, preset: &Node) -> bool {
        actual.name == preset.name
            && actual.attrs.len() == preset.attrs.len()
            && preset
                .attrs
                .iter()
                .all(|(key, value)| actual.attr(key) == Some(value))
            && actual
                .children
                .iter()
                .all(|child| matches!(child, Child::Element(_) | Child::Text(_)))
            && actual.text().trim().is_empty()
            && actual.elements().count() == preset.elements().count()
            && actual
                .elements()
                .zip(preset.elements())
                .all(|(a, b)| matches_preset(a, b))
    }

    let mut preset = native_outline_preset("Sequence");
    if let Some(font) = preset.elements_mut().find(|node| node.name == "FontSpec") {
        interchange::fill_font_spec(font);
    }
    root.children.retain(|child| {
        !matches!(child, Child::Element(node) if node.name == "ElementSettings" && node.attr("Type") == Some("Sequence") && matches_preset(node, &preset))
    });
}

fn native_outline_preset(name: &str) -> Node {
    let (font, style, left, before, paginate, next, mac, windows, can_hide, level) = match name {
        "Summary" => (
            "Courier Prime",
            "HiddenText",
            "1.25",
            "0",
            "Outline Body",
            "Summary",
            "Ctrl+0",
            "Ctrl+0",
            "Yes",
            "0",
        ),
        "Note" => (
            "Courier Prime",
            "HiddenText",
            "1.75",
            "12",
            "Outline",
            "Summary",
            "Ctrl+4",
            "Ctrl+4",
            "Yes",
            "1",
        ),
        _ => (
            "Courier Final Draft",
            "Bold+Underline+AllCaps",
            "1.25",
            "24",
            "Scene Heading",
            "Scene Heading",
            "Ctrl+8",
            "Shift+8",
            "No",
            "4",
        ),
    };
    fn part(tag: &str, attrs: &[(&str, &str)]) -> Node {
        let mut node = Node::new(tag);
        for &(key, value) in attrs {
            node.set(key, value);
        }
        node
    }
    let mut element = part("ElementSettings", &[("Type", name)]);
    element.put(part(
        "FontSpec",
        &[
            ("AdornmentStyle", "0"),
            ("Font", font),
            ("RevisionID", "0"),
            ("Size", "12"),
            ("Style", style),
        ],
    ));
    element.put(part(
        "ParagraphSpec",
        &[
            ("Alignment", "Left"),
            ("FirstIndent", "0.00"),
            ("Leading", "Regular"),
            ("LeftIndent", left),
            ("RightIndent", "7.50"),
            ("SpaceBefore", before),
            ("Spacing", "1"),
            ("StartsNewPage", "No"),
            ("Type", name),
        ],
    ));
    element.put(part(
        "Behavior",
        &[
            ("PaginateAs", paginate),
            ("ReturnKey", next),
            ("Shortcut", mac),
            ("TabKey", ""),
            ("WinShortcut", windows),
        ],
    ));
    element.put(part("Outline", &[("CanHide", can_hide), ("Level", level)]));
    element
}

fn complete_outlines(
    root: &mut Node,
    namespace: &str,
    source_revision6: bool,
    level_changes: &BTreeMap<&str, (u8, u8)>,
) {
    let mut outlines = root
        .child("Outlines")
        .cloned()
        .unwrap_or_else(|| Node::new("Outlines"));
    let paragraphs = if outlines.attr("Hidden") == Some("Yes") {
        "Hide"
    } else {
        "Show"
    };
    fill(&mut outlines, "Paragraphs", paragraphs);
    fill(&mut outlines, "StructureLines", "Hide");
    outlines.remove("Hidden");
    root.put(outlines);

    let levels: BTreeMap<_, _> = root
        .elements_mut()
        .filter(|node| node.name == "ElementSettings")
        .filter_map(|node| {
            let kind = node.attr("Type")?.to_owned();
            for setting in node.elements_mut() {
                match setting.name.as_str() {
                    "ParagraphSpec" => fill(setting, "Type", &kind),
                    "Behavior" => {
                        fill(setting, "TabKey", "");
                        if !source_revision6
                            && matches!(
                                kind.as_str(),
                                "Outline 1" | "Outline 2" | "Outline 3" | "Outline 4" | "Note"
                            )
                            && setting.attr("PaginateAs") == Some("Outline 1")
                        {
                            setting.set("PaginateAs", "Outline");
                        }
                        if !source_revision6
                            && matches!(kind.as_str(), "Shot" | "Lyrics")
                            && setting.attr("PaginateAs") == Some(kind.as_str())
                        {
                            setting.set("PaginateAs", "");
                        }
                    }
                    "Outline" if !source_revision6 => {
                        // Upgrade the built-in outline levels used by revision 5.
                        let level = match (kind.as_str(), setting.attr("Level")) {
                            ("Outline 1", Some("4")) => Some("7"),
                            ("Outline 2", Some("3")) => Some("5"),
                            ("Outline 3", Some("2")) => Some("3"),
                            ("New Act" | "End of Act", Some("4")) => Some("6"),
                            _ => None,
                        };
                        if let Some(level) = level {
                            setting.set("Level", level);
                        }
                    }
                    _ => {}
                }
            }
            let level = node.child("Outline")?.attr("Level")?.to_owned();
            Some((kind, level))
        })
        .collect();

    for section in root.elements_mut() {
        match section.name.as_str() {
            "SceneNumberOptions" => fill(section, "AutoHideNumbersOnRight", "No"),
            "DisplayBoards" => {
                for (index, board) in section
                    .elements_mut()
                    .filter(|node| node.attr("Type") == Some("StoryMap"))
                    .enumerate()
                {
                    if let Some(lanes) = board.elements_mut().find(|child| child.name == "Lanes") {
                        for lane in lanes.elements_mut().filter(|child| child.name == "Lane") {
                            if let Some(&(before, after)) =
                                lane.attr("Type").and_then(|name| level_changes.get(name))
                                && lane.attr("Level").and_then(|level| level.parse().ok())
                                    == Some(before)
                            {
                                lane.set("Level", after.to_string());
                            }
                        }
                        continue;
                    }
                    let board_id = board
                        .attr("Id")
                        .map(str::to_owned)
                        .unwrap_or_else(|| index.to_string());
                    let mut lanes = Node::new("Lanes");
                    for kind in ["Outline 1", "Outline 2"] {
                        let Some(level) = levels.get(kind) else {
                            continue;
                        };
                        let mut lane = Node::new("Lane");
                        lane.set(
                            "Id",
                            metadata_id(&format!("{namespace}/StoryMap/{board_id}/{kind}"))
                                .to_string(),
                        );
                        lane.set("Label", kind);
                        lane.set("Level", level);
                        lane.set("Type", kind);
                        lanes.children.push(Child::Element(lane));
                    }
                    if !lanes.children.is_empty() {
                        if board.attr("Height") == Some("76") {
                            board.set("Height", "90");
                        }
                        board.put(lanes);
                    }
                }
            }
            _ => {}
        }
    }
}

fn fill(node: &mut Node, name: &str, value: &str) {
    if node.attr(name).is_none() {
        node.set(name, value);
    }
}

pub(super) fn duplicate_paragraph_ids(root: &Node) -> usize {
    let mut ids = BTreeSet::new();
    root.elements()
        .filter(|section| PARAGRAPH_SECTIONS.contains(&section.name.as_str()))
        .map(|section| collect_paragraph_ids(section, &mut ids))
        .sum()
}

fn collect_paragraph_ids(node: &Node, ids: &mut BTreeSet<String>) -> usize {
    let mut duplicates = usize::from(
        node.name == "Paragraph"
            && node
                .attr("id")
                .is_some_and(|id| !id.is_empty() && !ids.insert(id.to_owned())),
    );
    for child in node.elements() {
        duplicates += collect_paragraph_ids(child, ids);
    }
    duplicates
}

struct ParagraphIds<'a> {
    namespace: &'a str,
    reserved: BTreeSet<String>,
    claimed: BTreeSet<String>,
    bindings: Option<BTreeMap<String, Id>>,
    element_fonts: BTreeMap<String, String>,
}

impl ParagraphIds<'_> {
    fn complete(&mut self, node: &mut Node, path: &str, mut outline_level: Option<&str>) {
        match node.name.as_str() {
            "HeaderAndFooter" | "TitlePage" | "DynamicContent" => outline_level = Some("1"),
            "SceneArcBeats" => outline_level = Some("0"),
            _ => {}
        }

        let scope;
        let mut scope_ref = path;
        if node.name == "Paragraph" {
            let script_id = node
                .attr("ScriptCraftId")
                .and_then(|id| id.parse::<Id>().ok());
            let placeholder = node.child("OmittedScene").is_some();
            let available = node
                .attr("id")
                .is_some_and(|id| !id.is_empty() && self.claimed.insert(id.to_owned()));
            if !available {
                let key = match script_id {
                    Some(id) if placeholder => format!("{}/omitted/{id}", self.namespace),
                    Some(id) => format!("{}/body/{id}", self.namespace),
                    None => path.to_owned(),
                };
                for salt in 0.. {
                    let id = metadata_id(&format!("{key}/{salt}")).to_string();
                    if self.reserved.insert(id.clone()) {
                        self.claimed.insert(id.clone());
                        node.set("id", id);
                        break;
                    }
                }
            }
            let uuid = node.attr("id").unwrap_or_default().to_owned();
            if let Some(id) = script_id {
                if !placeholder && let Some(bindings) = &mut self.bindings {
                    bindings.insert(uuid.clone(), id);
                }
                let font = node
                    .attr("Type")
                    .and_then(|kind| self.element_fonts.get(kind))
                    .map_or("Courier Final Draft", String::as_str);
                for run in node.elements_mut().filter(|child| child.name == "Text") {
                    fill(run, "Font", font);
                }
            }
            if let Some(level) = outline_level {
                fill(node, "OutlineLevel", level);
            }
            scope = uuid;
            scope_ref = &scope;
        }

        for (index, child) in node.elements_mut().enumerate() {
            if child.name == "Paragraph" || child.elements().next().is_some() {
                let path = format!("{scope_ref}/{}/{index}", child.name);
                self.complete(child, &path, outline_level);
            }
        }
    }
}
