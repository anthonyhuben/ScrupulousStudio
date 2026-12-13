//! Screenplay draft diff and comparison engine.
use scrupulous_studio_doc::{Document, Element, Id, Paragraph, ScriptVersion};
use serde::{Deserialize, Serialize};

/// Filters for paragraph diff display.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DiffFilter {
    All,
    #[default]
    ChangedOnly,
    AddedOnly,
    ModifiedOnly,
    DeletedOnly,
}

impl DiffFilter {
    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All Paragraphs",
            Self::ChangedOnly => "Changes Only",
            Self::AddedOnly => "Added Only",
            Self::ModifiedOnly => "Modified Only",
            Self::DeletedOnly => "Deleted Only",
        }
    }
}

/// The nature of difference for a single paragraph between drafts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ParagraphDiffKind {
    Unchanged,
    Added,
    Deleted,
    Modified {
        old_text: String,
        new_text: String,
        old_kind: Element,
        new_kind: Element,
    },
}

/// A paragraph diff entry with context.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ParagraphDiff {
    pub kind: ParagraphDiffKind,
    pub paragraph_id: Id,
    pub element: Element,
    pub text: String,
    pub scene_heading: Option<String>,
}

/// Complete diff results comparing two screenplay drafts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DraftDiff {
    pub base_name: String,
    pub target_name: String,
    pub paragraphs: Vec<ParagraphDiff>,
    pub added_count: usize,
    pub deleted_count: usize,
    pub modified_count: usize,
    pub unchanged_count: usize,
    pub base_word_count: usize,
    pub target_word_count: usize,
    pub base_scene_count: usize,
    pub target_scene_count: usize,
}

impl DraftDiff {
    pub fn has_changes(&self) -> bool {
        self.added_count > 0 || self.deleted_count > 0 || self.modified_count > 0
    }

    pub fn total_changes(&self) -> usize {
        self.added_count + self.deleted_count + self.modified_count
    }

    pub fn word_delta(&self) -> isize {
        self.target_word_count as isize - self.base_word_count as isize
    }

    pub fn scene_delta(&self) -> isize {
        self.target_scene_count as isize - self.base_scene_count as isize
    }

    pub fn filter(&self, filter: DiffFilter) -> Vec<&ParagraphDiff> {
        match filter {
            DiffFilter::All => self.paragraphs.iter().collect(),
            DiffFilter::ChangedOnly => self
                .paragraphs
                .iter()
                .filter(|p| !matches!(p.kind, ParagraphDiffKind::Unchanged))
                .collect(),
            DiffFilter::AddedOnly => self
                .paragraphs
                .iter()
                .filter(|p| matches!(p.kind, ParagraphDiffKind::Added))
                .collect(),
            DiffFilter::ModifiedOnly => self
                .paragraphs
                .iter()
                .filter(|p| matches!(p.kind, ParagraphDiffKind::Modified { .. }))
                .collect(),
            DiffFilter::DeletedOnly => self
                .paragraphs
                .iter()
                .filter(|p| matches!(p.kind, ParagraphDiffKind::Deleted))
                .collect(),
        }
    }
}

/// Formats a Unix timestamp (seconds since Unix epoch) as `YYYY-MM-DD HH:MM:SS` (UTC).
pub fn format_timestamp(secs: u64) -> String {
    let days = secs / 86400;
    let day_secs = secs % 86400;
    let hour = day_secs / 3600;
    let min = (day_secs % 3600) / 60;
    let sec = day_secs % 60;

    let z = (days as i64) + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1029 + doe / 36524 - doe / 146096) / 365;
    let mut y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    if m <= 2 {
        y += 1;
    }
    format!("{y:04}-{m:02}-{d:02} {hour:02}:{min:02}:{sec:02}")
}

/// Returns the current UTC timestamp formatted as `YYYY-MM-DD HH:MM:SS`.
pub fn current_timestamp() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format_timestamp(secs)
}

fn compute_scene_headings(paragraphs: &[Paragraph]) -> Vec<Option<String>> {
    let mut current_heading = None;
    let mut result = Vec::with_capacity(paragraphs.len());
    for p in paragraphs {
        if p.kind == Element::SceneHeading && !p.text.trim().is_empty() {
            current_heading = Some(p.text.clone());
        }
        result.push(current_heading.clone());
    }
    result
}

