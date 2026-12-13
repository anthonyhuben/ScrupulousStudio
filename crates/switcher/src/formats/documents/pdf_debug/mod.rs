//! Full-evidence JSONL captures for inspecting PDF imports, with legacy bundle readers.

mod capture;
mod common;
mod corrections;
mod diagnostics;
mod jsonl;
mod model;
mod summary;

pub use capture::PdfDebugCapture;
pub use corrections::{add_correction, remove_correction, update_correction};
pub use diagnostics::summary_json;
pub use jsonl::{
    decode_page_image, decode_source_pdf, encode_bundle_jsonl, read_bundle, read_bundle_document,
    write_bundle, write_bundle_for_pages, write_failure_bundle, write_failure_bundle_for_pages,
};
pub use model::*;
