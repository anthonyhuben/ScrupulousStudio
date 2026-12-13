mod byte_search;
mod encryption;
mod filters;
mod objects;
mod pages;
mod references;
mod resources;
mod streams;

pub(in crate::pdf_import) use byte_search::*;
pub(in crate::pdf_import) use encryption::*;
pub(in crate::pdf_import) use filters::*;
pub(in crate::pdf_import) use objects::*;
pub(in crate::pdf_import) use pages::*;
pub(in crate::pdf_import) use references::*;
pub(in crate::pdf_import) use resources::*;
pub(in crate::pdf_import) use streams::*;

/// Returns the PDF payload from a plain PDF or a narrowly recognized RTFD wrapper.
/// The wrapper form is accepted only when its signature is exact and a complete PDF
/// marker pair is present, so arbitrary files are not treated as embedded PDFs.
pub(in crate::pdf_import) fn pdf_payload(bytes: &[u8]) -> Option<&[u8]> {
    if bytes.starts_with(b"%PDF") {
        return Some(bytes);
    }
    if !bytes.starts_with(b"rtfd\0") {
        return None;
    }

    let pdf_start = find_subsequence(bytes, b"%PDF-")?;
    let tail_start = bytes.len().saturating_sub(1024).max(pdf_start);
    let eof_relative = find_subsequence(&bytes[tail_start..], b"%%EOF")?;
    let eof_end = tail_start + eof_relative + b"%%EOF".len();
    (pdf_start < eof_end).then_some(&bytes[pdf_start..eof_end])
}
