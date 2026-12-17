//! Import supported internal alternative-format parts at their anchors.
use super::{Block, DocxReadDiagnostics, ImportedParagraph, XmlNode, normalize_part};
use scrupulous_studio_doc::Element;
use std::collections::BTreeMap;

pub(super) const MAX_CHUNK_BYTES: usize = 16 * 1024 * 1024;

fn is_chunk_relationship(node: &XmlNode) -> bool {
    node.attr("Type").is_some_and(|kind| {
        kind.rsplit('/').next().is_some_and(|name| {
            name.eq_ignore_ascii_case("aFChunk") || name.eq_ignore_ascii_case("altChunk")
        })
    }) && !node
        .attr("TargetMode")
        .is_some_and(|mode| mode.eq_ignore_ascii_case("External"))
}

pub(super) fn targets(relationships: &XmlNode, source: &str) -> Vec<String> {
    relationships
        .children_named("Relationship")
        .filter(|node| is_chunk_relationship(node))
        .filter_map(|node| normalize_part(source, node.attr("Target")?))
        .map(|path| path.to_ascii_lowercase())
        .collect()
}

#[derive(Default)]
pub(super) struct Imports<'a> {
    pub relationships: Option<&'a XmlNode>,
    pub source: &'a str,
    pub parts: Option<&'a BTreeMap<String, Vec<u8>>>,
    used: usize,
    count: usize,
}

impl<'a> Imports<'a> {
    pub(super) fn new(
        relationships: Option<&'a XmlNode>,
        source: &'a str,
        parts: &'a BTreeMap<String, Vec<u8>>,
    ) -> Self {
        Self {
            relationships,
            source,
            parts: Some(parts),
            ..Default::default()
        }
    }

    pub(super) fn read(
        &mut self,
        id: Option<&str>,
        diagnostics: &mut DocxReadDiagnostics,
    ) -> Vec<Block> {
        if self.count >= 128 {
            if self.count == 128 {
                diagnostics
                    .warnings
                    .push("The alternative-format import limit was reached.".into());
                self.count += 1;
            }
            return Vec::new();
        }
        self.count += 1;
        let load = || -> Option<(String, &[u8])> {
            let id = id?;
            let rel = self
                .relationships?
                .children_named("Relationship")
                .find(|rel| rel.attr("Id") == Some(id) && is_chunk_relationship(rel))?;
            let path = normalize_part(self.source, rel.attr("Target")?)?.to_ascii_lowercase();
            let bytes = self.parts?.get(&path)?;
            Some((path, bytes))
        };
        let Some((path, bytes)) = load() else {
            diagnostics
                .warnings
                .push("An alternative-format part is missing or external and was skipped.".into());
            return Vec::new();
        };
        if self.used.saturating_add(bytes.len()) > MAX_CHUNK_BYTES {
            diagnostics
                .warnings
                .push("The alternative-format import limit was reached.".into());
            return Vec::new();
        }
        self.used += bytes.len();
        let prefix = String::from_utf8_lossy(&bytes[..bytes.len().min(1024)]).to_ascii_lowercase();
        let extension = path.rsplit('.').next().unwrap_or("");
        let document = if prefix.trim_start().starts_with("{\\rtf") || extension == "rtf" {
            crate::rtf::read_bytes(bytes)
        } else if matches!(extension, "html" | "htm" | "xhtml")
            || prefix.contains("<html")
            || prefix.contains("<!doctype html")
        {
            crate::html::read_bytes(bytes)
        } else if extension == "txt" {
            crate::text::read_unformatted(&crate::decode_text(bytes))
        } else {
            diagnostics
                .warnings
                .push(format!("Unsupported alternative-format part: {path}."));
            return Vec::new();
        };
        let Ok(document) = document else {
            diagnostics
                .warnings
                .push(format!("Could not read alternative-format part: {path}."));
            return Vec::new();
        };
        document
            .paragraphs
            .into_iter()
            .filter_map(|paragraph| {
                if paragraph.kind == Element::PageBreak {
                    return Some(Block::Break);
                }
                if paragraph.text.is_empty() {
                    return None;
                }
                let style_name = paragraph.definition.clone().unwrap_or_default();
                Some(Block::Paragraph(ImportedParagraph {
                    paragraph,
                    centered: false,
                    alignment: Default::default(),
                    page_break_before: false,
                    page_break_after: false,
                    annotations: Vec::new(),
                    style_name,
                    explicit_kind: true,
                    revisions: Vec::new(),
                }))
            })
            .collect()
    }
}
