use std::{
    io::{Read, Seek, SeekFrom},
    ops::Range,
};

use thiserror::Error;

use crate::boxes::{self, Atom};

const MAX_MOOV_SIZE: u64 = 128 * 1024 * 1024;
const MAX_SAMPLES: usize = 2_000_000;
const MAX_SAMPLE_BYTES: u32 = 256 * 1024 * 1024;

#[derive(Debug, Error)]
pub enum Mp4Error {
    #[error("MP4 I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid MP4: {0}")]
    Invalid(&'static str),
    #[error("unsupported MP4: {0}")]
    Unsupported(&'static str),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VideoCodec {
    H264,
    Other([u8; 4]),
}

#[derive(Clone, Debug)]
pub struct Mp4Sample {
    pub offset: u64,
    pub size: u32,
    pub duration: u32,
    pub decode_time: u64,
    pub presentation_time: i64,
    pub is_sync: bool,
}

#[derive(Clone, Debug)]
pub struct VideoTrack {
    pub codec: VideoCodec,
    pub width: u16,
    pub height: u16,
    pub timescale: u32,
    /// Sum of decode sample durations in the track timescale.
    pub duration: u64,
    /// Estimated nominal rate from sample durations, when the track has regular timing.
    pub frame_rate: Option<f64>,
    /// AVCDecoderConfigurationRecord for `avc1` / `avc3`, empty for other codecs.
    pub avcc: Vec<u8>,
    pub samples: Vec<Mp4Sample>,
}

#[derive(Clone, Debug)]
pub struct Mp4File {
    pub video_tracks: Vec<VideoTrack>,
    pub file_size: u64,
}

impl Mp4File {
    /// Parse the movie and video sample tables from a seekable MP4 or QuickTime file.
    /// Fragmented movies and malformed or oversized indexes return an error.
    pub fn parse<R: Read + Seek>(reader: &mut R) -> Result<Self, Mp4Error> {
        let file_size = reader.seek(SeekFrom::End(0))?;
        if file_size < 8 {
            return Err(Mp4Error::Invalid("file is too short"));
        }

        let mut moov = None;
        let mut media_ranges = Vec::new();
        let mut offset = 0u64;
        let mut top_level_count = 0usize;
        while offset < file_size {
            top_level_count += 1;
            if top_level_count > 100_000 {
                return Err(Mp4Error::Invalid("too many top-level boxes"));
            }
            let header = boxes::read_header(reader, offset, file_size)?;
            if header.kind == *b"moov" {
                if moov.is_some() {
                    return Err(Mp4Error::Invalid("multiple movie boxes"));
                }
                let payload_size = header
                    .size
                    .checked_sub(header.header_size)
                    .ok_or(Mp4Error::Invalid("invalid movie box size"))?;
                if payload_size > MAX_MOOV_SIZE {
                    return Err(Mp4Error::Invalid("movie metadata exceeds the size limit"));
                }
                let payload_len = usize::try_from(payload_size)
                    .map_err(|_| Mp4Error::Invalid("movie metadata is too large"))?;
                let payload_start = offset
                    .checked_add(header.header_size)
                    .ok_or(Mp4Error::Invalid("movie box offset overflow"))?;
                reader.seek(SeekFrom::Start(payload_start))?;
                let mut data = Vec::new();
                data.try_reserve_exact(payload_len)
                    .map_err(|_| Mp4Error::Invalid("could not allocate movie metadata"))?;
                data.resize(payload_len, 0);
                reader.read_exact(&mut data)?;
                moov = Some(data);
            } else if header.kind == *b"mdat" {
                if media_ranges.len() >= 10_000 {
                    return Err(Mp4Error::Invalid("too many media data boxes"));
                }
                let start = offset
                    .checked_add(header.header_size)
                    .ok_or(Mp4Error::Invalid("media data offset overflow"))?;
                media_ranges.push(start..header.end);
            } else if header.kind == *b"moof" {
                return Err(Mp4Error::Unsupported("fragmented MP4"));
            }
            offset = header.end;
        }
        media_ranges.sort_by_key(|range| range.start);

        let moov = moov.ok_or(Mp4Error::Invalid("movie box is missing"))?;
        let movie_atoms = boxes::children(&moov)?;
        let mut video_tracks = Vec::new();
        for track_atom in movie_atoms.iter().filter(|atom| atom.kind == *b"trak") {
            if let Some(track) = parse_video_track(track_atom, &media_ranges, file_size)? {
                video_tracks.push(track);
            }
        }
        if video_tracks.is_empty() {
            return Err(Mp4Error::Unsupported("no video track"));
        }
        Ok(Mp4File {
            video_tracks,
            file_size,
        })
    }

    /// Read one indexed video sample from the same file used to parse the index.
    pub fn read_sample<R: Read + Seek>(
        &self,
        reader: &mut R,
        track_index: usize,
        sample_index: usize,
    ) -> Result<Vec<u8>, Mp4Error> {
        let track = self
            .video_tracks
            .get(track_index)
            .ok_or(Mp4Error::Invalid("video track index is out of range"))?;
        let sample = track
            .samples
            .get(sample_index)
            .ok_or(Mp4Error::Invalid("sample index is out of range"))?;
        if sample.size > MAX_SAMPLE_BYTES {
            return Err(Mp4Error::Invalid("sample exceeds the size limit"));
        }
        let length = usize::try_from(sample.size)
            .map_err(|_| Mp4Error::Invalid("sample is too large for this platform"))?;
        let mut data = Vec::new();
        data.try_reserve_exact(length)
            .map_err(|_| Mp4Error::Invalid("could not allocate sample memory"))?;
        data.resize(length, 0);
        reader.seek(SeekFrom::Start(sample.offset))?;
        reader.read_exact(&mut data)?;
        Ok(data)
    }
}

#[derive(Clone, Copy)]
struct StscEntry {
    first_chunk: u32,
    samples_per_chunk: u32,
}

fn parse_video_track(
    track_atom: &Atom<'_>,
    media_ranges: &[Range<u64>],
    file_size: u64,
) -> Result<Option<VideoTrack>, Mp4Error> {
    let track_atoms = boxes::children(track_atom.payload)?;
    let Some(mdia) = boxes::find(&track_atoms, *b"mdia") else {
        return Ok(None);
    };
    let media_atoms = boxes::children(mdia.payload)?;
    let Some(handler) = boxes::find(&media_atoms, *b"hdlr") else {
        return Err(Mp4Error::Invalid("track handler is missing"));
    };
    if handler.payload.get(8..12) != Some(&b"vide"[..]) {
        return Ok(None);
    }
    let mdhd = boxes::find(&media_atoms, *b"mdhd")
        .ok_or(Mp4Error::Invalid("video media header is missing"))?;
    let timescale = parse_timescale(mdhd.payload)?;
    if timescale == 0 {
        return Err(Mp4Error::Invalid("video track has a zero timescale"));
    }
    let minf = boxes::find(&media_atoms, *b"minf")
        .ok_or(Mp4Error::Invalid("video media information is missing"))?;
    let minf_atoms = boxes::children(minf.payload)?;
    let stbl = boxes::find(&minf_atoms, *b"stbl")
        .ok_or(Mp4Error::Invalid("video sample table is missing"))?;
    let table_atoms = boxes::children(stbl.payload)?;
    let stsd = boxes::find(&table_atoms, *b"stsd")
        .ok_or(Mp4Error::Invalid("sample description is missing"))?;
    let (codec, width, height, avcc) = parse_sample_description(stsd.payload)?;
    let sample_sizes = if let Some(stsz) = boxes::find(&table_atoms, *b"stsz") {
        parse_sample_sizes(stsz.payload)?
    } else if let Some(stz2) = boxes::find(&table_atoms, *b"stz2") {
        parse_compact_sample_sizes(stz2.payload)?
    } else {
        return Err(Mp4Error::Invalid("sample sizes are missing"));
    };
    let stts =
        boxes::find(&table_atoms, *b"stts").ok_or(Mp4Error::Invalid("sample timing is missing"))?;
    let durations = parse_sample_durations(stts.payload, sample_sizes.len())?;
    let composition_offsets = match boxes::find(&table_atoms, *b"ctts") {
        Some(ctts) => parse_composition_offsets(ctts.payload, sample_sizes.len())?,
        None => zero_offsets(sample_sizes.len())?,
    };
    let sync = match boxes::find(&table_atoms, *b"stss") {
        Some(stss) => parse_sync_samples(stss.payload, sample_sizes.len())?,
        None => vec_true(sample_sizes.len())?,
    };
    let offsets = if let Some(co64) = boxes::find(&table_atoms, *b"co64") {
        parse_chunk_offsets(co64.payload, true)?
    } else if let Some(stco) = boxes::find(&table_atoms, *b"stco") {
        parse_chunk_offsets(stco.payload, false)?
    } else {
        return Err(Mp4Error::Invalid("chunk offsets are missing"));
    };
    let stsc = boxes::find(&table_atoms, *b"stsc")
        .ok_or(Mp4Error::Invalid("sample-to-chunk table is missing"))?;
    let chunk_map = parse_sample_to_chunk(stsc.payload, offsets.len())?;
    let samples = build_samples(
        &sample_sizes,
        &durations,
        &composition_offsets,
        &sync,
        &offsets,
        &chunk_map,
        media_ranges,
        file_size,
    )?;
    let duration = samples.iter().try_fold(0u64, |total, sample| {
        total
            .checked_add(u64::from(sample.duration))
            .ok_or(Mp4Error::Invalid("video duration overflow"))
    })?;
    let frame_rate = nominal_frame_rate(timescale, &durations);
    Ok(Some(VideoTrack {
        codec,
        width,
        height,
        timescale,
        duration,
        frame_rate,
        avcc,
        samples,
    }))
}

fn parse_timescale(payload: &[u8]) -> Result<u32, Mp4Error> {
    let version = *payload
        .first()
        .ok_or(Mp4Error::Invalid("truncated media header"))?;
    match version {
        0 => boxes::read_u32(payload, 12),
        1 => boxes::read_u32(payload, 20),
        _ => Err(Mp4Error::Unsupported("unknown media header version")),
    }
}

fn parse_sample_description(payload: &[u8]) -> Result<(VideoCodec, u16, u16, Vec<u8>), Mp4Error> {
    let entry_count = usize::try_from(boxes::read_u32(payload, 4)?)
        .map_err(|_| Mp4Error::Invalid("sample description count is too large"))?;
    if entry_count == 0 {
        return Err(Mp4Error::Invalid("video track has no sample descriptions"));
    }
    let entries_data = payload
        .get(8..)
        .ok_or(Mp4Error::Invalid("truncated sample description"))?;
    let entries = boxes::children(entries_data)?;
    if entries.len() != entry_count {
        return Err(Mp4Error::Invalid(
            "sample description count does not match its entries",
        ));
    }
    let entry = entries
        .first()
        .ok_or(Mp4Error::Invalid("sample description entry is missing"))?;
    if entry.payload.len() < 28 {
        return Err(Mp4Error::Invalid("video sample description is truncated"));
    }
    let width = boxes::read_u16(entry.payload, 24)?;
    let height = boxes::read_u16(entry.payload, 26)?;
    if width == 0 || height == 0 {
        return Err(Mp4Error::Invalid(
            "video sample description has zero dimensions",
        ));
    }
    let is_avc = entry.kind == *b"avc1" || entry.kind == *b"avc3";
    let codec = if is_avc {
        VideoCodec::H264
    } else {
        VideoCodec::Other(entry.kind)
    };
    let mut avcc = Vec::new();
    if is_avc {
        if entry.payload.len() < 78 {
            return Err(Mp4Error::Invalid("AVC sample entry is truncated"));
        }
        let child_atoms = boxes::children(&entry.payload[78..])?;
        let config = boxes::find(&child_atoms, *b"avcC")
            .ok_or(Mp4Error::Invalid("AVC decoder configuration is missing"))?;
        if config.payload.len() < 7 || config.payload.first() != Some(&1) {
            return Err(Mp4Error::Invalid("AVC decoder configuration is malformed"));
        }
        avcc.try_reserve_exact(config.payload.len())
            .map_err(|_| Mp4Error::Invalid("could not allocate AVC decoder configuration"))?;
        avcc.extend_from_slice(config.payload);
    }
    Ok((codec, width, height, avcc))
}

fn parse_sample_sizes(payload: &[u8]) -> Result<Vec<u32>, Mp4Error> {
    let fixed_size = boxes::read_u32(payload, 4)?;
    let count = usize::try_from(boxes::read_u32(payload, 8)?)
        .map_err(|_| Mp4Error::Invalid("sample count is too large"))?;
    validate_sample_count(count)?;
    let mut sizes = Vec::new();
    sizes
        .try_reserve_exact(count)
        .map_err(|_| Mp4Error::Invalid("could not allocate sample size table"))?;
    if fixed_size != 0 {
        sizes.resize(count, fixed_size);
        return Ok(sizes);
    }
    let bytes_needed = count
        .checked_mul(4)
        .and_then(|bytes| bytes.checked_add(12))
        .ok_or(Mp4Error::Invalid("sample size table length overflow"))?;
    if payload.len() < bytes_needed {
        return Err(Mp4Error::Invalid("sample size table is truncated"));
    }
    for index in 0..count {
        let offset = 12usize
            .checked_add(
                index
                    .checked_mul(4)
                    .ok_or(Mp4Error::Invalid("sample size index overflow"))?,
            )
            .ok_or(Mp4Error::Invalid("sample size offset overflow"))?;
        sizes.push(boxes::read_u32(payload, offset)?);
    }
    Ok(sizes)
}

fn parse_compact_sample_sizes(payload: &[u8]) -> Result<Vec<u32>, Mp4Error> {
    let field_size = *payload
        .get(7)
        .ok_or(Mp4Error::Invalid("truncated compact sample size table"))?;
    let count = usize::try_from(boxes::read_u32(payload, 8)?)
        .map_err(|_| Mp4Error::Invalid("sample count is too large"))?;
    validate_sample_count(count)?;
    let data = payload
        .get(12..)
        .ok_or(Mp4Error::Invalid("truncated compact sample size entries"))?;
    let mut sizes = Vec::new();
    sizes
        .try_reserve_exact(count)
        .map_err(|_| Mp4Error::Invalid("could not allocate sample size table"))?;
    match field_size {
        4 => {
            let needed = count.div_ceil(2);
            if data.len() < needed {
                return Err(Mp4Error::Invalid("compact sample size table is truncated"));
            }
            for index in 0..count {
                let byte = *data
                    .get(index / 2)
                    .ok_or(Mp4Error::Invalid("compact sample size is missing"))?;
                let value = if index.is_multiple_of(2) {
                    byte >> 4
                } else {
                    byte & 0x0f
                };
                sizes.push(u32::from(value));
            }
        }
        8 => {
            if data.len() < count {
                return Err(Mp4Error::Invalid("compact sample size table is truncated"));
            }
            sizes.extend(data.iter().take(count).map(|size| u32::from(*size)));
        }
        16 => {
            let needed = count.checked_mul(2).ok_or(Mp4Error::Invalid(
                "compact sample size table length overflow",
            ))?;
            if data.len() < needed {
                return Err(Mp4Error::Invalid("compact sample size table is truncated"));
            }
            for index in 0..count {
                sizes.push(u32::from(boxes::read_u16(data, index * 2)?));
            }
        }
        _ => return Err(Mp4Error::Unsupported("compact sample size field width")),
    }
    Ok(sizes)
}

fn parse_sample_durations(payload: &[u8], expected: usize) -> Result<Vec<u32>, Mp4Error> {
    let entry_count = usize::try_from(boxes::read_u32(payload, 4)?)
        .map_err(|_| Mp4Error::Invalid("timing entry count is too large"))?;
    if entry_count > MAX_SAMPLES
        || payload.len() < 8usize.saturating_add(entry_count.saturating_mul(8))
    {
        return Err(Mp4Error::Invalid(
            "sample timing table is truncated or too large",
        ));
    }
    let mut durations = Vec::new();
    durations
        .try_reserve_exact(expected)
        .map_err(|_| Mp4Error::Invalid("could not allocate sample timing table"))?;
    for index in 0..entry_count {
        let offset = 8 + index * 8;
        let count = usize::try_from(boxes::read_u32(payload, offset)?)
            .map_err(|_| Mp4Error::Invalid("timing sample count is too large"))?;
        let duration = boxes::read_u32(payload, offset + 4)?;
        if duration == 0 || count == 0 || count > expected.saturating_sub(durations.len()) {
            return Err(Mp4Error::Invalid("invalid sample timing entry"));
        }
        durations.resize(durations.len() + count, duration);
    }
    if durations.len() != expected {
        return Err(Mp4Error::Invalid(
            "sample timing count does not match sample sizes",
        ));
    }
    Ok(durations)
}

fn parse_composition_offsets(payload: &[u8], expected: usize) -> Result<Vec<i64>, Mp4Error> {
    let version = *payload
        .first()
        .ok_or(Mp4Error::Invalid("truncated composition timing table"))?;
    if version > 1 {
        return Err(Mp4Error::Unsupported("unknown composition timing version"));
    }
    let entry_count = usize::try_from(boxes::read_u32(payload, 4)?)
        .map_err(|_| Mp4Error::Invalid("composition entry count is too large"))?;
    if entry_count > MAX_SAMPLES
        || payload.len() < 8usize.saturating_add(entry_count.saturating_mul(8))
    {
        return Err(Mp4Error::Invalid(
            "composition timing table is truncated or too large",
        ));
    }
    let mut offsets = Vec::new();
    offsets
        .try_reserve_exact(expected)
        .map_err(|_| Mp4Error::Invalid("could not allocate composition timing table"))?;
    for index in 0..entry_count {
        let offset = 8 + index * 8;
        let count = usize::try_from(boxes::read_u32(payload, offset)?)
            .map_err(|_| Mp4Error::Invalid("composition sample count is too large"))?;
        let value = if version == 0 {
            i64::from(boxes::read_u32(payload, offset + 4)?)
        } else {
            i64::from(boxes::read_i32(payload, offset + 4)?)
        };
        if count == 0 || count > expected.saturating_sub(offsets.len()) {
            return Err(Mp4Error::Invalid("invalid composition timing entry"));
        }
        offsets.resize(offsets.len() + count, value);
    }
    if offsets.len() != expected {
        return Err(Mp4Error::Invalid(
            "composition timing count does not match samples",
        ));
    }
    Ok(offsets)
}

fn parse_sync_samples(payload: &[u8], sample_count: usize) -> Result<Vec<bool>, Mp4Error> {
    let count = usize::try_from(boxes::read_u32(payload, 4)?)
        .map_err(|_| Mp4Error::Invalid("sync sample count is too large"))?;
    if count > sample_count || payload.len() < 8usize.saturating_add(count.saturating_mul(4)) {
        return Err(Mp4Error::Invalid(
            "sync sample table is truncated or too large",
        ));
    }
    let mut sync = vec_false(sample_count)?;
    let mut previous = 0u32;
    for index in 0..count {
        let sample_number = boxes::read_u32(payload, 8 + index * 4)?;
        let index = usize::try_from(sample_number)
            .map_err(|_| Mp4Error::Invalid("sync sample number is too large"))?;
        if sample_number == 0 || index > sample_count || sample_number <= previous {
            return Err(Mp4Error::Invalid("invalid sync sample number"));
        }
        sync[index - 1] = true;
        previous = sample_number;
    }
    Ok(sync)
}

fn parse_chunk_offsets(payload: &[u8], wide: bool) -> Result<Vec<u64>, Mp4Error> {
    let count = usize::try_from(boxes::read_u32(payload, 4)?)
        .map_err(|_| Mp4Error::Invalid("chunk count is too large"))?;
    validate_sample_count(count)?;
    let stride = if wide { 8usize } else { 4usize };
    let required = count
        .checked_mul(stride)
        .and_then(|bytes| bytes.checked_add(8))
        .ok_or(Mp4Error::Invalid("chunk offset table length overflow"))?;
    if payload.len() < required {
        return Err(Mp4Error::Invalid("chunk offset table is truncated"));
    }
    let mut offsets = Vec::new();
    offsets
        .try_reserve_exact(count)
        .map_err(|_| Mp4Error::Invalid("could not allocate chunk offset table"))?;
    for index in 0..count {
        let offset = 8 + index * stride;
        offsets.push(if wide {
            boxes::read_u64(payload, offset)?
        } else {
            u64::from(boxes::read_u32(payload, offset)?)
        });
    }
    Ok(offsets)
}

fn parse_sample_to_chunk(payload: &[u8], chunk_count: usize) -> Result<Vec<StscEntry>, Mp4Error> {
    let count = usize::try_from(boxes::read_u32(payload, 4)?)
        .map_err(|_| Mp4Error::Invalid("sample-to-chunk entry count is too large"))?;
    if count == 0
        || count > MAX_SAMPLES
        || payload.len() < 8usize.saturating_add(count.saturating_mul(12))
    {
        return Err(Mp4Error::Invalid(
            "sample-to-chunk table is truncated or too large",
        ));
    }
    let mut entries = Vec::new();
    entries
        .try_reserve_exact(count)
        .map_err(|_| Mp4Error::Invalid("could not allocate sample-to-chunk table"))?;
    let mut previous = 0u32;
    for index in 0..count {
        let offset = 8 + index * 12;
        let first_chunk = boxes::read_u32(payload, offset)?;
        let samples_per_chunk = boxes::read_u32(payload, offset + 4)?;
        let description_index = boxes::read_u32(payload, offset + 8)?;
        if first_chunk == 0
            || first_chunk <= previous
            || usize::try_from(first_chunk)
                .ok()
                .is_none_or(|chunk| chunk > chunk_count)
            || samples_per_chunk == 0
            || description_index != 1
        {
            return Err(Mp4Error::Invalid("invalid sample-to-chunk entry"));
        }
        entries.push(StscEntry {
            first_chunk,
            samples_per_chunk,
        });
        previous = first_chunk;
    }
    if chunk_count > 0 && entries.first().is_none_or(|entry| entry.first_chunk != 1) {
        return Err(Mp4Error::Invalid(
            "sample-to-chunk table does not start at chunk one",
        ));
    }
    Ok(entries)
}

#[allow(clippy::too_many_arguments)]
fn build_samples(
    sizes: &[u32],
    durations: &[u32],
    composition_offsets: &[i64],
    sync: &[bool],
    chunk_offsets: &[u64],
    chunk_map: &[StscEntry],
    media_ranges: &[Range<u64>],
    file_size: u64,
) -> Result<Vec<Mp4Sample>, Mp4Error> {
    if sizes.len() != durations.len()
        || sizes.len() != composition_offsets.len()
        || sizes.len() != sync.len()
        || sizes.is_empty()
        || chunk_offsets.is_empty()
    {
        return Err(Mp4Error::Invalid("video sample tables disagree"));
    }
    let mut samples = Vec::new();
    samples
        .try_reserve_exact(sizes.len())
        .map_err(|_| Mp4Error::Invalid("could not allocate video sample table"))?;
    let mut map_index = 0usize;
    let mut sample_index = 0usize;
    let mut decode_time = 0u64;
    for (chunk_index, &chunk_offset) in chunk_offsets.iter().enumerate() {
        let chunk_number = u32::try_from(chunk_index + 1)
            .map_err(|_| Mp4Error::Invalid("chunk index is too large"))?;
        while chunk_map
            .get(map_index + 1)
            .is_some_and(|entry| entry.first_chunk <= chunk_number)
        {
            map_index += 1;
        }
        let entry = chunk_map
            .get(map_index)
            .ok_or(Mp4Error::Invalid("sample-to-chunk map is missing"))?;
        let mut sample_offset = chunk_offset;
        for _ in 0..entry.samples_per_chunk {
            if sample_index >= sizes.len() {
                return Err(Mp4Error::Invalid(
                    "sample-to-chunk map has too many samples",
                ));
            }
            let size = *sizes
                .get(sample_index)
                .ok_or(Mp4Error::Invalid("sample size is missing"))?;
            let duration = *durations
                .get(sample_index)
                .ok_or(Mp4Error::Invalid("sample duration is missing"))?;
            if size == 0 || size > MAX_SAMPLE_BYTES {
                return Err(Mp4Error::Invalid("video sample size is invalid"));
            }
            let sample_end = sample_offset
                .checked_add(u64::from(size))
                .ok_or(Mp4Error::Invalid("sample offset overflow"))?;
            if sample_end > file_size || !range_contains(media_ranges, sample_offset, sample_end) {
                return Err(Mp4Error::Invalid("sample data is outside media data boxes"));
            }
            let composition_offset = *composition_offsets
                .get(sample_index)
                .ok_or(Mp4Error::Invalid("sample composition time is missing"))?;
            let decode_signed = i64::try_from(decode_time)
                .map_err(|_| Mp4Error::Invalid("decode time is too large"))?;
            let presentation_time = decode_signed
                .checked_add(composition_offset)
                .ok_or(Mp4Error::Invalid("presentation time overflow"))?;
            samples.push(Mp4Sample {
                offset: sample_offset,
                size,
                duration,
                decode_time,
                presentation_time,
                is_sync: *sync
                    .get(sample_index)
                    .ok_or(Mp4Error::Invalid("sync sample state is missing"))?,
            });
            sample_offset = sample_end;
            decode_time = decode_time
                .checked_add(u64::from(duration))
                .ok_or(Mp4Error::Invalid("decode duration overflow"))?;
            sample_index += 1;
        }
    }
    if sample_index != sizes.len() {
        return Err(Mp4Error::Invalid("sample-to-chunk map has too few samples"));
    }
    Ok(samples)
}

fn range_contains(ranges: &[Range<u64>], start: u64, end: u64) -> bool {
    let index = ranges.partition_point(|range| range.start <= start);
    index > 0
        && ranges
            .get(index - 1)
            .is_some_and(|range| start >= range.start && end <= range.end)
}

fn nominal_frame_rate(timescale: u32, durations: &[u32]) -> Option<f64> {
    let mut positive: Vec<u32> = durations
        .iter()
        .copied()
        .filter(|duration| *duration > 0)
        .collect();
    positive.sort_unstable();
    let median = *positive.get(positive.len() / 2)?;
    let mut near_sum = 0f64;
    let mut near_count = 0u64;
    for &duration in &positive {
        if u64::from(duration.abs_diff(median)) * 4 <= u64::from(median) {
            near_sum += f64::from(duration);
            near_count += 1;
        }
    }
    if near_count == 0 || near_sum <= 0.0 {
        return None;
    }
    let rate = f64::from(timescale) / (near_sum / near_count as f64);
    (rate.is_finite() && rate > 0.0).then_some(rate)
}

fn validate_sample_count(count: usize) -> Result<(), Mp4Error> {
    if count == 0 || count > MAX_SAMPLES {
        return Err(Mp4Error::Invalid(
            "sample count is outside supported bounds",
        ));
    }
    Ok(())
}

fn zero_offsets(count: usize) -> Result<Vec<i64>, Mp4Error> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(count)
        .map_err(|_| Mp4Error::Invalid("could not allocate composition timing table"))?;
    values.resize(count, 0);
    Ok(values)
}

fn vec_false(count: usize) -> Result<Vec<bool>, Mp4Error> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(count)
        .map_err(|_| Mp4Error::Invalid("could not allocate sync sample table"))?;
    values.resize(count, false);
    Ok(values)
}

fn vec_true(count: usize) -> Result<Vec<bool>, Mp4Error> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(count)
        .map_err(|_| Mp4Error::Invalid("could not allocate sync sample table"))?;
    values.resize(count, true);
    Ok(values)
}
