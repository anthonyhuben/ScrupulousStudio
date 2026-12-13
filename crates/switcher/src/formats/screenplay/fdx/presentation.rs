//! Keep revision-specific presentation through a conversion that retains Scrupulous metadata.
use super::{Child, Node, interchange::metadata_id, script_nodes, text};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use scrupulous_studio_doc::Id;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt::Write as _, ops::Range};

pub(super) const SECTION: &str = "ScriptCraftFdxPresentation";
const RUN_ATTRIBUTES: &[&str] = &[
    "Font",
    "Size",
    "Style",
    "Color",
    "Background",
    "RevisionID",
    "AdornmentStyle",
];
const LAYOUT_SECTIONS: &[&str] = &[
    "Content",
    "ElementSettings",
    "HeaderAndFooter",
    "LockedPages",
    "MoresAndContinueds",
    "PageLayout",
    "SceneNumberOptions",
];

#[derive(Default, Deserialize, Serialize)]
pub(super) struct Presentation {
    revision: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    layout_at_conversion: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    scenes: BTreeMap<Id, SceneMeasurement>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    runs: BTreeMap<Id, SavedRuns>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    fonts_at_conversion: BTreeMap<String, String>,
}

#[derive(Deserialize, Serialize)]
struct SceneMeasurement {
    page: String,
    length: String,
}

#[derive(Deserialize, Serialize)]
struct SavedRuns {
    intermediate: String,
    original: Vec<RunShape>,
}

#[derive(Deserialize, PartialEq, Serialize)]
struct RunShape {
    bytes: usize,
    attributes: Vec<(String, String)>,
}

pub(super) fn take(root: &mut Node) -> Option<Node> {
    let mut extension = None;
    root.children.retain_mut(|child| {
        if let Child::Element(node) = child
            && node.name == SECTION
        {
            if extension.is_none() {
                extension = Some(std::mem::replace(node, Node::new(SECTION)));
            }
            false
        } else {
            true
        }
    });
    extension
}

impl Presentation {
    pub fn read(node: &Node) -> Option<Self> {
        if node.attr("Version") != Some("1") || node.attr("Encoding") != Some("gzip+base64") {
            return None;
        }
        let bytes = STANDARD.decode(node.text().trim()).ok()?;
        let saved: Self = crate::decode_native_json(&bytes).ok()?;
        matches!(saved.revision, 5 | 6).then_some(saved)
    }

    pub fn returns_to(&self, version: u8) -> bool {
        self.revision == version
    }

    pub fn coverage(&self) -> (u8, usize, usize) {
        (self.revision, self.scenes.len(), self.runs.len())
    }

    pub fn scene_layout_matches(&self, root: &Node) -> bool {
        self.layout_at_conversion
            .as_ref()
            .is_some_and(|signature| *signature == layout_signature(root))
    }

    pub fn restore_scenes(&self, content: &mut Node) {
        for paragraph in content
            .elements_mut()
            .filter(|node| node.name == "Paragraph")
        {
            if let Some(measurement) = id(paragraph).and_then(|id| self.scenes.get(&id))
                && let Some(scene) = paragraph
                    .elements_mut()
                    .find(|node| node.name == "SceneProperties")
                && valid_page_label(&measurement.page)
                && valid_scene_length(&measurement.length)
            {
                scene.set("Page", &measurement.page);
                scene.set("Length", &measurement.length);
            }
        }
    }

    // Compare the intermediate runs before conversion strips or fills version-specific
    // attributes. A changed paragraph can still use the intermediate editor's own runs.
    pub fn matching_runs(&self, root: &Node, content: &Node) -> Vec<Id> {
        let fonts = font_signatures(root);
        bound_paragraphs(content)
            .filter_map(|(id, node)| {
                let saved = self.runs.get(&id)?;
                let element = node.attr("Type").unwrap_or_default();
                (fonts.get(element) == self.fonts_at_conversion.get(element)
                    && run_signature(node)? == saved.intermediate)
                    .then_some(id)
            })
            .collect()
    }

