//! HTML screenplay and novel export, plus import adapter.

mod entities;
mod export;
mod import;

pub(crate) use entities::decode_named_entity;
pub use entities::{decode_html_entities, mac_roman, windows_1252};
pub(crate) use export::html_styled_text;
pub use export::{write, write_with_options};
pub(crate) use import::{clipboard_fragment_range, read_clipboard};
pub use import::{read, read_bytes};