/// Compares two documents and computes the full draft differences.
pub fn compare_documents(
    base: &Document,
    target: &Document,
    base_name: &str,
    target_name: &str,
) -> DraftDiff {
    let base_paras = &base.paragraphs;
    let target_paras = &target.paragraphs;
    let n = base_paras.len();
    let m = target_paras.len();

    let base_headings = compute_scene_headings(base_paras);
    let target_headings = compute_scene_headings(target_paras);

    let mut diffs = Vec::new();

    // Use LCS alignment when product is manageable (<= 4M entries),
    // otherwise fallback to ID-set matching to bound memory and CPU.
    if n.saturating_mul(m) <= 4_000_000 {
        let mut dp = vec![0u32; (n + 1) * (m + 1)];
        let idx = |i: usize, j: usize| -> usize { i * (m + 1) + j };

        for i in 1..=n {
            for j in 1..=m {
                let p_a = &base_paras[i - 1];
                let p_b = &target_paras[j - 1];
                let matches = p_a.id == p_b.id
                    || (p_a.kind == p_b.kind
                        && p_a.text == p_b.text
                        && !p_a.text.trim().is_empty());
                if matches {
                    dp[idx(i, j)] = dp[idx(i - 1, j - 1)] + 1;
                } else {
                    dp[idx(i, j)] = dp[idx(i - 1, j)].max(dp[idx(i, j - 1)]);
                }
            }
        }

        let mut i = n;
        let mut j = m;

        while i > 0 || j > 0 {
            if i > 0 && j > 0 {
                let p_a = &base_paras[i - 1];
                let p_b = &target_paras[j - 1];
                let matches = p_a.id == p_b.id
                    || (p_a.kind == p_b.kind
                        && p_a.text == p_b.text
                        && !p_a.text.trim().is_empty());

                if matches {
                    let scene_heading = target_headings[j - 1]
                        .clone()
                        .or_else(|| base_headings[i - 1].clone());

                    if p_a.text == p_b.text && p_a.kind == p_b.kind {
                        diffs.push(ParagraphDiff {
                            kind: ParagraphDiffKind::Unchanged,
                            paragraph_id: p_b.id,
                            element: p_b.kind,
                            text: p_b.text.clone(),
                            scene_heading,
                        });
                    } else {
                        diffs.push(ParagraphDiff {
                            kind: ParagraphDiffKind::Modified {
                                old_text: p_a.text.clone(),
                                new_text: p_b.text.clone(),
                                old_kind: p_a.kind,
                                new_kind: p_b.kind,
                            },
                            paragraph_id: p_b.id,
                            element: p_b.kind,
                            text: p_b.text.clone(),
                            scene_heading,
                        });
                    }
                    i -= 1;
                    j -= 1;
                    continue;
                }
            }

            if j > 0 && (i == 0 || dp[idx(i, j - 1)] >= dp[idx(i - 1, j)]) {
                let p_b = &target_paras[j - 1];
                diffs.push(ParagraphDiff {
                    kind: ParagraphDiffKind::Added,
                    paragraph_id: p_b.id,
                    element: p_b.kind,
                    text: p_b.text.clone(),
                    scene_heading: target_headings[j - 1].clone(),
                });
                j -= 1;
            } else if i > 0 {
                let p_a = &base_paras[i - 1];
                diffs.push(ParagraphDiff {
                    kind: ParagraphDiffKind::Deleted,
                    paragraph_id: p_a.id,
                    element: p_a.kind,
                    text: p_a.text.clone(),
                    scene_heading: base_headings[i - 1].clone(),
                });
                i -= 1;
            }
        }

        diffs.reverse();
    } else {
        use std::collections::HashSet;
        let base_ids: HashSet<Id> = base_paras.iter().map(|p| p.id).collect();
        let target_ids: HashSet<Id> = target_paras.iter().map(|p| p.id).collect();

        // Any paragraphs deleted from base
        for (i, p_a) in base_paras.iter().enumerate() {
            if !target_ids.contains(&p_a.id) {
                diffs.push(ParagraphDiff {
                    kind: ParagraphDiffKind::Deleted,
                    paragraph_id: p_a.id,
                    element: p_a.kind,
                    text: p_a.text.clone(),
                    scene_heading: base_headings[i].clone(),
                });
            }
        }

        for (j, p_b) in target_paras.iter().enumerate() {
            if !base_ids.contains(&p_b.id) {
                diffs.push(ParagraphDiff {
                    kind: ParagraphDiffKind::Added,
                    paragraph_id: p_b.id,
                    element: p_b.kind,
                    text: p_b.text.clone(),
                    scene_heading: target_headings[j].clone(),
                });
            } else if let Some((i, p_a)) =
                base_paras.iter().enumerate().find(|(_, a)| a.id == p_b.id)
            {
                let scene_heading = target_headings[j]
                    .clone()
                    .or_else(|| base_headings[i].clone());
                if p_a.text == p_b.text && p_a.kind == p_b.kind {
                    diffs.push(ParagraphDiff {
                        kind: ParagraphDiffKind::Unchanged,
                        paragraph_id: p_b.id,
                        element: p_b.kind,
                        text: p_b.text.clone(),
                        scene_heading,
                    });
                } else {
                    diffs.push(ParagraphDiff {
                        kind: ParagraphDiffKind::Modified {
                            old_text: p_a.text.clone(),
                            new_text: p_b.text.clone(),
                            old_kind: p_a.kind,
                            new_kind: p_b.kind,
                        },
                        paragraph_id: p_b.id,
                        element: p_b.kind,
                        text: p_b.text.clone(),
                        scene_heading,
                    });
                }
            }
        }
    }

    let mut added_count = 0;
    let mut deleted_count = 0;
    let mut modified_count = 0;
    let mut unchanged_count = 0;

    for d in &diffs {
        match d.kind {
            ParagraphDiffKind::Added => added_count += 1,
            ParagraphDiffKind::Deleted => deleted_count += 1,
            ParagraphDiffKind::Modified { .. } => modified_count += 1,
            ParagraphDiffKind::Unchanged => unchanged_count += 1,
        }
    }

    DraftDiff {
        base_name: base_name.to_string(),
        target_name: target_name.to_string(),
        paragraphs: diffs,
        added_count,
        deleted_count,
        modified_count,
        unchanged_count,
        base_word_count: base.word_count(),
        target_word_count: target.word_count(),
        base_scene_count: base.scenes().len(),
        target_scene_count: target.scenes().len(),
    }
}

