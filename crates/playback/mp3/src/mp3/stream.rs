//! Byte-stream MP3 decoding, including ID3v2 tags and optional compressed-source looping.

use super::{Decoder, Header, InfoTag, parse_header};

/// A malformed or unsupported MP3 byte stream.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum StreamError {
    /// No complete Layer III frame could be decoded.
    #[error("no decodable MPEG Layer III frames found")]
    NoFrames,
}

/// Decodes an MP3 byte slice a frame at a time into interleaved floating-point samples.
///
/// ID3v2 headers and Xing/Info metadata frames are skipped. The compressed input is borrowed and
/// only the current decoded frame is buffered. Call [`StreamDecoder::looped`] to restart from the
/// beginning when the input ends.
pub struct StreamDecoder<'a> {
    bytes: &'a [u8],
    start: usize,
    cursor: usize,
    decoder: Decoder,
    channels: usize,
    sample_rate: u32,
    total_samples_hint: Option<usize>,
    samples: Vec<f32>,
    sample_index: usize,
    looped: bool,
}

impl<'a> StreamDecoder<'a> {
    /// Opens a borrowed MP3 stream, returning an error if it contains no decodable audio frames.
    pub fn new(bytes: &'a [u8]) -> Result<Self, StreamError> {
        let start = id3v2_end(bytes);
        let (at, header) = find_mp3_frame(bytes, start).ok_or(StreamError::NoFrames)?;
        let first_frame_end = at
            .checked_add(header.frame_bytes)
            .ok_or(StreamError::NoFrames)?;
        let metadata = bytes.get(at..first_frame_end).and_then(InfoTag::parse);
        let total_samples_hint = metadata
            .and_then(|tag| tag.frames)
            .and_then(|frames| usize::try_from(frames).ok())
            .and_then(|frames| frames.checked_mul(header.samples()))
            .and_then(|samples| samples.checked_mul(header.channels()));
        let mut stream = Self {
            bytes,
            start,
            cursor: start,
            decoder: Decoder::new(),
            channels: header.channels(),
            sample_rate: header.sample_rate,
            total_samples_hint,
            samples: Vec::new(),
            sample_index: 0,
            looped: false,
        };
        if !stream.decode_next_frame() {
            return Err(StreamError::NoFrames);
        }
        Ok(stream)
    }

    /// Output channel count.
    pub fn channels(&self) -> usize {
        self.channels
    }

    /// Output samples per second per channel.
    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Interleaved sample count reported by the stream's Xing/Info or VBRI tag, when present.
    pub fn total_samples_hint(&self) -> Option<usize> {
        self.total_samples_hint
    }

    /// Restarts from the compressed input when the end of the stream is reached.
    pub fn looped(mut self) -> Self {
        self.looped = true;
        self
    }

    fn decode_next_frame(&mut self) -> bool {
        let mut pass = 0;
        loop {
            while let Some((at, header)) = find_mp3_frame(self.bytes, self.cursor) {
                let Some(end) = at.checked_add(header.frame_bytes) else {
                    self.cursor = at.saturating_add(1);
                    continue;
                };
                self.cursor = end;
                if header.channels() != self.channels || header.sample_rate != self.sample_rate {
                    continue;
                }
                let Some(frame_bytes) = self.bytes.get(at..end) else {
                    continue;
                };
                let Ok(frame) = self.decoder.decode(frame_bytes) else {
                    continue;
                };
                // Xing/Info frames carry stream metadata but no sound. Decode them first so their
                // reservoir state is available to subsequent audio frames.
                if InfoTag::parse(frame_bytes).is_some() {
                    continue;
                }
                let Some(sample_count) = frame.channels.first().map(Vec::len) else {
                    continue;
                };
                if sample_count == 0
                    || frame.channels.len() != self.channels
                    || frame
                        .channels
                        .iter()
                        .any(|channel| channel.len() != sample_count)
                {
                    continue;
                }
                self.samples.clear();
                self.samples
                    .reserve(sample_count.saturating_mul(self.channels));
                for index in 0..sample_count {
                    for channel in &frame.channels {
                        if let Some(&sample) = channel.get(index) {
                            self.samples.push(sample);
                        }
                    }
                }
                self.sample_index = 0;
                if !self.samples.is_empty() {
                    return true;
                }
            }

            if self.looped && pass == 0 {
                self.cursor = self.start;
                self.decoder.reset();
                pass += 1;
            } else {
                return false;
            }
        }
    }
}

impl Iterator for StreamDecoder<'_> {
    type Item = f32;

    fn next(&mut self) -> Option<Self::Item> {
        if self.sample_index >= self.samples.len() && !self.decode_next_frame() {
            return None;
        }
        let sample = self.samples.get(self.sample_index).copied();
        self.sample_index = self.sample_index.saturating_add(1);
        sample
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, None)
    }
}

fn id3v2_end(bytes: &[u8]) -> usize {
    if bytes.get(..3) != Some(b"ID3") || bytes.len() < 10 {
        return 0;
    }
    let size_bytes = &bytes[6..10];
    if size_bytes.iter().any(|byte| byte & 0x80 != 0) {
        return 0;
    }
    let size = (usize::from(size_bytes[0]) << 21)
        | (usize::from(size_bytes[1]) << 14)
        | (usize::from(size_bytes[2]) << 7)
        | usize::from(size_bytes[3]);
    let footer = usize::from(bytes[3] == 4 && bytes[5] & 0x10 != 0) * 10;
    10usize
        .checked_add(size)
        .and_then(|end| end.checked_add(footer))
        .filter(|&end| end <= bytes.len())
        .unwrap_or(0)
}

fn find_mp3_frame(bytes: &[u8], start: usize) -> Option<(usize, Header)> {
    let mut at = start;
    while at.checked_add(4).is_some_and(|end| end <= bytes.len()) {
        let parsed = bytes.get(at..).and_then(|tail| parse_header(tail).ok());
        if let Some(header) = parsed.filter(|header| header.layer == 3 && header.frame_bytes >= 4)
            && at
                .checked_add(header.frame_bytes)
                .is_some_and(|end| end <= bytes.len())
        {
            return Some((at, header));
        }
        at = at.saturating_add(1);
    }
    None
}
