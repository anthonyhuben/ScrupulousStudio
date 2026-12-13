use super::{extract_ref_id, find_subsequence, index_objects};

/// Describes a PDF encryption mode that this importer cannot decrypt.
pub(in crate::pdf_import) fn unsupported_encryption(bytes: &[u8]) -> Option<&'static str> {
    let marker = b"/Encrypt";
    let position = bytes
        .windows(marker.len())
        .rposition(|window| window == marker)?;
    let object_id = extract_ref_id(&bytes[position..], marker)?;
    let objects = index_objects(bytes);
    let dictionary = objects.get(&object_id)?;

    if find_subsequence(dictionary, b"/Filter/Standard").is_none()
        && find_subsequence(dictionary, b"/Filter /Standard").is_none()
    {
        return None;
    }

    let is_revision_six = find_subsequence(dictionary, b"/R 6").is_some()
        || find_subsequence(dictionary, b"/R/6").is_some();
    let is_aes_256 = find_subsequence(dictionary, b"/AESV3").is_some();
    if is_revision_six && is_aes_256 {
        Some("AES-256 PDF encryption (revision 6)")
    } else {
        Some("PDF standard encryption")
    }
}
