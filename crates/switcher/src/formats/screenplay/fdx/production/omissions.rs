//! Native omitted scenes have a visible placeholder and a separate editable body.
use super::{Child, Node, native_ids};
use scrupulous_studio_doc::{Document, Element, Id, Paragraph};
use std::collections::BTreeMap;

const PLACEHOLDER: &str = "ScriptCraftOmittedPlaceholder";
const BODY_SLOT: &str = "ScriptCraftOmittedBodySlot";
const VISIBLE_TEXT: &str = "ScriptCraftVisibleText";
const PROPAGATED_REVISION: &str = "ScriptCraftPropagatedRevision";

pub(in crate::fdx) fn omitted_placeholder_text(node: &Node) -> Option<&str> {
    node.child(PLACEHOLDER)?.attr(VISIBLE_TEXT)
}

fn is_script(child: &Child) -> bool {
    matches!(child, Child::Element(node) if matches!(node.name.as_str(), "Paragraph" | "DualDialogue"))
}

fn native_revision(node: &Node) -> Option<&str> {
    node.elements()
        .filter(|node| node.name == "Text")
        .find_map(|run| {
            run.attr("RevisionID")
                .filter(|id| !id.is_empty() && *id != "0")
        })
}

fn extract_body(mut outer: Node) -> Vec<Child> {
    let visible = super::super::text(&outer);
    let number = outer
        .attr("Number")
        .or_else(|| outer.child("SceneProperties")?.attr("Number"))
        .map(str::to_owned);
    let id = outer.attr("ScriptCraftId").map(str::to_owned);
    let revision = native_revision(&outer).map(str::to_owned);
    let Some(scene) = outer
        .elements_mut()
        .find(|node| node.name == "OmittedScene")
    else {
        return vec![Child::Element(outer)];
    };
    if !matches!(scene.children.iter().find(|child| is_script(child)),
        Some(Child::Element(node)) if node.name == "Paragraph" && node.child("DualDialogue").is_none())
    {
        return vec![Child::Element(outer)];
    }

    // Keep the native outer node with its distinct layout, labels, and UUIDs. Only
    // its screenplay children are lifted into editable Content.
    let mut body = Vec::new();
    for child in scene.children.iter_mut().filter(|child| is_script(child)) {
        body.push(std::mem::replace(
            child,
            Child::Element(Node::new(BODY_SLOT)),
        ));
    }
    if let Some(Child::Element(heading)) = body.first_mut() {
        if let Some(number) = number {
            heading.set("Number", number);
        }
        if let Some(id) = id {
            heading.set("ScriptCraftId", id);
        }
        heading.set("ScriptCraftOmitted", "Yes");
        // Older files may mark the omission only on the visible placeholder.
        if let Some(id) = revision
            && heading.attr("RevisionID").is_none()
            && native_revision(heading).is_none()
        {
            for run in heading.elements_mut().filter(|node| node.name == "Text") {
                run.set("RevisionID", &id);
            }
            outer.set(PROPAGATED_REVISION, id);
        }
        outer.name = PLACEHOLDER.into();
        outer.set(
            VISIBLE_TEXT,
            if visible.is_empty() {
                "Omitted".into()
            } else {
                visible
            },
        );
        heading.children.push(Child::Element(outer));
    }
    body
}

pub(in crate::fdx) fn expand_omissions(content: &mut Node) {
    let children = std::mem::take(&mut content.children);
    for child in children {
        match child {
            Child::Element(node)
                if node.name == "Paragraph" && node.child("OmittedScene").is_some() =>
            {
                content.children.extend(extract_body(node));
            }
            child => content.children.push(child),
        }
    }
}

fn clear_copied_ids(node: &mut Node) {
    if node.name == "Paragraph" {
        node.remove("id");
    }
    for child in node.elements_mut() {
        clear_copied_ids(child);
    }
}

fn new_placeholder(heading: &Node, legacy_id: Option<String>, revision: Option<&str>) -> Node {
    let mut outer = heading.clone();
    clear_copied_ids(&mut outer);
    if let Some(id) = legacy_id {
        outer.set("id", id);
    }
    outer.children.retain(
        |child| !matches!(child, Child::Element(node) if matches!(node.name.as_str(), "Text" | "OmittedScene")),
    );
    let mut run = Node::new("Text");
    run.set("Font", "Courier Prime");
    if let Some(id) = revision {
        run.set("RevisionID", id);
    }
    run.children.push(Child::Text("Omitted".into()));
    outer.children.push(Child::Element(run));
    outer.put(Node::new("OmittedScene"));
    outer
}

