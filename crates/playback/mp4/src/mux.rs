//! Mux length-prefixed H.264 samples into an ordinary MP4 video track.

use std::io::{self, Read, Write};

const MDAT_HEADER_SIZE: u64 = 16;

/// Metadata for one H.264 video track with uniformly timed samples in presentation order.
pub struct H264Track<'a> {
    pub width: u16,
    pub height: u16,
    pub seconds_per_sample: u32,
    pub sample_sizes: &'a [u32],
    /// One-based sample numbers in ascending order. The first sample must be a keyframe.
    pub sync_samples: &'a [u32],
    /// AVCDecoderConfigurationRecord, without its enclosing box.
    pub avcc: &'a [u8],
}

/// Write a silent MP4 to an empty output. The input starts at the first sample and contains
/// concatenated length-prefixed H.264 samples in the order listed by `track.sample_sizes`.
pub fn write_h264_mp4(
    media: impl Read,
    mut output: impl Write,
    track: &H264Track<'_>,
) -> Result<(), String> {
    if track.width == 0 || track.height == 0 || track.avcc.len() < 7 || track.avcc[0] != 1 {
        return Err("The MP4 track has invalid dimensions or AVC configuration.".into());
    }
    if track.sample_sizes.is_empty() || track.sample_sizes.contains(&0) {
        return Err("The MP4 track requires nonempty video samples.".into());
    }
    let sample_count = u32::try_from(track.sample_sizes.len())
        .map_err(|_| "The video contains too many frames for MP4.".to_owned())?;
    if track.sync_samples.first() != Some(&1)
        || track
            .sync_samples
            .last()
            .is_some_and(|&sample| sample > sample_count)
        || track.sync_samples.windows(2).any(|pair| pair[0] >= pair[1])
    {
        return Err("The MP4 track has invalid keyframe numbers.".into());
    }
    let duration = sample_count
        .checked_mul(track.seconds_per_sample)
        .filter(|&duration| duration != 0)
        .ok_or_else(|| "The total video duration is invalid for MP4.".to_owned())?;

    // With at most u32::MAX samples of u32::MAX bytes each the sum fits in u64.
    let media_bytes: u64 = track.sample_sizes.iter().map(|&size| u64::from(size)).sum();
    let mdat_size = MDAT_HEADER_SIZE
        .checked_add(media_bytes)
        .ok_or_else(|| "The encoded video is too large to store in an MP4 file.".to_owned())?;
    let ftyp = file_type_box()?;
    let moov_sizing = movie_box(track, duration, 0)?;
    let sample_offset = ftyp.len() as u64 + moov_sizing.len() as u64 + MDAT_HEADER_SIZE;
    let moov = movie_box(track, duration, sample_offset)?;
    output
        .write_all(&ftyp)
        .and_then(|()| output.write_all(&moov))
        .and_then(|()| output.write_all(&1u32.to_be_bytes()))
        .and_then(|()| output.write_all(b"mdat"))
        .and_then(|()| output.write_all(&mdat_size.to_be_bytes()))
        .map_err(|error| format!("Could not write the MP4 headers: {error}"))?;
    let copied = io::copy(&mut media.take(media_bytes), &mut output)
        .and_then(|copied| output.flush().map(|()| copied))
        .map_err(|error| format!("Could not finish the MP4 file: {error}"))?;
    if copied != media_bytes {
        return Err("The encoded video data ended before the last MP4 sample.".into());
    }
    Ok(())
}

fn file_type_box() -> Result<Vec<u8>, String> {
    let mut body = Vec::with_capacity(24);
    body.extend_from_slice(b"isom");
    push_u32(&mut body, 0x200);
    body.extend_from_slice(b"isomiso2avc1mp41");
    atom(*b"ftyp", &body)
}

fn movie_box(track: &H264Track<'_>, duration: u32, sample_offset: u64) -> Result<Vec<u8>, String> {
    let mut children = Vec::new();
    children.extend_from_slice(&movie_header_box(duration)?);
    children.extend_from_slice(&track_box(track, duration, sample_offset)?);
    atom(*b"moov", &children)
}

fn movie_header_box(duration: u32) -> Result<Vec<u8>, String> {
    let mut body = Vec::with_capacity(96);
    push_u32(&mut body, 0);
    push_u32(&mut body, 0);
    push_u32(&mut body, 1);
    push_u32(&mut body, duration);
    push_u32(&mut body, 0x0001_0000);
    push_u16(&mut body, 0x0100);
    push_u16(&mut body, 0);
    push_u32(&mut body, 0);
    push_u32(&mut body, 0);
    push_matrix(&mut body);
    for _ in 0..6 {
        push_u32(&mut body, 0);
    }
    push_u32(&mut body, 2);
    full_atom(*b"mvhd", 0, 0, &body)
}

