use std::{
    collections::HashMap,
    io::{Read, Seek, SeekFrom},
};

use thiserror::Error;

const EBML_HEADER: u32 = 0x1A45_DFA3;
const SEGMENT: u32 = 0x1853_8067;
const INFO: u32 = 0x1549_A966;
const TRACKS: u32 = 0x1654_AE6B;
const TRACK_ENTRY: u32 = 0xAE;
const CLUSTER: u32 = 0x1F43_B675;
const TIMECODE: u32 = 0xE7;
const SIMPLE_BLOCK: u32 = 0xA3;
const BLOCK_GROUP: u32 = 0xA0;
const BLOCK: u32 = 0xA1;
const REFERENCE_BLOCK: u32 = 0xFB;
const BLOCK_DURATION: u32 = 0x9B;
const DEFAULT_TIMECODE_SCALE_NS: u64 = 1_000_000;
const MAX_TRACKS: usize = 256;
const MAX_SAMPLES: usize = 2_000_000;
const MAX_SAMPLE_BYTES: u64 = 256 * 1024 * 1024;
const MAX_BLOCK_BYTES: u64 = 512 * 1024 * 1024;
const MAX_CODEC_PRIVATE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_CLUSTER_COUNT: usize = 1_000_000;
const MAX_CHILD_ELEMENTS: usize = 2_100_000;
const MAX_LACE_FRAMES: usize = 256;
const MAX_TRACK_NUMBER: u64 = (1 << 56) - 2;

