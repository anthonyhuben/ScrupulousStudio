use super::model::{
    FORMAT_VERSION, PdfDebugBundle, PdfDebugChange, PdfDebugChangeAction, PdfDebugCorrection,
    PdfDebugCorrectionCategory,
};
use crate::{Error, Result};
use std::time::{SystemTime, UNIX_EPOCH};

/// Add a user-authored correction and append a full before/after change record.
pub fn add_correction(
    bundle: &mut PdfDebugBundle,
    page_number: Option<usize>,
    category: PdfDebugCorrectionCategory,
    incorrect_import: String,
    expected_result: String,
    details: String,
) -> Result<PdfDebugCorrection> {
    validate_correction(bundle, page_number, &expected_result)?;
    let id = bundle
        .corrections
        .iter()
        .map(|correction| correction.id)
        .chain(bundle.change_log.iter().map(|change| change.correction_id))
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| Error::Invalid("PDF debug correction ID limit reached".into()))?;
    let timestamp = next_change_timestamp(bundle);
    let correction = PdfDebugCorrection {
        id,
        page_number,
        category,
        incorrect_import,
        expected_result,
        details,
        created_at_unix_ms: timestamp,
        updated_at_unix_ms: timestamp,
        created_at_utc: format_unix_millis(timestamp),
        updated_at_utc: format_unix_millis(timestamp),
    };
    append_change(
        bundle,
        PdfDebugChangeAction::CorrectionAdded,
        id,
        None,
        Some(correction.clone()),
        timestamp,
    )?;
    bundle.version = FORMAT_VERSION;
    bundle.corrections.push(correction.clone());
    Ok(correction)
}

/// Update a correction without losing its earlier value from the change log.
pub fn update_correction(
    bundle: &mut PdfDebugBundle,
    correction_id: u64,
    page_number: Option<usize>,
    category: PdfDebugCorrectionCategory,
    incorrect_import: String,
    expected_result: String,
    details: String,
) -> Result<PdfDebugCorrection> {
    validate_correction(bundle, page_number, &expected_result)?;
    let index = bundle
        .corrections
        .iter()
        .position(|correction| correction.id == correction_id)
        .ok_or_else(|| Error::Invalid(format!("PDF debug correction {correction_id} not found")))?;
    let before = bundle.corrections[index].clone();
    let timestamp = next_change_timestamp(bundle);
    let after = PdfDebugCorrection {
        id: correction_id,
        page_number,
        category,
        incorrect_import,
        expected_result,
        details,
        created_at_unix_ms: before.created_at_unix_ms,
        updated_at_unix_ms: timestamp,
        created_at_utc: before.created_at_utc.clone(),
        updated_at_utc: format_unix_millis(timestamp),
    };
    append_change(
        bundle,
        PdfDebugChangeAction::CorrectionUpdated,
        correction_id,
        Some(before),
        Some(after.clone()),
        timestamp,
    )?;
    bundle.version = FORMAT_VERSION;
    bundle.corrections[index] = after.clone();
    Ok(after)
}

/// Remove a correction while retaining its former value in the change log.
pub fn remove_correction(bundle: &mut PdfDebugBundle, correction_id: u64) -> Result<()> {
    let index = bundle
        .corrections
        .iter()
        .position(|correction| correction.id == correction_id)
        .ok_or_else(|| Error::Invalid(format!("PDF debug correction {correction_id} not found")))?;
    let before = bundle.corrections[index].clone();
    let timestamp = next_change_timestamp(bundle);
    append_change(
        bundle,
        PdfDebugChangeAction::CorrectionRemoved,
        correction_id,
        Some(before),
        None,
        timestamp,
    )?;
    bundle.version = FORMAT_VERSION;
    bundle.corrections.remove(index);
    Ok(())
}

fn validate_correction(
    bundle: &PdfDebugBundle,
    page_number: Option<usize>,
    expected_result: &str,
) -> Result<()> {
    if !bundle.import_completed {
        return Err(Error::Invalid(
            "Corrections can only be added to a completed PDF import".into(),
        ));
    }
    if let Some(page_number) = page_number
        && !bundle
            .pages
            .iter()
            .any(|page| page.page_number == page_number)
    {
        return Err(Error::Invalid(format!(
            "PDF debug bundle has no page {page_number}"
        )));
    }
    if expected_result.trim().is_empty() {
        return Err(Error::Invalid(
            "A correction must describe the expected result".into(),
        ));
    }
    Ok(())
}

fn next_change_timestamp(bundle: &PdfDebugBundle) -> u64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis().min(u128::from(u64::MAX)) as u64)
        .unwrap_or_default();
    now.max(
        bundle
            .change_log
            .iter()
            .map(|change| change.recorded_at_unix_ms)
            .max()
            .map(|timestamp| timestamp.saturating_add(1))
            .unwrap_or_default(),
    )
}

fn format_unix_millis(timestamp: u64) -> String {
    let seconds = timestamp / 1_000;
    let millis = timestamp % 1_000;
    let days = (seconds / 86_400) as i64;
    let seconds_in_day = seconds % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    if month <= 2 {
        year += 1;
    }
    let hour = seconds_in_day / 3_600;
    let minute = seconds_in_day % 3_600 / 60;
    let second = seconds_in_day % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

fn append_change(
    bundle: &mut PdfDebugBundle,
    action: PdfDebugChangeAction,
    correction_id: u64,
    before: Option<PdfDebugCorrection>,
    after: Option<PdfDebugCorrection>,
    recorded_at_unix_ms: u64,
) -> Result<()> {
    let sequence = bundle
        .change_log
        .iter()
        .map(|change| change.sequence)
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or_else(|| Error::Invalid("PDF debug change log limit reached".into()))?;
    bundle.change_log.push(PdfDebugChange {
        sequence,
        recorded_at_unix_ms,
        recorded_at_utc: format_unix_millis(recorded_at_unix_ms),
        action,
        correction_id,
        before,
        after,
    });
    Ok(())
}