    pub fn restore_runs(&self, root: &mut Node, matches: &[Id]) {
        let Some(content) = root.elements_mut().find(|node| node.name == "Content") else {
            return;
        };
        let shapes: BTreeMap<_, _> = matches
            .iter()
            .filter_map(|id| Some((*id, self.runs.get(id)?.original.as_slice())))
            .collect();
        restore_runs(content, &shapes);
    }
}

pub(super) struct SourcePresentation {
    revision: u8,
    scenes: BTreeMap<Id, SceneMeasurement>,
    runs: BTreeMap<Id, Vec<RunShape>>,
}

impl SourcePresentation {
    pub fn capture(
        revision: u8,
        originals: &BTreeMap<Id, (&Node, bool)>,
        content: &Node,
        keep_scenes: bool,
    ) -> Self {
        let scenes = if keep_scenes {
            originals
                .iter()
                .filter_map(|(&id, (node, _))| {
                    let scene = node.child("SceneProperties")?;
                    let page = scene.attr("Page").filter(|s| valid_page_label(s))?;
                    let length = scene.attr("Length").filter(|s| valid_scene_length(s))?;
                    Some((
                        id,
                        SceneMeasurement {
                            page: page.to_owned(),
                            length: length.to_owned(),
                        },
                    ))
                })
                .collect()
        } else {
            BTreeMap::new()
        };
        let runs: BTreeMap<_, _> = bound_paragraphs(content)
            .filter_map(|(id, page)| {
                let &(original, _) = originals.get(&id)?;
                if run_signature(original)? != run_signature(page)? {
                    return None;
                }
                Some((id, run_shapes(original)?))
            })
            .collect();
        Self {
            revision,
            scenes,
            runs,
        }
    }

    pub fn encode(mut self, intermediate: &Node) -> Result<Option<Node>, crate::Error> {
        let content = intermediate
            .child("Content")
            .ok_or_else(|| super::invalid("missing Content"))?;
        let runs: BTreeMap<_, _> = bound_paragraphs(content)
            .filter_map(|(id, node)| {
                let original = self.runs.remove(&id)?;
                if run_shapes(node)? == original {
                    return None;
                }
                Some((
                    id,
                    SavedRuns {
                        intermediate: run_signature(node)?,
                        original,
                    },
                ))
            })
            .collect();
        let saved = Presentation {
            revision: self.revision,
            layout_at_conversion: (!self.scenes.is_empty()).then(|| layout_signature(intermediate)),
            scenes: self.scenes,
            fonts_at_conversion: if runs.is_empty() {
                BTreeMap::new()
            } else {
                font_signatures(intermediate)
            },
            runs,
        };
        if saved.scenes.is_empty() && saved.runs.is_empty() {
            return Ok(None);
        }
        let mut node = Node::new(SECTION);
        node.set("Version", "1");
        node.set("Encoding", "gzip+base64");
        node.children.push(Child::Text(
            STANDARD.encode(crate::encode_native_json(&saved)?),
        ));
        Ok(Some(node))
    }
}

fn id(paragraph: &Node) -> Option<Id> {
    paragraph.attr("ScriptCraftId")?.parse().ok()
}

fn bound_paragraphs(content: &Node) -> impl Iterator<Item = (Id, &Node)> {
    let mut body = Vec::new();
    script_nodes(content, &mut body, false);
    body.into_iter().filter_map(|(p, _)| Some((id(p)?, p)))
}

fn run_range(paragraph: &Node) -> Option<Range<usize>> {
    let is_run = |child: &Child| matches!(child, Child::Element(node) if node.name == "Text");
    let first = paragraph.children.iter().position(is_run)?;
    let end = paragraph.children.iter().rposition(is_run)? + 1;
    paragraph.children[first..end].iter().all(|child| {
        is_run(child) || paragraph.attr("xml:space") != Some("preserve")
            && matches!(child, Child::Text(value) if value.contains('\n') && value.trim().is_empty())
    }).then_some(first..end)
}

