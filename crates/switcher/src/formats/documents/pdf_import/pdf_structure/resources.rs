//! Page resource lookup, XObject discovery, and content-stream selection.
mod color_spaces;
mod content_streams;
mod resource_dict;
mod xobjects;

pub(in crate::pdf_import) use color_spaces::*;
pub(in crate::pdf_import) use content_streams::*;
pub(in crate::pdf_import) use resource_dict::*;
pub(in crate::pdf_import) use xobjects::*;
