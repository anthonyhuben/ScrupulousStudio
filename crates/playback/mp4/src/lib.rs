//! Local ISO BMFF reader and H.264 muxer for ordinary, non-fragmented MP4 video files.
//!
//! The public API exposes track metadata and sample tables without decoding frames. H.264 sample
//! configuration and sample offsets are available for the next native playback stages.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

mod boxes;
mod mux;
mod reader;
mod sniff;

pub use mux::{H264Track, write_h264_mp4};
pub use reader::{Mp4Error, Mp4File, Mp4Sample, VideoCodec, VideoTrack};
pub use sniff::sniff;