fn run_shapes(paragraph: &Node) -> Option<Vec<RunShape>> {
    paragraph.children[run_range(paragraph)?]
        .iter()
        .filter_map(|child| {
            if let Child::Element(run) = child {
                Some(run)
            } else {
                None
            }
        })
        .map(|run| {
            if !run
                .attrs
                .iter()
                .all(|(key, _)| RUN_ATTRIBUTES.contains(&key.as_str()))
                || !run
                    .children
                    .iter()
                    .all(|child| matches!(child, Child::Text(_)))
            {
                return None;
            }
            let mut attributes = run.attrs.clone();
            attributes.sort_unstable();
            Some(RunShape {
                bytes: run.text().len(),
                attributes,
            })
        })
        .collect()
}

fn run_signature(paragraph: &Node) -> Option<String> {
    let mut data = String::new();
    let _ = write!(&mut data, "{:?}", paragraph.attr("Type"));
    for child in &paragraph.children[run_range(paragraph)?] {
        if let Child::Element(run) = child {
            write_canonical(run, &mut data);
        }
    }
    Some(metadata_id(&data).to_string())
}

fn font_signatures(root: &Node) -> BTreeMap<String, String> {
    root.elements()
        .filter(|node| node.name == "ElementSettings")
        .filter_map(|element| {
            let mut data = String::new();
            write_canonical(element.child("FontSpec")?, &mut data);
            Some((
                element.attr("Type")?.to_owned(),
                metadata_id(&data).to_string(),
            ))
        })
        .collect()
}

pub(super) fn matching_run_layout(before: &Node, after: &Node) -> bool {
    run_signature(before) == run_signature(after)
}

fn restore_runs(node: &mut Node, shapes: &BTreeMap<Id, &[RunShape]>) {
    if node.name == "Paragraph"
        && let Some(shape) = id(node).and_then(|id| shapes.get(&id))
        && let Some(range) = run_range(node)
        && let Some(runs) = build_runs(&text(node), shape)
    {
        node.children.splice(range, runs);
    }
    for child in node.elements_mut().filter(|child| {
        matches!(
            child.name.as_str(),
            "Paragraph" | "DualDialogue" | "OmittedScene"
        )
    }) {
        restore_runs(child, shapes);
    }
}

fn build_runs(value: &str, shapes: &[RunShape]) -> Option<Vec<Child>> {
    let mut cursor = 0usize;
    let mut runs = Vec::with_capacity(shapes.len());
    for shape in shapes {
        let end = cursor.checked_add(shape.bytes)?;
        let mut run = Node::new("Text");
        for (key, val) in &shape.attributes {
            if !RUN_ATTRIBUTES.contains(&key.as_str()) {
                return None;
            }
            run.set(key, val);
        }
        run.children
            .push(Child::Text(value.get(cursor..end)?.to_owned()));
        run.validate_xml_characters().ok()?;
        runs.push(Child::Element(run));
        cursor = end;
    }
    (cursor == value.len() && !runs.is_empty()).then_some(runs)
}

fn layout_signature(root: &Node) -> String {
    let mut data = String::new();
    for section in root
        .elements()
        .filter(|node| LAYOUT_SECTIONS.contains(&node.name.as_str()))
    {
        write_canonical(section, &mut data);
    }
    metadata_id(&data).to_string()
}

fn write_canonical(node: &Node, data: &mut String) {
    let mut attrs: Vec<_> = node
        .attrs
        .iter()
        .filter(|(key, _)| !key.starts_with("ScriptCraft"))
        .collect();
    attrs.sort_unstable();
    let value = if node.name == "Text" || node.attr("xml:space") == Some("preserve") {
        node.text()
    } else {
        let value = node.text();
        if value.trim().is_empty() {
            String::new()
        } else {
            value
        }
    };
    let _ = write!(data, "{:?}{attrs:?}{value:?}[", node.name);
    for child in node.elements() {
        write_canonical(child, data);
    }
    data.push(']');
}

fn valid_page_label(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 24
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b' ' | b'-'))
}

fn valid_scene_length(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 24
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || matches!(byte, b' ' | b'/'))
}