fn track_box(track: &H264Track<'_>, duration: u32, sample_offset: u64) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    body.extend_from_slice(&track_header_box(track.width, track.height, duration)?);
    body.extend_from_slice(&media_box(track, duration, sample_offset)?);
    atom(*b"trak", &body)
}

fn track_header_box(width: u16, height: u16, duration: u32) -> Result<Vec<u8>, String> {
    let mut body = Vec::with_capacity(80);
    push_u32(&mut body, 0);
    push_u32(&mut body, 0);
    push_u32(&mut body, 1);
    push_u32(&mut body, 0);
    push_u32(&mut body, duration);
    push_u32(&mut body, 0);
    push_u32(&mut body, 0);
    push_u16(&mut body, 0);
    push_u16(&mut body, 0);
    push_u16(&mut body, 0);
    push_u16(&mut body, 0);
    push_matrix(&mut body);
    push_u32(&mut body, u32::from(width) << 16);
    push_u32(&mut body, u32::from(height) << 16);
    full_atom(*b"tkhd", 0, 7, &body)
}

fn media_box(track: &H264Track<'_>, duration: u32, sample_offset: u64) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    body.extend_from_slice(&media_header_box(duration)?);
    body.extend_from_slice(&handler_box()?);
    body.extend_from_slice(&media_information_box(track, sample_offset)?);
    atom(*b"mdia", &body)
}

fn media_header_box(duration: u32) -> Result<Vec<u8>, String> {
    let mut body = Vec::with_capacity(20);
    push_u32(&mut body, 0);
    push_u32(&mut body, 0);
    push_u32(&mut body, 1);
    push_u32(&mut body, duration);
    push_u16(&mut body, 0x55c4); // und
    push_u16(&mut body, 0);
    full_atom(*b"mdhd", 0, 0, &body)
}

fn handler_box() -> Result<Vec<u8>, String> {
    let mut body = Vec::with_capacity(32);
    push_u32(&mut body, 0);
    body.extend_from_slice(b"vide");
    body.extend_from_slice(&[0; 12]);
    body.extend_from_slice(b"VideoHandler\0");
    full_atom(*b"hdlr", 0, 0, &body)
}

fn media_information_box(track: &H264Track<'_>, sample_offset: u64) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    body.extend_from_slice(&video_media_header_box()?);
    body.extend_from_slice(&data_information_box()?);
    body.extend_from_slice(&sample_table_box(track, sample_offset)?);
    atom(*b"minf", &body)
}

fn video_media_header_box() -> Result<Vec<u8>, String> {
    let mut body = Vec::with_capacity(8);
    push_u16(&mut body, 0);
    push_u16(&mut body, 0);
    push_u16(&mut body, 0);
    full_atom(*b"vmhd", 0, 1, &body)
}

fn data_information_box() -> Result<Vec<u8>, String> {
    let url = full_atom(*b"url ", 0, 1, &[])?;
    let mut dref_body = Vec::with_capacity(4 + url.len());
    push_u32(&mut dref_body, 1);
    dref_body.extend_from_slice(&url);
    let dref = full_atom(*b"dref", 0, 0, &dref_body)?;
    atom(*b"dinf", &dref)
}

fn sample_table_box(track: &H264Track<'_>, sample_offset: u64) -> Result<Vec<u8>, String> {
    let mut body = Vec::new();
    body.extend_from_slice(&sample_description_box(
        track.width,
        track.height,
        track.avcc,
    )?);
    body.extend_from_slice(&time_to_sample_box(
        track.sample_sizes.len(),
        track.seconds_per_sample,
    )?);
    body.extend_from_slice(&sample_to_chunk_box(track.sample_sizes.len())?);
    body.extend_from_slice(&sample_size_box(track.sample_sizes)?);
    body.extend_from_slice(&chunk_offset_box(sample_offset)?);
    body.extend_from_slice(&sync_sample_box(track.sync_samples)?);
    atom(*b"stbl", &body)
}

