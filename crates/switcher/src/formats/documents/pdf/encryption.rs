use super::PdfPassword;
use crate::{Error, Result};
use lopdf::encryption::{
    EncryptionState, EncryptionVersion, Permissions,
    crypt_filters::{Aes256CryptFilter, CryptFilter},
};
use rand::RngExt;
use std::{collections::BTreeMap, sync::Arc};

/// Applies PDF 2.0 AES-256 open-password protection to a completed PDF.
pub(crate) fn apply_pdf_password(pdf: &[u8], password: &PdfPassword) -> Result<Vec<u8>> {
    let mut document = lopdf::Document::load_mem(pdf).map_err(|error| {
        Error::Invalid(format!("Could not prepare the PDF for encryption: {error}"))
    })?;
    document.version = "2.0".into();

    let mut file_encryption_key = [0_u8; 32];
    rand::rng().fill(&mut file_encryption_key);
    let crypt_filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let version = EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(b"StdCF".to_vec(), crypt_filter)]),
        file_encryption_key: &file_encryption_key,
        stream_filter: b"StdCF".to_vec(),
        string_filter: b"StdCF".to_vec(),
        owner_password: password.as_str(),
        user_password: password.as_str(),
        permissions: Permissions::all(),
    };
    let encryption = EncryptionState::try_from(version)
        .map_err(|error| Error::Invalid(format!("Could not configure PDF encryption: {error}")))?;
    document
        .encrypt(&encryption)
        .map_err(|error| Error::Invalid(format!("Could not encrypt the PDF: {error}")))?;

    let mut encrypted = Vec::new();
    document
        .save_to(&mut encrypted)
        .map_err(|error| Error::Invalid(format!("Could not save the encrypted PDF: {error}")))?;
    Ok(encrypted)
}