#[derive(Debug, Error)]
pub enum MkvError {
    #[error("Matroska I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid Matroska file: {0}")]
    Invalid(&'static str),
    #[error("unsupported Matroska file: {0}")]
    Unsupported(&'static str),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VideoCodec {
    H264,
    Other(String),
}

#[derive(Clone, Debug)]
pub struct VideoSample {
    pub offset: u64,
    pub size: u32,
    /// Presentation timestamp in nanoseconds relative to the start of the Segment.
    pub presentation_time_ns: i64,
    pub duration_ns: Option<u64>,
    pub is_sync: bool,
}

#[derive(Clone, Debug)]
pub struct VideoTrack {
    pub track_number: u64,
    pub codec: VideoCodec,
    pub width: u32,
    pub height: u32,
    pub default_duration_ns: Option<u64>,
    /// AVCDecoderConfigurationRecord stored in CodecPrivate for V_MPEG4/ISO/AVC.
    pub avcc: Vec<u8>,
    /// Samples appear in Matroska block/decode order.
    pub samples: Vec<VideoSample>,
}

#[derive(Clone, Debug)]
pub struct MkvFile {
    pub video_tracks: Vec<VideoTrack>,
    pub timestamp_scale_ns: u64,
    pub duration_ns: Option<u64>,
    pub file_size: u64,
}

#[derive(Clone, Copy)]
struct Element {
    id: u32,
    payload_start: u64,
    payload_size: u64,
    end: u64,
    unknown_size: bool,
}

#[derive(Clone, Copy)]
struct BlockRef {
    payload_start: u64,
    payload_size: u64,
    simple: bool,
    keyframe: bool,
    block_duration_ticks: Option<u64>,
}

impl MkvFile {
    /// Parse the EBML header, Segment metadata, video tracks, and indexed video blocks.
    pub fn parse<R: Read + Seek>(reader: &mut R) -> Result<Self, MkvError> {
        let file_size = reader.seek(SeekFrom::End(0))?;
        if file_size < 8 {
            return Err(MkvError::Invalid("file is too short"));
        }
        let header = read_element(reader, 0, file_size, false)?;
        if header.id != EBML_HEADER || header.unknown_size {
            return Err(MkvError::Invalid("EBML header is missing"));
        }
        let doc_type = read_doc_type(reader, header)?;
        if doc_type != "matroska" && doc_type != "webm" {
            return Err(MkvError::Unsupported(
                "EBML document type is not Matroska or WebM",
            ));
        }

        let mut offset = header.end;
        let segment = loop {
            if offset >= file_size {
                return Err(MkvError::Invalid("Segment element is missing"));
            }
            let element = read_element(reader, offset, file_size, true)?;
            if element.id == SEGMENT {
                break element;
            }
            if element.unknown_size {
                return Err(MkvError::Invalid(
                    "unexpected unknown-sized top-level element",
                ));
            }
            offset = element.end;
        };
        let segment_end = if segment.unknown_size {
            file_size
        } else {
            segment.end
        };

        let mut timestamp_scale_ns = DEFAULT_TIMECODE_SCALE_NS;
        let mut duration_ns = None;
        let mut tracks = Vec::new();
        let mut clusters = Vec::new();
        offset = segment.payload_start;
        let mut segment_child_count = 0usize;
        while offset < segment_end {
            segment_child_count += 1;
            if segment_child_count > MAX_CLUSTER_COUNT + 10_000 {
                return Err(MkvError::Invalid("too many Segment child elements"));
            }
            let element = read_element(reader, offset, segment_end, true)?;
            if element.unknown_size {
                return Err(MkvError::Unsupported("unknown-sized Segment child"));
            }
            match element.id {
                INFO => {
                    let (scale, duration) = parse_info(reader, element)?;
                    timestamp_scale_ns = scale;
                    duration_ns = duration;
                }
                TRACKS => {
                    tracks = parse_tracks(reader, element)?;
                }
                CLUSTER => {
                    if clusters.len() >= MAX_CLUSTER_COUNT {
                        return Err(MkvError::Invalid("too many Cluster elements"));
                    }
                    clusters.push(element);
                }
                _ => {}
            }
            offset = element.end;
        }
        if tracks.is_empty() {
            return Err(MkvError::Unsupported("no video tracks"));
        }

        let mut track_indexes = HashMap::new();
        for (index, track) in tracks.iter().enumerate() {
            track_indexes.insert(track.track_number, index);
        }
        for cluster in clusters {
            parse_cluster(
                reader,
                cluster,
                timestamp_scale_ns,
                &track_indexes,
                &mut tracks,
            )?;
        }
        for track in &tracks {
            if track.codec == VideoCodec::H264 && track.samples.is_empty() {
                return Err(MkvError::Invalid("H.264 video track contains no samples"));
            }
        }
        if duration_ns.is_none() {
            let mut longest_track_end = 0u64;
            for track in &tracks {
                let mut presentation_times = track
                    .samples
                    .iter()
                    .map(|sample| sample.presentation_time_ns)
                    .collect::<Vec<_>>();
                presentation_times.sort_unstable();
                presentation_times.dedup();
                let inferred_duration = if presentation_times.len() > 1 {
                    let mut deltas = presentation_times
                        .windows(2)
                        .filter_map(|pair| pair[1].checked_sub(pair[0]))
                        .filter(|delta| *delta > 0)
                        .map(|delta| delta as u64)
                        .collect::<Vec<_>>();
                    deltas.sort_unstable();
                    deltas.get(deltas.len() / 2).copied()
                } else {
                    None
                };
                for sample in &track.samples {
                    let duration = sample
                        .duration_ns
                        .or(track.default_duration_ns)
                        .or(inferred_duration)
                        .unwrap_or(0);
                    let sample_end =
                        (sample.presentation_time_ns.max(0) as u64).saturating_add(duration);
                    longest_track_end = longest_track_end.max(sample_end);
                }
            }
            duration_ns = (longest_track_end > 0).then_some(longest_track_end);
        }
        Ok(Self {
            video_tracks: tracks,
            timestamp_scale_ns,
            duration_ns,
            file_size,
        })
    }

    /// Read one indexed encoded frame payload.
    pub fn read_sample<R: Read + Seek>(
        &self,
        reader: &mut R,
        track_index: usize,
        sample_index: usize,
    ) -> Result<Vec<u8>, MkvError> {
        let track = self
            .video_tracks
            .get(track_index)
            .ok_or(MkvError::Invalid("video track index is out of range"))?;
        let sample = track
            .samples
            .get(sample_index)
            .ok_or(MkvError::Invalid("sample index is out of range"))?;
        if u64::from(sample.size) > MAX_SAMPLE_BYTES {
            return Err(MkvError::Invalid("sample exceeds the size limit"));
        }
        let length = usize::try_from(sample.size)
            .map_err(|_| MkvError::Invalid("sample is too large for this platform"))?;
        let mut data = Vec::new();
        data.try_reserve_exact(length)
            .map_err(|_| MkvError::Invalid("could not allocate sample memory"))?;
        data.resize(length, 0);
        reader.seek(SeekFrom::Start(sample.offset))?;
        reader.read_exact(&mut data)?;
        Ok(data)
    }
}

fn read_doc_type<R: Read + Seek>(reader: &mut R, header: Element) -> Result<String, MkvError> {
    let mut offset = header.payload_start;
    let mut child_count = 0usize;
    while offset < header.end {
        child_count += 1;
        if child_count > 4096 {
            return Err(MkvError::Invalid("EBML header has too many children"));
        }
        let child = read_element(reader, offset, header.end, false)?;
        if child.id == 0x4282 {
            return read_string(reader, child, 32);
        }
        offset = child.end;
    }
    Err(MkvError::Invalid("EBML DocType is missing"))
}

fn parse_info<R: Read + Seek>(
    reader: &mut R,
    info: Element,
) -> Result<(u64, Option<u64>), MkvError> {
    let mut scale = DEFAULT_TIMECODE_SCALE_NS;
    let mut duration_ticks = None;
    let mut offset = info.payload_start;
    let mut child_count = 0usize;
    while offset < info.end {
        child_count += 1;
        if child_count > 4096 {
            return Err(MkvError::Invalid("Info element has too many children"));
        }
        let child = read_element(reader, offset, info.end, false)?;
        match child.id {
            0x2AD7B1 => {
                scale = read_uint(reader, child)?;
                if scale == 0 {
                    return Err(MkvError::Invalid("TimestampScale is zero"));
                }
            }
            0x4489 => {
                let ticks = read_float(reader, child)?;
                if !ticks.is_finite() || ticks < 0.0 {
                    return Err(MkvError::Invalid(
                        "Duration is not a finite nonnegative number",
                    ));
                }
                duration_ticks = Some(ticks);
            }
            _ => {}
        }
        offset = child.end;
    }
    let duration_ns = duration_ticks
        .map(|ticks| {
            let ns = ticks * scale as f64;
            if !ns.is_finite() || ns > u64::MAX as f64 {
                return Err(MkvError::Invalid("Duration exceeds the supported range"));
            }
            Ok(ns.round() as u64)
        })
        .transpose()?;
    Ok((scale, duration_ns))
}

fn parse_tracks<R: Read + Seek>(
    reader: &mut R,
    element: Element,
) -> Result<Vec<VideoTrack>, MkvError> {
    let mut tracks = Vec::new();
    let mut offset = element.payload_start;
    let mut child_count = 0usize;
    while offset < element.end {
        child_count += 1;
        if child_count > MAX_TRACKS * 16 {
            return Err(MkvError::Invalid("Tracks element has too many children"));
        }
        let child = read_element(reader, offset, element.end, false)?;
        if child.id == TRACK_ENTRY {
            if let Some(track) = parse_track_entry(reader, child)? {
                if tracks.len() >= MAX_TRACKS {
                    return Err(MkvError::Invalid("too many video tracks"));
                }
                if tracks
                    .iter()
                    .any(|existing: &VideoTrack| existing.track_number == track.track_number)
                {
                    return Err(MkvError::Invalid("duplicate video track number"));
                }
                tracks.push(track);
            }
        }
        offset = child.end;
    }
    Ok(tracks)
}

fn parse_track_entry<R: Read + Seek>(
    reader: &mut R,
    entry: Element,
) -> Result<Option<VideoTrack>, MkvError> {
    let mut number = None;
    let mut track_type = None;
    let mut codec_id = None;
    let mut avcc = Vec::new();
    let mut width = 0u32;
    let mut height = 0u32;
    let mut default_duration_ns = None;
    let mut unsupported_encoding = false;
    let mut offset = entry.payload_start;
    let mut child_count = 0usize;
    while offset < entry.end {
        child_count += 1;
        if child_count > 4096 {
            return Err(MkvError::Invalid("TrackEntry has too many children"));
        }
        let child = read_element(reader, offset, entry.end, false)?;
        match child.id {
            0xD7 => number = Some(read_uint(reader, child)?),
            0x83 => track_type = Some(read_uint(reader, child)?),
            0x86 => codec_id = Some(read_string(reader, child, 256)?),
            0x63A2 => {
                if child.payload_size > MAX_CODEC_PRIVATE_BYTES {
                    return Err(MkvError::Invalid("CodecPrivate exceeds the size limit"));
                }
                avcc = read_bytes(reader, child.payload_start, child.payload_size)?;
            }
            0x23E383 => {
                let duration = read_uint(reader, child)?;
                if duration == 0 {
                    return Err(MkvError::Invalid("DefaultDuration is zero"));
                }
                default_duration_ns = Some(duration);
            }
            0xE0 => {
                let mut video_offset = child.payload_start;
                let mut video_child_count = 0usize;
                while video_offset < child.end {
                    video_child_count += 1;
                    if video_child_count > 4096 {
                        return Err(MkvError::Invalid("Video element has too many children"));
                    }
                    let video_child = read_element(reader, video_offset, child.end, false)?;
                    match video_child.id {
                        0xB0 => {
                            width = u32::try_from(read_uint(reader, video_child)?)
                                .map_err(|_| MkvError::Invalid("PixelWidth is too large"))?
                        }
                        0xBA => {
                            height = u32::try_from(read_uint(reader, video_child)?)
                                .map_err(|_| MkvError::Invalid("PixelHeight is too large"))?
                        }
                        _ => {}
                    }
                    video_offset = video_child.end;
                }
            }
            0x6D80 => unsupported_encoding = true,
            _ => {}
        }
        offset = child.end;
    }
    if track_type != Some(1) {
        return Ok(None);
    }
    let track_number = number.ok_or(MkvError::Invalid("video track number is missing"))?;
    if track_number == 0 || track_number > MAX_TRACK_NUMBER {
        return Err(MkvError::Invalid("video track number is out of range"));
    }
    let codec_id = codec_id.ok_or(MkvError::Invalid("video CodecID is missing"))?;
    if width == 0 || height == 0 {
        return Err(MkvError::Invalid("video track dimensions are missing"));
    }
    let codec = if codec_id == "V_MPEG4/ISO/AVC" && !unsupported_encoding && !avcc.is_empty() {
        VideoCodec::H264
    } else {
        VideoCodec::Other(codec_id)
    };
    Ok(Some(VideoTrack {
        track_number,
        codec,
        width,
        height,
        default_duration_ns,
        avcc,
        samples: Vec::new(),
    }))
}

fn parse_cluster<R: Read + Seek>(
    reader: &mut R,
    cluster: Element,
    timestamp_scale_ns: u64,
    track_indexes: &HashMap<u64, usize>,
    tracks: &mut [VideoTrack],
) -> Result<(), MkvError> {
    let mut timecode = None;
    let mut blocks = Vec::new();
    let mut offset = cluster.payload_start;
    let mut child_count = 0usize;
    while offset < cluster.end {
        child_count += 1;
        if child_count > MAX_CHILD_ELEMENTS {
            return Err(MkvError::Invalid("Cluster has too many children"));
        }
        let child = read_element(reader, offset, cluster.end, false)?;
        match child.id {
            TIMECODE => timecode = Some(read_uint(reader, child)?),
            SIMPLE_BLOCK => {
                if blocks.len() >= MAX_SAMPLES {
                    return Err(MkvError::Invalid("Cluster has too many video blocks"));
                }
                blocks.push(BlockRef {
                    payload_start: child.payload_start,
                    payload_size: child.payload_size,
                    simple: true,
                    keyframe: false,
                    block_duration_ticks: None,
                });
            }
            BLOCK_GROUP => {
                if let Some(block) = parse_block_group(reader, child)? {
                    if blocks.len() >= MAX_SAMPLES {
                        return Err(MkvError::Invalid("Cluster has too many video blocks"));
                    }
                    blocks.push(block);
                }
            }
            _ => {}
        }
        offset = child.end;
    }
    let cluster_timecode = timecode.ok_or(MkvError::Invalid("Cluster Timecode is missing"))?;
    for block in blocks {
        parse_block(
            reader,
            cluster_timecode,
            timestamp_scale_ns,
            block,
            track_indexes,
            tracks,
        )?;
    }
    Ok(())
}

fn parse_block_group<R: Read + Seek>(
    reader: &mut R,
    group: Element,
) -> Result<Option<BlockRef>, MkvError> {
    let mut block = None;
    let mut duration = None;
    let mut has_reference = false;
    let mut offset = group.payload_start;
    let mut child_count = 0usize;
    while offset < group.end {
        child_count += 1;
        if child_count > 4096 {
            return Err(MkvError::Invalid("BlockGroup has too many children"));
        }
        let child = read_element(reader, offset, group.end, false)?;
        match child.id {
            BLOCK => {
                block = Some((child.payload_start, child.payload_size));
            }
            BLOCK_DURATION => duration = Some(read_uint(reader, child)?),
            REFERENCE_BLOCK => has_reference = true,
            _ => {}
        }
        offset = child.end;
    }
    Ok(block.map(|(payload_start, payload_size)| BlockRef {
        payload_start,
        payload_size,
        simple: false,
        keyframe: !has_reference,
        block_duration_ticks: duration,
    }))
}

fn parse_block<R: Read + Seek>(
    reader: &mut R,
    cluster_timecode: u64,
    timestamp_scale_ns: u64,
    block: BlockRef,
    track_indexes: &HashMap<u64, usize>,
    tracks: &mut [VideoTrack],
) -> Result<(), MkvError> {
    if block.payload_size > MAX_BLOCK_BYTES {
        return Err(MkvError::Invalid("Block exceeds the size limit"));
    }
    let block_end = block
        .payload_start
        .checked_add(block.payload_size)
        .ok_or(MkvError::Invalid("Block offset overflow"))?;
    let mut offset = block.payload_start;
    let (track_number, _) = read_vint(reader, &mut offset, block_end, false)?;
    if track_number == 0 || track_number > MAX_TRACK_NUMBER {
        return Err(MkvError::Invalid("Block track number is out of range"));
    }
    let Some(track_index) = track_indexes.get(&track_number).copied() else {
        return Ok(());
    };
    let Some(track) = tracks.get_mut(track_index) else {
        return Err(MkvError::Invalid("Block references an unknown video track"));
    };
    if track.codec != VideoCodec::H264 {
        return Ok(());
    }
    if offset.checked_add(3).is_none_or(|end| end > block_end) {
        return Err(MkvError::Invalid("Block header is truncated"));
    }
    let mut time_bytes = [0u8; 2];
    reader.read_exact(&mut time_bytes)?;
    offset += 2;
    let relative_timecode = i16::from_be_bytes(time_bytes);
    let mut flags = [0u8; 1];
    reader.read_exact(&mut flags)?;
    offset += 1;
    let keyframe = if block.simple {
        flags[0] & 0x80 != 0
    } else {
        block.keyframe
    };
    let lacing = (flags[0] >> 1) & 0x03;
    let frame_sizes = parse_lacing(reader, &mut offset, block_end, lacing)?;
    if frame_sizes.is_empty() || frame_sizes.len() > MAX_LACE_FRAMES {
        return Err(MkvError::Invalid("Block has an invalid lace frame count"));
    }
    if frame_sizes
        .iter()
        .any(|size| *size == 0 || *size > MAX_SAMPLE_BYTES)
    {
        return Err(MkvError::Invalid("Block frame size is out of range"));
    }
    let frame_count = frame_sizes.len();
    let duration_ns = if let Some(ticks) = block.block_duration_ticks {
        if ticks == 0 {
            return Err(MkvError::Invalid("BlockDuration is zero"));
        }
        let total = u128::from(ticks) * u128::from(timestamp_scale_ns);
        Some((total / frame_count as u128).min(u128::from(u64::MAX)) as u64)
    } else {
        track.default_duration_ns
    };
    if frame_count > 1 && duration_ns.is_none() {
        return Err(MkvError::Unsupported(
            "laced H.264 frames require DefaultDuration or BlockDuration",
        ));
    }
    let block_timecode = i128::from(cluster_timecode) + i128::from(relative_timecode);
    let base_ns = block_timecode
        .checked_mul(i128::from(timestamp_scale_ns))
        .ok_or(MkvError::Invalid("Block timestamp overflow"))?;
    let mut sample_offset = offset;
    let mut size_sum = 0u64;
    for (frame_index, frame_size) in frame_sizes.into_iter().enumerate() {
        let pts_ns = base_ns
            .checked_add(i128::from(duration_ns.unwrap_or(0)) * frame_index as i128)
            .ok_or(MkvError::Invalid("Block presentation timestamp overflow"))?;
        let presentation_time_ns = i64::try_from(pts_ns).map_err(|_| {
            MkvError::Invalid("Block presentation timestamp exceeds the supported range")
        })?;
        let size =
            u32::try_from(frame_size).map_err(|_| MkvError::Invalid("Block frame is too large"))?;
        track.samples.push(VideoSample {
            offset: sample_offset,
            size,
            presentation_time_ns,
            duration_ns,
            is_sync: keyframe,
        });
        if track.samples.len() > MAX_SAMPLES {
            return Err(MkvError::Invalid("video track has too many samples"));
        }
        sample_offset = sample_offset
            .checked_add(frame_size)
            .ok_or(MkvError::Invalid("Block frame offset overflow"))?;
        size_sum = size_sum
            .checked_add(frame_size)
            .ok_or(MkvError::Invalid("Block frame sizes overflow"))?;
    }
    let payload_size = block_end.saturating_sub(offset);
    if size_sum != payload_size || sample_offset != block_end {
        return Err(MkvError::Invalid(
            "Block lacing sizes do not match its payload",
        ));
    }
    Ok(())
}

fn parse_lacing<R: Read + Seek>(
    reader: &mut R,
    offset: &mut u64,
    block_end: u64,
    lacing: u8,
) -> Result<Vec<u64>, MkvError> {
    if lacing == 0 {
        let remaining = block_end.saturating_sub(*offset);
        return Ok(vec![remaining]);
    }
    let mut count_byte = [0u8; 1];
    read_exact_bounded(reader, offset, block_end, &mut count_byte)?;
    let count = usize::from(count_byte[0]) + 1;
    if count < 2 || count > MAX_LACE_FRAMES {
        return Err(MkvError::Invalid("lacing frame count is invalid"));
    }
    let remaining = block_end.saturating_sub(*offset);
    let mut sizes = Vec::with_capacity(count);
    match lacing {
        1 => {
            let mut total = 0u64;
            for _ in 0..count - 1 {
                let mut size = 0u64;
                loop {
                    let mut byte = [0u8; 1];
                    read_exact_bounded(reader, offset, block_end, &mut byte)?;
                    size = size
                        .checked_add(u64::from(byte[0]))
                        .ok_or(MkvError::Invalid("Xiph lace size overflow"))?;
                    if byte[0] != u8::MAX {
                        break;
                    }
                }
                total = total
                    .checked_add(size)
                    .ok_or(MkvError::Invalid("Xiph lace sizes overflow"))?;
                sizes.push(size);
            }
            let data_size = block_end.saturating_sub(*offset);
            let last = data_size.checked_sub(total).ok_or(MkvError::Invalid(
                "Xiph lace sizes exceed the Block payload",
            ))?;
            sizes.push(last);
        }
        2 => {
            if remaining % count as u64 != 0 {
                return Err(MkvError::Invalid(
                    "fixed-size lacing is not evenly divisible",
                ));
            }
            sizes.resize(count, remaining / count as u64);
        }
        3 => {
            let (first, _) = read_vint_data(reader, offset, block_end)?;
            sizes.push(first);
            let mut sum = first;
            let mut previous = first as i128;
            for _ in 1..count - 1 {
                let (delta_encoded, vint_len) = read_vint_data(reader, offset, block_end)?;
                let bias = (1_i128 << (7 * vint_len - 1)) - 1;
                let delta = i128::from(delta_encoded) - bias;
                let current = previous
                    .checked_add(delta)
                    .filter(|value| *value >= 0)
                    .ok_or(MkvError::Invalid("EBML lace delta is out of range"))?;
                let current = u64::try_from(current)
                    .map_err(|_| MkvError::Invalid("EBML lace size is out of range"))?;
                sizes.push(current);
                sum = sum
                    .checked_add(current)
                    .ok_or(MkvError::Invalid("EBML lace sizes overflow"))?;
                previous = i128::from(current);
            }
            let data_size = block_end.saturating_sub(*offset);
            let last = data_size.checked_sub(sum).ok_or(MkvError::Invalid(
                "EBML lace sizes exceed the Block payload",
            ))?;
            sizes.push(last);
        }
        _ => return Err(MkvError::Invalid("unknown lacing mode")),
    }
    Ok(sizes)
}

fn read_element<R: Read + Seek>(
    reader: &mut R,
    offset: u64,
    parent_end: u64,
    allow_unknown: bool,
) -> Result<Element, MkvError> {
    if offset >= parent_end {
        return Err(MkvError::Invalid("element starts outside its parent"));
    }
    let mut cursor = offset;
    let (id, id_len) = read_vint(reader, &mut cursor, parent_end, true)?;
    if id_len > 4 || id == 0 {
        return Err(MkvError::Invalid("element ID is invalid"));
    }
    let id = u32::try_from(id).map_err(|_| MkvError::Invalid("element ID is too large"))?;
    let (size, _, unknown_size) = read_vint_full(reader, &mut cursor, parent_end, false)?;
    if unknown_size && !allow_unknown {
        return Err(MkvError::Invalid("unknown-sized child element"));
    }
    let end = if unknown_size {
        parent_end
    } else {
        cursor
            .checked_add(size)
            .filter(|end| *end <= parent_end)
            .ok_or(MkvError::Invalid("element exceeds its parent"))?
    };
    Ok(Element {
        id,
        payload_start: cursor,
        payload_size: end.saturating_sub(cursor),
        end,
        unknown_size,
    })
}

fn read_vint<R: Read + Seek>(
    reader: &mut R,
    offset: &mut u64,
    end: u64,
    preserve_marker: bool,
) -> Result<(u64, usize), MkvError> {
    let (value, length, unknown) = read_vint_full(reader, offset, end, preserve_marker)?;
    if unknown {
        return Err(MkvError::Invalid("unknown-size VINT is not valid here"));
    }
    Ok((value, length))
}

fn read_vint_data<R: Read + Seek>(
    reader: &mut R,
    offset: &mut u64,
    end: u64,
) -> Result<(u64, usize), MkvError> {
    let (value, length, _) = read_vint_full(reader, offset, end, false)?;
    Ok((value, length))
}

fn read_vint_full<R: Read + Seek>(
    reader: &mut R,
    offset: &mut u64,
    end: u64,
    preserve_marker: bool,
) -> Result<(u64, usize, bool), MkvError> {
    let mut first = [0u8; 1];
    read_exact_bounded(reader, offset, end, &mut first)?;
    if first[0] == 0 {
        return Err(MkvError::Invalid("VINT has no leading marker"));
    }
    let length = first[0].leading_zeros() as usize + 1;
    if length > 8 || offset.saturating_add((length - 1) as u64) > end {
        return Err(MkvError::Invalid("VINT is truncated or too long"));
    }
    // An eight-byte VINT has no data bits in its first byte.
    let marker_mask = (u16::from(u8::MAX) >> length) as u8;
    let mut value = u64::from(if preserve_marker {
        first[0]
    } else {
        first[0] & marker_mask
    });
    for _ in 1..length {
        let mut byte = [0u8; 1];
        read_exact_bounded(reader, offset, end, &mut byte)?;
        value = (value << 8) | u64::from(byte[0]);
    }
    let unknown_value = if preserve_marker {
        false
    } else {
        let value_bits = 7 * length;
        value_bits < 64 && value == (1_u64 << value_bits) - 1
    };
    Ok((value, length, unknown_value))
}

fn read_exact_bounded<R: Read + Seek>(
    reader: &mut R,
    offset: &mut u64,
    end: u64,
    bytes: &mut [u8],
) -> Result<(), MkvError> {
    let length = u64::try_from(bytes.len()).map_err(|_| MkvError::Invalid("read is too large"))?;
    let next = offset
        .checked_add(length)
        .filter(|next| *next <= end)
        .ok_or(MkvError::Invalid("element is truncated"))?;
    reader.seek(SeekFrom::Start(*offset))?;
    reader.read_exact(bytes)?;
    *offset = next;
    Ok(())
}

fn read_uint<R: Read + Seek>(reader: &mut R, element: Element) -> Result<u64, MkvError> {
    if element.payload_size == 0 || element.payload_size > 8 {
        return Err(MkvError::Invalid("integer element size is invalid"));
    }
    let length = usize::try_from(element.payload_size)
        .map_err(|_| MkvError::Invalid("integer element is too large"))?;
    let mut bytes = [0u8; 8];
    reader.seek(SeekFrom::Start(element.payload_start))?;
    reader.read_exact(&mut bytes[8 - length..])?;
    Ok(u64::from_be_bytes(bytes))
}

fn read_float<R: Read + Seek>(reader: &mut R, element: Element) -> Result<f64, MkvError> {
    reader.seek(SeekFrom::Start(element.payload_start))?;
    match element.payload_size {
        4 => {
            let mut bytes = [0u8; 4];
            reader.read_exact(&mut bytes)?;
            Ok(f32::from_be_bytes(bytes) as f64)
        }
        8 => {
            let mut bytes = [0u8; 8];
            reader.read_exact(&mut bytes)?;
            Ok(f64::from_be_bytes(bytes))
        }
        _ => Err(MkvError::Invalid("floating-point element size is invalid")),
    }
}

fn read_string<R: Read + Seek>(
    reader: &mut R,
    element: Element,
    maximum: u64,
) -> Result<String, MkvError> {
    if element.payload_size > maximum {
        return Err(MkvError::Invalid("string element exceeds the size limit"));
    }
    let bytes = read_bytes(reader, element.payload_start, element.payload_size)?;
    let value = String::from_utf8(bytes).map_err(|_| MkvError::Invalid("string is not UTF-8"))?;
    Ok(value.trim_end_matches('\0').to_owned())
}

fn read_bytes<R: Read + Seek>(
    reader: &mut R,
    offset: u64,
    length: u64,
) -> Result<Vec<u8>, MkvError> {
    let capacity =
        usize::try_from(length).map_err(|_| MkvError::Invalid("element is too large"))?;
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(capacity)
        .map_err(|_| MkvError::Invalid("could not allocate element data"))?;
    bytes.resize(capacity, 0);
    reader.seek(SeekFrom::Start(offset))?;
    reader.read_exact(&mut bytes)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn reads_eight_byte_element_sizes() -> Result<(), MkvError> {
        let known = [1, 0, 0, 0, 0, 0, 0x12, 0x34];
        let unknown = [1, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff];
        for (bytes, expected) in [
            (known, (0x1234, 8, false)),
            (unknown, (0xff_ffff_ffff_ffff, 8, true)),
        ] {
            let mut offset = 0;
            let size = read_vint_full(&mut Cursor::new(bytes), &mut offset, 8, false)?;
            assert_eq!(size, expected);
            assert_eq!(offset, 8);
        }
        Ok(())
    }
}
