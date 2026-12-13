//! Bounded Matroska indexing for Scrupulous's native H.264 frame extraction.
//!
//! The reader implements the EBML and Matroska element layout described by RFC 8794 and the
//! Matroska Element Specification. It indexes AVC video blocks and reads their frame payloads
//! without loading the media segment into memory.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

mod reader;

pub use reader::{MkvError, MkvFile, VideoCodec, VideoSample, VideoTrack};
