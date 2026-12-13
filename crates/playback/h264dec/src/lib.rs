//! Local pure-Rust H.264/AVC decoder used with Scrupulous's MP4 reader.
//!
//! This crate contains the H.264 decoder adapted from the MIT/Apache-2.0 licensed
//! `craft-video` implementation. Container access and bitstream helpers are supplied locally by
//! Scrupulous crates.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

pub mod budget;
pub mod h264;
