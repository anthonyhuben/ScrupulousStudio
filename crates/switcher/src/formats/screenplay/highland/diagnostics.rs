//! Inspect the selected TextBundle source and compare native archive contents.
use super::{
    Bundle, CHARACTERS, INFO, MAX_BUNDLE_CONTENTS, MAX_FILE_BYTES, TextKind, can_retain,
    decode_text, independent_part, is_zip, metadata, screenplay, zip,
};
use crate::{Document, Error, Result, fountain};
use scrupulous_studio_doc::SavedCursorPosition;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
pub struct HighlandInspection {
    pub bundle_root: Option<String>,
    pub source_entry: Option<String>,
    pub source_syntax: &'static str,
    pub declared_type: Option<String>,
    pub textbundle_version: Option<u64>,
    pub template: Option<String>,
    pub source_bytes: usize,
    pub source_lines: usize,
    pub native_cursor_utf16: Option<usize>,
    pub editable_cursor: Option<SavedCursorPosition>,
    pub retained_source: bool,
    pub character_records: Option<usize>,
    pub paragraphs: usize,
    pub scenes: usize,
    pub element_counts: BTreeMap<&'static str, usize>,
    pub independent_parts: Vec<String>,
    pub other_parts: Vec<String>,
    pub ignored_paths: Vec<String>,
    pub warnings: Vec<String>,
}

struct Source<'a> {
    bytes: &'a [u8],
    bundle: Option<Bundle>,
    document: Document,
}

impl<'a> Source<'a> {
    fn read(bytes: &'a [u8]) -> Result<Self> {
        if bytes.len() > MAX_FILE_BYTES {
            return Err(Error::Invalid("Highland input exceeds 16 MiB".into()));
        }
        let bundle = is_zip(bytes).then(|| Bundle::read(bytes)).transpose()?;
        let document = if let Some(bundle) = &bundle {
            bundle.document()?
        } else {
            super::read(bytes)?
        };
        Ok(Self {
            bytes,
            bundle,
            document,
        })
    }

    fn text(&self) -> &[u8] {
        self.bundle
            .as_ref()
            .map_or(self.bytes, |bundle| &bundle.text)
    }

    fn summary(&self) -> HighlandInspection {
        let bundle = self.bundle.as_ref();
        let info = bundle.and_then(|bundle| bundle.info.as_ref());
        let text = decode_text(self.text());
        let kind = bundle.map_or(TextKind::Fountain, |bundle| bundle.kind);
        let syntax = screenplay::syntax(&text, kind);
        let mut independent_parts = Vec::new();
        let mut other_parts = Vec::new();
        let mut ignored_paths = Vec::new();
        let mut warnings = if syntax == screenplay::SourceSyntax::Markdown {
            Vec::new()
        } else {
            fountain::import_limits(&text, true)
        };
        if let Some(identifier) = info.and_then(|info| info.get("type")?.as_str())
            && !kind.matches_identifier(identifier)
        {
            warnings.push(
                "The declared TextBundle type differs from the selected source extension.".into(),
            );
        }
        if let Some(bundle) = bundle {
            for path in &bundle.paths {
                match bundle.relative(path) {
                    None => ignored_paths.push(path.clone()),
                    Some(part) if part.eq_ignore_ascii_case(INFO) => {
                        if info.is_none() {
                            warnings.push("The bundle's info.json is unreadable.".into());
                        }
                    }
                    Some(part) if part.eq_ignore_ascii_case(CHARACTERS) => {
                        if bundle.characters.is_none() {
                            warnings.push("The bundle's characters.json is unreadable.".into());
                        }
                    }
                    Some(part) if part == bundle.text_name => {}
                    Some(part) if independent_part(part) => independent_parts.push(part.to_owned()),
                    Some(part) => other_parts.push(part.to_owned()),
                }
            }
        }
        let mut element_counts = BTreeMap::new();
        for paragraph in &self.document.paragraphs {
            *element_counts.entry(paragraph.kind.label()).or_default() += 1;
        }
        HighlandInspection {
            bundle_root: bundle.map(|bundle| bundle.root.clone()),
            source_entry: bundle.map(|bundle| bundle.text_name.clone()),
            source_syntax: syntax.label(),
            declared_type: info.and_then(|info| Some(info.get("type")?.as_str()?.to_owned())),
            textbundle_version: info.and_then(|info| info.get("version")?.as_u64()),
            template: metadata::template_name(info).map(str::to_owned),
            source_bytes: self.text().len(),
            source_lines: text.lines().count(),
            native_cursor_utf16: metadata::native_cursor(info),
            editable_cursor: self.document.saved_cursor_position,
            retained_source: bundle.is_some_and(|bundle| {
                bundle.is_canonical() && can_retain(&self.document, self.bytes)
            }),
            character_records: bundle
                .and_then(|bundle| Some(bundle.characters.as_ref()?.as_array()?.len())),
            paragraphs: self.document.paragraphs.len(),
            scenes: self.document.scenes().len(),
            element_counts,
            independent_parts,
            other_parts,
            ignored_paths,
            warnings,
        }
    }

