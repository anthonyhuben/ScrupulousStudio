//! Inspect native FDX structure before the importer reconciles it with the document model.
use super::{
    FdxIssue, Node, Result, decode_fdx_bytes, invalid, presentation, script_nodes, text, xml,
};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

pub struct FdxInspection {
    root: Node,
    pub summary: FdxStructure,
}

#[derive(Serialize)]
pub struct FdxStructure {
    pub revision: Option<String>,
    pub document_type: Option<String>,
    pub sections: BTreeMap<String, usize>,
    pub script_paragraphs: usize,
    pub paragraph_types: BTreeMap<String, usize>,
    pub script_text_runs: usize,
    pub script_paragraph_ids: usize,
    pub auxiliary_paragraph_ids: usize,
    pub script_outline_levels: usize,
    pub auxiliary_outline_levels: usize,
    pub cast_members: usize,
    pub character_highlights: usize,
    pub character_arc_beats: usize,
    pub navigator_tabs: usize,
    pub story_map_lanes: usize,
    pub target_pages: Option<usize>,
    pub selection_utf16: Option<String>,
    pub xml_repairs: usize,
    pub retained_presentation: Option<FdxPresentationCoverage>,
    pub unreadable_presentation: bool,
}

#[derive(Serialize)]
pub struct FdxPresentationCoverage {
    pub source_revision: u8,
    pub scene_measurements: usize,
    pub paragraph_run_records: usize,
    pub scene_measurements_match_layout: bool,
    pub matching_paragraph_run_records: usize,
}

#[derive(Serialize)]
pub struct FdxImportInspection {
    pub structure: FdxStructure,
    pub import_issues: Vec<FdxIssue>,
}

/// Inspects the source and runs the same import validation used for ordinary FDX reads.
pub fn inspect_import(bytes: &[u8]) -> Result<FdxImportInspection> {
    let inspection = FdxInspection::read(bytes)?;
    let mut issues = super::encoding_issues(bytes);
    match super::read_tree(inspection.root, inspection.summary.xml_repairs) {
        Ok(result) => issues.extend(result.issues),
        Err(error) => issues.push(super::issue(
            "fdx_import_failed",
            "error",
            error.to_string(),
            1,
            None,
        )),
    }
    Ok(FdxImportInspection {
        structure: inspection.summary,
        import_issues: issues,
    })
}

