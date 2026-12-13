//! Collect and emit side-by-side dialogue clusters from screenplay PDF rows.
use super::super::model::LineFragment;
use super::super::screenplay::{
    emit_dual_cluster, is_character_cue_line, is_valid_dual_dialogue_start,
};
use crate::Result;
use scrupulous_studio_doc::Document;

/// Imports a dual-dialogue cluster starting at `row_idx` and returns the first row after it.
pub(super) fn try_import_dual_dialogue(
    doc: &mut Document,
    rows: &[Vec<&LineFragment>],
    row_idx: usize,
) -> Result<Option<usize>> {
    let row = &rows[row_idx];
    if row.len() != 2 || !is_valid_dual_dialogue_start(row) {
        return Ok(None);
    }

    let [left_cue, right_cue] = row[..] else {
        return Ok(None);
    };
    let gutter = (left_cue.min_x + right_cue.min_x) * 0.5;
    let mut left_cluster = vec![left_cue];
    let mut right_cluster = vec![right_cue];
    let mut scan_idx = row_idx + 1;
    while scan_idx < rows.len() {
        let row = &rows[scan_idx];
        match row.as_slice() {
            [left, right]
                if !((left.min_x - left_cue.min_x).abs() <= 18.0
                    && (right.min_x - right_cue.min_x).abs() <= 18.0
                    && is_valid_dual_dialogue_start(row))
                    && follows(&left_cluster, left)
                    && follows(&right_cluster, right) =>
            {
                left_cluster.push(left);
                right_cluster.push(right);
            }
            [line] => {
                // A cue in the ordinary single-speaker column can follow dual
                // dialogue. An uppercase line in either speech column can still be spoken.
                let single_cue = line.min_x > left_cue.min_x + 25.0
                    && line.min_x < right_cue.min_x - 25.0
                    && (225.0..=315.0).contains(&line.min_x)
                    && is_character_cue_line(&line.text)
                    && rows.get(scan_idx + 1).is_some_and(|next| {
                        matches!(next.as_slice(), [speech] if speech.min_x < line.min_x - 35.0
                            && (0.0..=20.0).contains(&(speech.y - line.y)))
                    });
                if single_cue {
                    break;
                }
                let cluster = if line.min_x < gutter {
                    &mut left_cluster
                } else {
                    &mut right_cluster
                };
                if !follows(cluster, line) {
                    break;
                }
                cluster.push(line);
            }
            _ => {
                break;
            }
        }
        scan_idx += 1;
    }
    // Two isolated fragments can also be words on opposite sides of an
    // action row. Keep empty cue pairs only with the usual two cue indents.
    if left_cluster.len() < 2
        && right_cluster.len() < 2
        && !((140.0..=225.0).contains(&left_cue.min_x)
            && (340.0..=435.0).contains(&right_cue.min_x))
    {
        return Ok(None);
    }

    emit_dual_cluster(doc, left_cluster, false)?;
    emit_dual_cluster(doc, right_cluster, true)?;
    Ok(Some(scan_idx))
}

fn follows(cluster: &[&LineFragment], line: &LineFragment) -> bool {
    cluster.last().is_some_and(|last| {
        (2.2..=20.0).contains(&(line.y - last.y))
            && (cluster.len() > 1 || line.min_x <= last.min_x + 12.0)
    })
}
