//! Safe bridge for Finder's macOS open-document Apple Event.

#[cfg(target_os = "macos")]
// SAFETY: This is the isolated Objective-C boundary. All unsafe registration and message
// sends are kept behind the safe `install` API exposed by this crate.
#[allow(unsafe_code)]
mod macos;

#[cfg(target_os = "macos")]
pub use macos::{OpenDocumentHandler, install};