/// Compares a saved script version snapshot against a target document (e.g. current session).
pub fn compare_version_with_document(
    version: &ScriptVersion,
    target: &Document,
    target_name: &str,
) -> Result<DraftDiff, crate::Error> {
    let base_doc: Document = serde_json::from_str(&version.snapshot)
        .map_err(|e| crate::Error::Invalid(format!("Failed to parse version snapshot: {e}")))?;
    Ok(compare_documents(
        &base_doc,
        target,
        &version.name,
        target_name,
    ))
}

/// Compares two saved script version snapshots.
pub fn compare_versions(
    base_version: &ScriptVersion,
    target_version: &ScriptVersion,
) -> Result<DraftDiff, crate::Error> {
    let base_doc: Document = serde_json::from_str(&base_version.snapshot).map_err(|e| {
        crate::Error::Invalid(format!("Failed to parse base version snapshot: {e}"))
    })?;
    let target_doc: Document = serde_json::from_str(&target_version.snapshot).map_err(|e| {
        crate::Error::Invalid(format!("Failed to parse target version snapshot: {e}"))
    })?;
    Ok(compare_documents(
        &base_doc,
        &target_doc,
        &base_version.name,
        &target_version.name,
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn format_timestamp_matches_known_dates() {
        assert_eq!(format_timestamp(0), "1970-01-01 00:00:00");
        assert_eq!(format_timestamp(1_700_000_000), "2023-11-14 22:13:20");
    }

    #[test]
    fn compare_identical_documents_has_no_changes() {
        let doc = Document::default();
        let diff = compare_documents(&doc, &doc, "Base", "Target");
        assert!(!diff.has_changes());
        assert_eq!(diff.added_count, 0);
        assert_eq!(diff.deleted_count, 0);
        assert_eq!(diff.modified_count, 0);
    }

    #[test]
    fn compare_detects_additions_deletions_and_modifications() {
        let base = Document {
            paragraphs: vec![
                Paragraph::new(1, Element::SceneHeading, "INT. CABIN - DAY"),
                Paragraph::new(2, Element::Action, "A quiet morning."),
                Paragraph::new(3, Element::Character, "SARAH"),
                Paragraph::new(4, Element::Dialogue, "Good morning."),
            ],
            next_id: 10,
            ..Document::default()
        };
        base.validate().unwrap();

        let target = Document {
            paragraphs: vec![
                Paragraph::new(1, Element::SceneHeading, "INT. CABIN - DAY"),
                Paragraph::new(2, Element::Action, "A stormy morning."),
                Paragraph::new(5, Element::Action, "Thunder rumbles in the distance."),
                Paragraph::new(3, Element::Character, "SARAH"),
                Paragraph::new(4, Element::Dialogue, "Good morning."),
            ],
            next_id: 10,
            ..Document::default()
        };
        target.validate().unwrap();

        let diff = compare_documents(&base, &target, "Draft 1", "Draft 2");
        assert!(diff.has_changes());
        assert_eq!(diff.modified_count, 1); // Paragraph 2 changed text
        assert_eq!(diff.added_count, 1); // Paragraph 5 added
        assert_eq!(diff.deleted_count, 0);
        assert_eq!(diff.unchanged_count, 3);
    }
}
