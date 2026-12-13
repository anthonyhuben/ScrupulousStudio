//! Compatibility export for the Gender Analysis PDF renderer.
use crate::{Error, Result};
use scrupulous_studio_doc::GenderAnalysis;

pub fn pdf(title: &str, report: &GenderAnalysis) -> Result<Vec<u8>> {
    scrupulous_studio_analysis::gender_report::pdf(title, report)
        .map_err(|error| Error::Invalid(error.to_string()))
}