impl FdxInspection {
    /// Parses native XML without introducing model defaults or loading private metadata.
    pub fn read(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
            return Err(invalid("file exceeds 16 MiB"));
        }
        let (root, xml_repairs) = xml::parse_with_report(&decode_fdx_bytes(bytes))?;
        let paragraphs = paragraphs(&root)?;
        let mut sections = BTreeMap::new();
        for section in root.elements() {
            *sections.entry(section.name.clone()).or_default() += 1;
        }
        let mut paragraph_types = BTreeMap::new();
        for &(node, _) in &paragraphs {
            *paragraph_types
                .entry(node.attr("Type").unwrap_or("").to_owned())
                .or_default() += 1;
        }
        let script_attribute_count = |attribute| {
            paragraphs
                .iter()
                .filter(|(node, _)| node.attr(attribute).is_some_and(|value| !value.is_empty()))
                .count()
        };
        let script_paragraph_ids = script_attribute_count("id");
        let script_outline_levels = script_attribute_count("OutlineLevel");
        let extension = root.child(presentation::SECTION);
        let retained_presentation =
            extension
                .and_then(presentation::Presentation::read)
                .map(|saved| {
                    let (source_revision, scene_measurements, paragraph_run_records) =
                        saved.coverage();
                    FdxPresentationCoverage {
                        source_revision,
                        scene_measurements,
                        paragraph_run_records,
                        scene_measurements_match_layout: saved.scene_layout_matches(&root),
                        matching_paragraph_run_records: root
                            .child("Content")
                            .map_or(0, |content| saved.matching_runs(&root, content).len()),
                    }
                });
        let summary = FdxStructure {
            revision: root.attr("Version").map(str::to_owned),
            document_type: root.attr("DocumentType").map(str::to_owned),
            sections,
            script_paragraphs: paragraphs.len(),
            paragraph_types,
            script_text_runs: paragraphs
                .iter()
                .map(|(node, _)| children_named(node, "Text").count())
                .sum(),
            script_paragraph_ids,
            auxiliary_paragraph_ids: count_paragraph_attributes(&root, "id") - script_paragraph_ids,
            script_outline_levels,
            auxiliary_outline_levels: count_paragraph_attributes(&root, "OutlineLevel")
                - script_outline_levels,
            cast_members: count_path(&root, &["Cast", "Member"]),
            character_highlights: count_path(&root, &["CharacterHighlighting", "Character"]),
            character_arc_beats: count_path(
                &root,
                &[
                    "Content",
                    "Paragraph",
                    "SceneProperties",
                    "SceneArcBeats",
                    "CharacterArcBeat",
                ],
            ),
            navigator_tabs: count_path(&root, &["Navigator", "Tabs", "Tab"]),
            story_map_lanes: count_path(&root, &["DisplayBoards", "DisplayBoard", "Lanes", "Lane"]),
            target_pages: super::version13::page_goal(&root),
            selection_utf16: root
                .child("TextState")
                .and_then(|node| node.attr("Selection"))
                .map(str::to_owned),
            xml_repairs,
            unreadable_presentation: extension.is_some() && retained_presentation.is_none(),
            retained_presentation,
        };
        Ok(Self { root, summary })
    }

    /// Compares native sections by name and screenplay paragraphs in document order.
    pub fn compare(&self, after: &Self) -> Result<FdxComparison> {
        let left: BTreeSet<_> = self.summary.sections.keys().cloned().collect();
        let right: BTreeSet<_> = after.summary.sections.keys().cloned().collect();
        let before_nodes = paragraphs(&self.root)?;
        let after_nodes = paragraphs(&after.root)?;
        let mut report = FdxComparison {
            sections_added: right.difference(&left).cloned().collect(),
            sections_removed: left.difference(&right).cloned().collect(),
            sections_changed: left
                .intersection(&right)
                .filter(|section| different_sections(&self.root, &after.root, section))
                .cloned()
                .collect(),
            paired_script_paragraphs: before_nodes.len().min(after_nodes.len()),
            unpaired_before: before_nodes.len().saturating_sub(after_nodes.len()),
            unpaired_after: after_nodes.len().saturating_sub(before_nodes.len()),
            ..FdxComparison::default()
        };
        for (index, ((before, before_dual), (after, after_dual))) in
            before_nodes.into_iter().zip(after_nodes).enumerate()
        {
            let before_type = before.attr("Type");
            let after_type = after.attr("Type");
            let before_runs = children_named(before, "Text").count();
            let after_runs = children_named(after, "Text").count();
            if before_runs != after_runs {
                report.paragraph_run_count_changes += 1;
            }
            if different_sections(before, after, "Text") {
                report.paragraph_run_changes += 1;
                if report.first_run_differences.len() < 20 {
                    report.first_run_differences.push(FdxRunDifference {
                        paragraph: index + 1,
                        before_runs,
                        after_runs,
                    });
                }
            }
            let before_page = scene_attribute(before, "Page");
            let after_page = scene_attribute(after, "Page");
            let before_length = scene_attribute(before, "Length");
            let after_length = scene_attribute(after, "Length");
            if let (Some(left), Some(right)) = (
                before_page.and_then(|value| value.parse::<usize>().ok()),
                after_page.and_then(|value| value.parse::<usize>().ok()),
            ) {
                report.maximum_numeric_scene_page_delta = report
                    .maximum_numeric_scene_page_delta
                    .max(left.abs_diff(right));
            }
            let mut changed = Vec::new();
            for (differs, count, field) in [
                (
                    text(before) != text(after),
                    &mut report.paragraph_text_changes,
                    "text",
                ),
                (
                    before_type != after_type,
                    &mut report.paragraph_type_changes,
                    "type",
                ),
                (
                    before_dual != after_dual,
                    &mut report.dual_dialogue_changes,
                    "dual_dialogue",
                ),
                (
                    before_page != after_page,
                    &mut report.scene_page_changes,
                    "scene_page",
                ),
                (
                    before_length != after_length,
                    &mut report.scene_length_changes,
                    "scene_length",
                ),
            ] {
                if differs {
                    *count += 1;
                    changed.push(field);
                }
            }
            if !changed.is_empty() && report.first_script_differences.len() < 20 {
                report.first_script_differences.push(ScriptDifference {
                    paragraph: index + 1,
                    before_type: before_type.map(str::to_owned),
                    after_type: after_type.map(str::to_owned),
                    before_page: before_page
                        .filter(|_| before_page != after_page)
                        .map(str::to_owned),
                    after_page: after_page
                        .filter(|_| before_page != after_page)
                        .map(str::to_owned),
                    before_length: before_length
                        .filter(|_| before_length != after_length)
                        .map(str::to_owned),
                    after_length: after_length
                        .filter(|_| before_length != after_length)
                        .map(str::to_owned),
                    changed,
                });
            }
        }
        Ok(report)
    }
}