fn sample_description_box(width: u16, height: u16, avcc: &[u8]) -> Result<Vec<u8>, String> {
    let avcc = atom(*b"avcC", avcc)?;
    let mut entry = Vec::with_capacity(78 + avcc.len());
    entry.extend_from_slice(&[0; 6]);
    push_u16(&mut entry, 1);
    push_u16(&mut entry, 0);
    push_u16(&mut entry, 0);
    entry.extend_from_slice(&[0; 12]);
    push_u16(&mut entry, width);
    push_u16(&mut entry, height);
    push_u32(&mut entry, 0x0048_0000);
    push_u32(&mut entry, 0x0048_0000);
    push_u32(&mut entry, 0);
    push_u16(&mut entry, 1);
    entry.extend_from_slice(&[0; 32]);
    push_u16(&mut entry, 0x0018);
    push_u16(&mut entry, 0xffff);
    entry.extend_from_slice(&avcc);
    let avc1 = atom(*b"avc1", &entry)?;
    let mut body = Vec::with_capacity(4 + avc1.len());
    push_u32(&mut body, 1);
    body.extend_from_slice(&avc1);
    full_atom(*b"stsd", 0, 0, &body)
}

fn time_to_sample_box(sample_count: usize, duration: u32) -> Result<Vec<u8>, String> {
    let count = u32::try_from(sample_count)
        .map_err(|_| "The video contains too many frames for MP4.".to_owned())?;
    let mut body = Vec::with_capacity(12);
    push_u32(&mut body, 1);
    push_u32(&mut body, count);
    push_u32(&mut body, duration);
    full_atom(*b"stts", 0, 0, &body)
}

fn sample_to_chunk_box(sample_count: usize) -> Result<Vec<u8>, String> {
    let count = u32::try_from(sample_count)
        .map_err(|_| "The video contains too many frames for MP4.".to_owned())?;
    let mut body = Vec::with_capacity(16);
    push_u32(&mut body, 1);
    push_u32(&mut body, 1);
    push_u32(&mut body, count);
    push_u32(&mut body, 1);
    full_atom(*b"stsc", 0, 0, &body)
}

fn sample_size_box(sample_sizes: &[u32]) -> Result<Vec<u8>, String> {
    let count = u32::try_from(sample_sizes.len())
        .map_err(|_| "The video contains too many frames for MP4.".to_owned())?;
    let mut body = Vec::with_capacity(8 + sample_sizes.len().saturating_mul(4));
    push_u32(&mut body, 0);
    push_u32(&mut body, count);
    for &size in sample_sizes {
        push_u32(&mut body, size);
    }
    full_atom(*b"stsz", 0, 0, &body)
}

fn chunk_offset_box(offset: u64) -> Result<Vec<u8>, String> {
    let mut body = Vec::with_capacity(12);
    push_u32(&mut body, 1);
    push_u64(&mut body, offset);
    full_atom(*b"co64", 0, 0, &body)
}

fn sync_sample_box(sync_samples: &[u32]) -> Result<Vec<u8>, String> {
    let count = u32::try_from(sync_samples.len())
        .map_err(|_| "The video contains too many keyframes for MP4.".to_owned())?;
    let mut body = Vec::with_capacity(4 + sync_samples.len().saturating_mul(4));
    push_u32(&mut body, count);
    for &sample in sync_samples {
        push_u32(&mut body, sample);
    }
    full_atom(*b"stss", 0, 0, &body)
}

fn full_atom(kind: [u8; 4], version: u8, flags: u32, body: &[u8]) -> Result<Vec<u8>, String> {
    let mut payload = Vec::with_capacity(4 + body.len());
    payload.push(version);
    payload.push(((flags >> 16) & 0xff) as u8);
    payload.push(((flags >> 8) & 0xff) as u8);
    payload.push((flags & 0xff) as u8);
    payload.extend_from_slice(body);
    atom(kind, &payload)
}

fn atom(kind: [u8; 4], payload: &[u8]) -> Result<Vec<u8>, String> {
    let size = payload
        .len()
        .checked_add(8)
        .and_then(|size| u32::try_from(size).ok())
        .ok_or_else(|| "The MP4 metadata is too large to store.".to_owned())?;
    let mut bytes = Vec::with_capacity(size as usize);
    push_u32(&mut bytes, size);
    bytes.extend_from_slice(&kind);
    bytes.extend_from_slice(payload);
    Ok(bytes)
}

fn push_matrix(bytes: &mut Vec<u8>) {
    for value in [0x0001_0000, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
        push_u32(bytes, value);
    }
}

fn push_u16(bytes: &mut Vec<u8>, value: u16) {
    bytes.extend_from_slice(&value.to_be_bytes());
}

fn push_u32(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_be_bytes());
}

fn push_u64(bytes: &mut Vec<u8>, value: u64) {
    bytes.extend_from_slice(&value.to_be_bytes());
}
