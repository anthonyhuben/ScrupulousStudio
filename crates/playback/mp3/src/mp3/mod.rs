//! MPEG-1 / MPEG-2 Audio Layer III (MP3) frame decoding and encoding.
//!
//! [`Decoder`] decodes Layer III frames one at a time: MPEG-1, the MPEG-2 lower sampling
//! frequencies and MPEG-2.5 (8-48 kHz), every bit rate (CBR or VBR), mono, stereo, dual channel
//! and joint stereo (mid/side and intensity), long, short and mixed blocks, across the bit
//! reservoir. [`InfoTag`] reads Xing / Info or VBRI metadata at the start of a file.
//!
//! The encoder writes CBR MPEG-1/2 streams for supported sample rates and bitrates.
//!
//! A clean-room encoder, written from ISO/IEC 11172-3:1993
//! (MPEG-1 Audio: §2.4.1 bit stream syntax, §2.4.2 semantics, Annex B tables, Annex C encoding
//! process) and ISO/IEC 13818-3:1998 (the lower sampling frequencies).
//!
//! - Constant bit rate: 32-320 kbit/s at 32 / 44.1 / 48 kHz (MPEG-1, two granules per frame) and
//!   8-160 kbit/s at 16 / 22.05 / 24 kHz (MPEG-2 LSF, one granule per frame).
//! - Mono, stereo, or joint stereo with frame-by-frame mid/side coding.
//! - The polyphase analysis filterbank of Annex C.1.3, the normal-block MDCT and alias reduction;
//!   long blocks only (no block switching yet).
//! - A simple psychoacoustic model (spread band energies against the threshold in quiet), the
//!   inner / outer quantization loops with scalefactors, Huffman table and region selection, and
//!   the bit reservoir (`main_data_begin`).
//! - Output: a plain stream of frames, no ID3 or Xing / Info tag, no CRC. The frames written one
//!   after another are a playable `.mp3` file.
//!
//! The sources are a local adapted copy of the codec dependency pinned by FilmCraft; no FilmCraft
//! source tree or package is needed to build this module.

// Index loops follow the specification's pseudo-code (FilmCraft allows this lint workspace-wide).
#![allow(clippy::needless_range_loop)]

mod decoder;
mod encoder;
mod filterbank;
mod huffman;
mod huffman_tables;
mod quantize;
mod stream;
mod tables;

pub use crate::mpa::{Error as FrameError, Header, Mode, Version, parse_header};
pub use decoder::{Decoder, InfoTag};
pub use encoder::{
    Config, DELAY, Encoder, Error, Result, SAMPLE_RATES, StereoMode, bitrates, nearest_bitrate,
    nearest_sample_rate,
};
pub use stream::{StreamDecoder, StreamError};