    fn parts(&self) -> Result<BTreeMap<String, Vec<u8>>> {
        let Some(bundle) = &self.bundle else {
            return Ok(BTreeMap::new());
        };
        let mut parts = BTreeMap::new();
        for part in zip::unpack_selected(self.bytes, MAX_BUNDLE_CONTENTS, MAX_FILE_BYTES, |path| {
            bundle.relative(path).is_some()
        })? {
            if let Some(relative) = bundle.relative(&part.path)
                && parts.insert(relative.to_owned(), part.data).is_some()
            {
                return Err(Error::Invalid(format!(
                    "Duplicate Highland archive part {relative}"
                )));
            }
        }
        Ok(parts)
    }
}

pub fn inspect(bytes: &[u8]) -> Result<HighlandInspection> {
    Ok(Source::read(bytes)?.summary())
}

#[derive(Serialize)]
pub struct HighlandComparison {
    pub before: HighlandInspection,
    pub after: HighlandInspection,
    pub archive_bytes_equal: bool,
    pub source_bytes_equal: bool,
    pub parts_added: Vec<String>,
    pub parts_removed: Vec<String>,
    pub parts_changed: Vec<String>,
    pub paired_paragraphs: usize,
    pub paragraph_type_changes: usize,
    pub paragraph_text_changes: usize,
}

/// Compares bundle-relative files by payload and editable paragraphs by position.
pub fn compare(before: &[u8], after: &[u8]) -> Result<HighlandComparison> {
    let left = Source::read(before)?;
    let right = Source::read(after)?;
    let left_parts = left.parts()?;
    let right_parts = right.parts()?;
    let paragraphs = left
        .document
        .paragraphs
        .iter()
        .zip(&right.document.paragraphs);
    Ok(HighlandComparison {
        before: left.summary(),
        after: right.summary(),
        archive_bytes_equal: before == after,
        source_bytes_equal: left.text() == right.text(),
        parts_added: right_parts
            .keys()
            .filter(|name| !left_parts.contains_key(*name))
            .cloned()
            .collect(),
        parts_removed: left_parts
            .keys()
            .filter(|name| !right_parts.contains_key(*name))
            .cloned()
            .collect(),
        parts_changed: left_parts
            .iter()
            .filter(|(name, bytes)| right_parts.get(*name).is_some_and(|right| right != *bytes))
            .map(|(name, _)| name.clone())
            .collect(),
        paired_paragraphs: left
            .document
            .paragraphs
            .len()
            .min(right.document.paragraphs.len()),
        paragraph_type_changes: paragraphs.clone().filter(|(a, b)| a.kind != b.kind).count(),
        paragraph_text_changes: paragraphs.filter(|(a, b)| a.text != b.text).count(),
    })
}
