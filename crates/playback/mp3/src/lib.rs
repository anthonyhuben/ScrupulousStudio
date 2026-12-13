//! Native MPEG Layer III decoding and encoding for Scrupulous.
//!
//! The codec implementation is vendored and adapted from the `craft-audio` revision pinned by
//! FilmCraft. All bitstream access goes through Scrupulous's local `scrupulous-studio-bitstream` crate;
//! this crate has no dependency on FilmCraft or the temporary inspiration tree.

// The copied MPEG Audio module also contains reusable Layer I/II primitives; MP3 uses its shared
// frame-header parser and synthesis tables.
#[allow(dead_code)]
mod mpa;

/// MPEG Layer III audio decoding and encoding.
pub mod mp3;