fn restore_placeholder(
    mut outer: Node,
    heading_node: &mut Node,
    heading: &Paragraph,
    revisions: &BTreeMap<Id, String>,
) -> Node {
    outer.name = "Paragraph".into();
    outer.remove(VISIBLE_TEXT);
    if let Some(id) = outer.attr(PROPAGATED_REVISION).map(str::to_owned) {
        outer.remove(PROPAGATED_REVISION);
        if heading_node
            .elements()
            .filter(|node| node.name == "Text")
            .all(|run| run.attr("RevisionID") == Some(&id))
        {
            for run in heading_node
                .elements_mut()
                .filter(|node| node.name == "Text")
            {
                run.remove("RevisionID");
            }
        } else if native_revision(heading_node).is_none() {
            for run in outer.elements_mut().filter(|node| node.name == "Text") {
                if run.attr("RevisionID") == Some(&id) {
                    run.remove("RevisionID");
                }
            }
        }
    }
    for run in outer.elements_mut().filter(|node| node.name == "Text") {
        if run.attr("RevisionID").is_some_and(|id| {
            id != "0" && !id.is_empty() && !revisions.values().any(|native| native == id)
        }) {
            run.remove("RevisionID");
        }
    }
    outer.set("ScriptCraftId", heading.id.to_string());
    if let Some(kind) = heading_node.attr("Type") {
        outer.set("Type", kind);
    }
    // A scene number may live on SceneProperties or on the outer paragraph.
    let uses_properties_number = outer.attr("Number").is_none()
        && outer
            .child("SceneProperties")
            .is_some_and(|node| node.attr("Number").is_some());
    let numbered = if uses_properties_number {
        outer
            .elements_mut()
            .find(|node| node.name == "SceneProperties")
    } else {
        Some(&mut outer)
    };
    if let Some(numbered) = numbered {
        if let Some(number) = &heading.scene_number {
            numbered.set("Number", number);
        } else {
            numbered.remove("Number");
        }
    }
    outer
}

struct OmittedScene {
    outer: Node,
    body: Vec<Child>,
}

impl OmittedScene {
    fn into_xml(mut self) -> Child {
        if let Some(scene) = self
            .outer
            .elements_mut()
            .find(|node| node.name == "OmittedScene")
        {
            let mut body = self.body.into_iter();
            let mut slots = scene
                .elements()
                .filter(|node| node.name == BODY_SLOT)
                .count();
            if slots == 0 {
                scene.children.extend(body);
            } else {
                for child in std::mem::take(&mut scene.children) {
                    if matches!(&child, Child::Element(node) if node.name == BODY_SLOT) {
                        scene.children.extend(body.next());
                        slots -= 1;
                        if slots == 0 {
                            scene.children.extend(body.by_ref());
                        }
                    } else {
                        scene.children.push(child);
                    }
                }
            }
        }
        Child::Element(self.outer)
    }
}

pub(in crate::fdx) fn collapse_omissions(document: &Document, content: &mut Node) {
    let headings: BTreeMap<_, _> = document
        .paragraphs
        .iter()
        .filter(|paragraph| paragraph.kind == Element::SceneHeading)
        .map(|paragraph| (paragraph.id, paragraph))
        .collect();
    let revisions = native_ids(document);
    let mut pending: Option<OmittedScene> = None;
    for child in std::mem::take(&mut content.children) {
        let Child::Element(mut node) = child else {
            if pending.is_none() {
                content.children.push(child);
            }
            continue;
        };
        let heading = node
            .attr("ScriptCraftId")
            .and_then(|s| s.parse::<Id>().ok())
            .and_then(|id| headings.get(&id));
        if heading.is_some()
            && let Some(saved) = pending.take()
        {
            content.children.push(saved.into_xml());
        }
        node.remove("ScriptCraftOmitted");
        // A retained source saved by an earlier Studio stored only the outer UUID.
        let legacy_id = node
            .attr("ScriptCraftOmittedPlaceholderId")
            .map(str::to_owned);
        node.remove("ScriptCraftOmittedPlaceholderId");
        let saved_outer = node
            .children
            .iter()
            .position(|child| matches!(child, Child::Element(node) if node.name == PLACEHOLDER))
            .map(|index| node.children.remove(index));
        if let Some(heading) = heading.filter(|heading| heading.omitted) {
            let outer = match saved_outer {
                Some(Child::Element(outer)) => {
                    restore_placeholder(outer, &mut node, heading, &revisions)
                }
                _ => {
                    let revision = heading
                        .revision_ranges
                        .first()
                        .map(|range| range.revision)
                        .or(heading.revision)
                        .and_then(|id| revisions.get(&id).map(String::as_str));
                    new_placeholder(&node, legacy_id, revision)
                }
            };
            node.remove("Number");
            pending = Some(OmittedScene {
                outer,
                body: vec![Child::Element(node)],
            });
        } else if let Some(scene) = pending.as_mut() {
            scene.body.push(Child::Element(node));
        } else {
            content.children.push(Child::Element(node));
        }
    }
    if let Some(scene) = pending {
        content.children.push(scene.into_xml());
    }
}