#[derive(Default, Serialize)]
pub struct FdxComparison {
    pub sections_added: Vec<String>,
    pub sections_removed: Vec<String>,
    pub sections_changed: Vec<String>,
    pub paired_script_paragraphs: usize,
    pub unpaired_before: usize,
    pub unpaired_after: usize,
    pub paragraph_text_changes: usize,
    pub paragraph_type_changes: usize,
    pub dual_dialogue_changes: usize,
    pub paragraph_run_count_changes: usize,
    pub paragraph_run_changes: usize,
    pub scene_page_changes: usize,
    pub scene_length_changes: usize,
    pub maximum_numeric_scene_page_delta: usize,
    pub first_script_differences: Vec<ScriptDifference>,
    pub first_run_differences: Vec<FdxRunDifference>,
}

#[derive(Serialize)]
pub struct FdxRunDifference {
    pub paragraph: usize,
    pub before_runs: usize,
    pub after_runs: usize,
}

#[derive(Serialize)]
pub struct ScriptDifference {
    pub paragraph: usize,
    pub before_type: Option<String>,
    pub after_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before_page: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_page: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before_length: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after_length: Option<String>,
    pub changed: Vec<&'static str>,
}

fn scene_attribute<'a>(node: &'a Node, name: &str) -> Option<&'a str> {
    node.child("SceneProperties")?.attr(name)
}

fn paragraphs(root: &Node) -> Result<Vec<(&Node, bool)>> {
    let mut script = Vec::new();
    let content = root
        .child("Content")
        .ok_or_else(|| invalid("missing Content"))?;
    script_nodes(content, &mut script, false);
    Ok(script)
}

fn children_named<'a>(node: &'a Node, name: &'a str) -> impl Iterator<Item = &'a Node> {
    node.elements().filter(move |child| child.name == name)
}

fn count_path(node: &Node, path: &[&str]) -> usize {
    match path.split_first() {
        Some((name, rest)) => children_named(node, name)
            .map(|child| count_path(child, rest))
            .sum(),
        None => 1,
    }
}

fn count_paragraph_attributes(node: &Node, name: &str) -> usize {
    if node.name.starts_with("ScriptCraft") {
        return 0;
    }
    usize::from(node.name == "Paragraph" && node.attr(name).is_some_and(|value| !value.is_empty()))
        + node
            .elements()
            .map(|child| count_paragraph_attributes(child, name))
            .sum::<usize>()
}

fn different_sections(before: &Node, after: &Node, name: &str) -> bool {
    let before: Vec<_> = children_named(before, name).collect();
    let after: Vec<_> = children_named(after, name).collect();
    before.len() != after.len() || before.into_iter().zip(after).any(|(a, b)| !same_xml(a, b))
}

fn same_xml(before: &Node, after: &Node) -> bool {
    before.name == after.name
        && before.attrs.len() == after.attrs.len()
        && before
            .attrs
            .iter()
            .all(|(key, value)| after.attr(key) == Some(value))
        && {
            let left = before.text();
            let right = after.text();
            left == right
                || (before.name != "Text"
                    && before.attr("xml:space") != Some("preserve")
                    && left.trim().is_empty()
                    && right.trim().is_empty())
        }
        && before.elements().count() == after.elements().count()
        && before
            .elements()
            .zip(after.elements())
            .all(|(a, b)| same_xml(a, b))
}
