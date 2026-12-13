//! MP4/MKV frame extraction for subtitle review, backed by Scrupulous's local containers and H.264 decoder.

use std::{
    collections::{BTreeMap, HashMap},
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use scrupulous_studio_h264dec::h264::decode::{Decoder as H264Decoder, Picture as H264Picture};
use scrupulous_studio_mkv::{MkvFile, VideoCodec as MkvVideoCodec};
use scrupulous_studio_mp4::{Mp4File, VideoCodec as Mp4VideoCodec};
use scrupulous_switcher::srt::SubtitleCue;

const MAX_SUBTITLE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_SUBTITLE_CUES: usize = 5_000;
const MAX_VIDEO_PIXELS: u64 = 4096 * 2160;
const MAX_VIDEO_SAMPLES: u32 = 2_000_000;
// Keep one aspect-preserving, 240p-or-smaller screenshot for each detected shot.
const THUMBNAIL_WIDTH: u32 = 426;
const THUMBNAIL_HEIGHT: u32 = 240;
const SCENE_FEATURE_WIDTH: u32 = 48;
const SCENE_FEATURE_HEIGHT: u32 = 48;
const MIN_SCENE_SAMPLES: usize = 18;
const MAX_SCENE_SAMPLES: usize = 720;
const MAX_SCENE_REFINEMENT_SAMPLES: usize = 64;
// Only treat a transition as a shot change when normalized visual difference is at least 10%.
const MIN_SCENE_CHANGE_SCORE: f32 = 0.10;

pub struct ExtractedSubtitleVideo {
    pub title: String,
    pub video_path: PathBuf,
    pub subtitle_path: PathBuf,
    pub cues: Vec<SubtitleCue>,
    pub thumbnails: Vec<PathBuf>,
    pub media_dir: PathBuf,
}

pub struct LoadUpdate {
    pub phase: ProgressPhase,
    pub completed: u32,
    pub total: u32,
    pub preview: Option<RgbFrame>,
}

#[derive(Clone, Copy)]
pub enum ProgressPhase {
    AnalyzingShots,
    RefiningCuts,
    ExtractingStills,
}

struct ProgressReporter<'a> {
    latest: &'a Mutex<Option<LoadUpdate>>,
    next_preview: Instant,
}

impl ProgressReporter<'_> {
    fn report(&self, phase: ProgressPhase, completed: u32, total: u32, preview: Option<RgbFrame>) {
        if let Ok(mut latest) = self.latest.lock() {
            let preview = preview.or_else(|| latest.as_mut()?.preview.take());
            *latest = Some(LoadUpdate {
                phase,
                completed,
                total,
                preview,
            });
        }
    }

    fn sampled_preview(&mut self, picture: &H264Picture) -> Option<RgbFrame> {
        let now = Instant::now();
        if now < self.next_preview {
            return None;
        }
        self.next_preview = now + Duration::from_millis(150);
        scale_h264_picture(picture, THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT).ok()
    }
}

struct SceneFeature {
    time_ms: u64,
    luma_grid: Vec<f32>,
    luma_histogram: Vec<f32>,
    color_histogram: Vec<f32>,
    region_colors: Vec<f32>,
    edge_histogram: Vec<f32>,
    edge_energy: f32,
}

#[derive(Clone, Copy)]
struct SceneCandidate {
    time_ms: u64,
    left_time_ms: u64,
    right_time_ms: u64,
    score: f32,
    color_score: f32,
    structural_score: f32,
}

struct VideoIndex {
    file: File,
    samples: Vec<IndexedVideoSample>,
    avcc: Vec<u8>,
    duration_ms: u64,
    total_samples: u32,
    width: u32,
    height: u32,
    codec_name: String,
    sync_sample_ids: Option<Vec<u32>>,
}

struct IndexedVideoSample {
    offset: u64,
    size: u32,
    presentation_time_us: i64,
    is_sync: bool,
}

pub struct RgbFrame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

fn mp4_timestamp_to_microseconds(timestamp: i64, timescale: u32) -> i64 {
    if timescale == 0 {
        return 0;
    }
    (i128::from(timestamp) * 1_000_000 / i128::from(timescale))
        .clamp(i128::from(i64::MIN), i128::from(i64::MAX)) as i64
}

fn mp4_duration_to_microseconds(duration: u64, timescale: u32) -> u64 {
    if timescale == 0 {
        return 0;
    }
    (u128::from(duration) * 1_000_000 / u128::from(timescale)).min(u128::from(u64::MAX)) as u64
}

fn index_video(video_path: &Path) -> Result<VideoIndex, String> {
    let extension = video_path
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default();
    match extension.to_ascii_lowercase().as_str() {
        "mp4" => index_mp4(video_path),
        "mkv" => index_mkv(video_path),
        _ => Err("Select an MP4 or MKV video file.".into()),
    }
}

fn index_mp4(video_path: &Path) -> Result<VideoIndex, String> {
    let mut file =
        File::open(video_path).map_err(|error| format!("Could not read the MP4 file: {error}"))?;
    let mp4 = Mp4File::parse(&mut file)
        .map_err(|error| format!("Could not read the MP4 video index: {error}"))?;
    let track = mp4
        .video_tracks
        .iter()
        .find(|track| track.codec == Mp4VideoCodec::H264)
        .ok_or_else(|| {
            "This MP4 has no supported H.264 video track. Scrupulous currently decodes progressive 8-bit 4:2:0 H.264.".to_string()
        })?;
    if track.width == 0 || track.height == 0 {
        return Err("The MP4 video track has invalid frame dimensions.".into());
    }
    if track.samples.len() > MAX_VIDEO_SAMPLES as usize {
        return Err(format!(
            "This MP4 has more than {MAX_VIDEO_SAMPLES} video frames. Subtitle review supports up to {MAX_VIDEO_SAMPLES} frames per video."
        ));
    }
    if track.samples.is_empty() {
        return Err("The MP4 video track contains no decodable frames.".into());
    }
    if track.timescale == 0 {
        return Err("The MP4 video track has an invalid time scale.".into());
    }
    let total_samples = u32::try_from(track.samples.len())
        .map_err(|_| "The MP4 video track has too many samples.".to_string())?;
    let samples = track
        .samples
        .iter()
        .map(|sample| IndexedVideoSample {
            offset: sample.offset,
            size: sample.size,
            presentation_time_us: mp4_timestamp_to_microseconds(
                sample.presentation_time,
                track.timescale,
            ),
            is_sync: sample.is_sync,
        })
        .collect::<Vec<_>>();
    let sync_sample_ids = samples
        .iter()
        .enumerate()
        .filter_map(|(index, sample)| sample.is_sync.then_some(index as u32 + 1))
        .collect::<Vec<_>>();
    let duration_ms = mp4_duration_to_microseconds(track.duration, track.timescale) / 1000;
    let width = u32::from(track.width);
    let height = u32::from(track.height);
    let avcc = track.avcc.clone();
    Ok(VideoIndex {
        file,
        samples,
        avcc,
        duration_ms,
        total_samples,
        width,
        height,
        codec_name: "MP4 H.264".into(),
        sync_sample_ids: (!sync_sample_ids.is_empty()).then_some(sync_sample_ids),
    })
}

fn index_mkv(video_path: &Path) -> Result<VideoIndex, String> {
    let mut file =
        File::open(video_path).map_err(|error| format!("Could not read the MKV file: {error}"))?;
    let mkv = MkvFile::parse(&mut file)
        .map_err(|error| format!("Could not read the MKV video index: {error}"))?;
    let track = mkv
        .video_tracks
        .iter()
        .find(|track| track.codec == MkvVideoCodec::H264)
        .ok_or_else(|| {
            "This MKV has no supported H.264 video track. Scrupulous currently decodes progressive 8-bit 4:2:0 H.264.".to_string()
        })?;
    if track.width == 0 || track.height == 0 {
        return Err("The MKV video track has invalid frame dimensions.".into());
    }
    if track.samples.is_empty() {
        return Err("The MKV video track contains no decodable frames.".into());
    }
    if track.samples.len() > MAX_VIDEO_SAMPLES as usize {
        return Err(format!(
            "This MKV has more than {MAX_VIDEO_SAMPLES} video frames. Subtitle review supports up to {MAX_VIDEO_SAMPLES} frames per video."
        ));
    }
    let total_samples = u32::try_from(track.samples.len())
        .map_err(|_| "The MKV video track has too many samples.".to_string())?;
    let samples = track
        .samples
        .iter()
        .map(|sample| IndexedVideoSample {
            offset: sample.offset,
            size: sample.size,
            presentation_time_us: sample.presentation_time_ns / 1000,
            is_sync: sample.is_sync,
        })
        .collect::<Vec<_>>();
    let sync_sample_ids = samples
        .iter()
        .enumerate()
        .filter_map(|(index, sample)| sample.is_sync.then_some(index as u32 + 1))
        .collect::<Vec<_>>();
    if sync_sample_ids.is_empty() {
        return Err("The MKV H.264 track has no indexed random-access frames.".into());
    }
    let duration_ms = mkv.duration_ns.unwrap_or_else(|| {
        samples
            .iter()
            .map(|sample| (sample.presentation_time_us.max(0) as u64).saturating_mul(1000))
            .max()
            .unwrap_or(0)
    }) / 1_000_000;
    let width = track.width;
    let height = track.height;
    let avcc = track.avcc.clone();
    Ok(VideoIndex {
        file,
        samples,
        avcc,
        duration_ms,
        total_samples,
        width,
        height,
        codec_name: "MKV H.264".into(),
        sync_sample_ids: Some(sync_sample_ids),
    })
}

impl VideoIndex {
    fn read_sample(&mut self, sample_index: usize) -> Result<Vec<u8>, String> {
        let sample = self
            .samples
            .get(sample_index)
            .ok_or_else(|| "The video sample index is outside the file.".to_string())?;
        let size = sample.size;
        if u64::from(size) > 256 * 1024 * 1024 {
            return Err("The video sample exceeds the size limit.".into());
        }
        let mut data = Vec::new();
        data.try_reserve_exact(size as usize)
            .map_err(|_| "Could not allocate video sample memory.".to_string())?;
        data.resize(size as usize, 0);
        self.file
            .seek(SeekFrom::Start(sample.offset))
            .and_then(|_| self.file.read_exact(&mut data))
            .map_err(|error| format!("Could not read a video sample: {error}"))?;
        Ok(data)
    }
}

pub fn extract_for_review(
    video_path: PathBuf,
    subtitle_path: PathBuf,
    latest: &Mutex<Option<LoadUpdate>>,
    cancelled: Arc<AtomicBool>,
) -> Result<ExtractedSubtitleVideo, String> {
    let mut progress = ProgressReporter {
        latest,
        next_preview: Instant::now(),
    };
    extract_inner(&video_path, &subtitle_path, &mut progress, &cancelled)
}

pub fn open_review_still(path: &Path) -> image::ImageResult<image::DynamicImage> {
    image::ImageReader::open(path)?
        .with_guessed_format()?
        .decode()
}

fn extract_inner(
    video_path: &Path,
    subtitle_path: &Path,
    progress: &mut ProgressReporter<'_>,
    cancelled: &Arc<AtomicBool>,
) -> Result<ExtractedSubtitleVideo, String> {
    let video_title = path_stem(video_path)?;
    let subtitle_title = path_stem(subtitle_path)?;
    if !video_title.eq_ignore_ascii_case(&subtitle_title) {
        return Err(format!(
            "The video and subtitle file titles must match. Selected “{video_title}” and “{subtitle_title}”."
        ));
    }
    if !video_path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("mp4") || extension.eq_ignore_ascii_case("mkv")
        })
    {
        return Err("Select an MP4 or MKV video file.".into());
    }
    let subtitle_extension = subtitle_path
        .extension()
        .and_then(|extension| extension.to_str())
        .ok_or_else(|| "Select a text subtitle file with a supported extension.".to_string())?;
    if !scrupulous_switcher::subtitle::is_supported_extension(subtitle_extension) {
        return Err("Select a supported timed-text subtitle file.".into());
    }

    let subtitle_metadata = std::fs::metadata(subtitle_path).map_err(|error| error.to_string())?;
    if subtitle_metadata.len() > MAX_SUBTITLE_BYTES {
        return Err("The subtitle file is larger than 16 MB.".into());
    }
    let subtitle = std::fs::read(subtitle_path).map_err(|error| error.to_string())?;
    let cues =
        scrupulous_switcher::subtitle::read_cues_from_bytes(&subtitle, Some(subtitle_extension))
            .map_err(|error| error.to_string())?;
    if cues.len() > MAX_SUBTITLE_CUES {
        return Err(format!(
            "This file has {} subtitle cues. Video review supports up to {MAX_SUBTITLE_CUES} cues per import.",
            cues.len()
        ));
    }

    if cancelled.load(Ordering::Relaxed) {
        return Err("Video import cancelled.".into());
    }

    let mut video = index_video(video_path)?;
    let duration_ms = video.duration_ms;
    let total_samples = video.total_samples;
    let video_width = video.width;
    let video_height = video.height;
    let last_cue_end = cues.iter().map(|cue| cue.end_ms).max().unwrap_or(0);
    if last_cue_end > duration_ms {
        return Err(format!(
            "The final subtitle cue ends at {}, but the video is only {} long. Confirm the files are in sync and have matching duration.",
            format_time(last_cue_end),
            format_time(duration_ms)
        ));
    }
    if total_samples == 0 {
        return Err("The video track contains no frames.".into());
    }
    if u64::from(video_width) * u64::from(video_height) > MAX_VIDEO_PIXELS {
        return Err(
            "Videos larger than 4K are not supported for subtitle screenshot review.".into(),
        );
    }

    let media_dir = video_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!("{}.scrupulous-media", safe_component(&video_title)))
        .join("subtitle-review");
    std::fs::create_dir_all(&media_dir).map_err(|error| {
        format!(
            "Could not create the video frame folder {}: {error}",
            media_dir.display()
        )
    })?;
    let mut sorted_sample_pts = video
        .samples
        .iter()
        .enumerate()
        .map(|(index, sample)| (sample.presentation_time_us, index as u32 + 1))
        .collect::<Vec<_>>();
    sorted_sample_pts.sort_unstable_by_key(|(pts, _)| *pts);
    let mut sorted_sync_sample_pts = video
        .samples
        .iter()
        .enumerate()
        .filter(|(_, sample)| sample.is_sync)
        .map(|(index, sample)| (sample.presentation_time_us, index as u32 + 1))
        .collect::<Vec<_>>();
    if sorted_sync_sample_pts.is_empty() {
        // An absent stss table means every sample is a random access point.
        sorted_sync_sample_pts.clone_from(&sorted_sample_pts);
    }
    sorted_sync_sample_pts.sort_unstable_by_key(|(pts, _)| *pts);
    let mut sync_sample_ids = video.sync_sample_ids.clone();
    if let Some(sample_ids) = &mut sync_sample_ids {
        sample_ids.sort_unstable();
        sample_ids.dedup();
        if sample_ids
            .iter()
            .any(|sample_id| *sample_id == 0 || *sample_id > total_samples)
        {
            return Err("The video contains invalid keyframe indexes.".into());
        }
    }
    let coarse_times = scene_sample_times(duration_ms);
    let mut decoder = H264Decoder::new();
    decoder.set_max_picture_luma_samples(MAX_VIDEO_PIXELS);
    decoder.set_memory_budget(512 * 1024 * 1024);
    decoder.set_draft(true);
    decoder.set_external_cancel_flag(Some(Arc::clone(cancelled)));
    let mut scene_features = decode_scene_samples(
        &mut video,
        &mut decoder,
        &coarse_times,
        &sorted_sync_sample_pts,
        &sorted_sample_pts,
        1_000_000,
        sync_sample_ids.as_deref(),
        ProgressPhase::AnalyzingShots,
        progress,
        cancelled,
    )?;
    let coarse_candidates = scene_candidates(&scene_features);
    let refinement_times = scene_refinement_times(&scene_features, &coarse_candidates, duration_ms);
    if !refinement_times.is_empty() {
        scene_features.extend(decode_scene_samples(
            &mut video,
            &mut decoder,
            &refinement_times,
            &sorted_sample_pts,
            &sorted_sample_pts,
            1_000_000,
            sync_sample_ids.as_deref(),
            ProgressPhase::RefiningCuts,
            progress,
            cancelled,
        )?);
    }
    scene_features.sort_unstable_by_key(|feature| feature.time_ms);
    scene_features.dedup_by_key(|feature| feature.time_ms);
    let shot_boundaries = select_scene_boundaries(&scene_features, duration_ms, coarse_times.len());

    // A dialogue cue is shown with its shot's representative still. This keeps
    // the review useful while avoiding a duplicate JPEG for every subtitle line.
    let mut cue_groups = vec![Vec::new(); shot_boundaries.len() + 1];
    for (cue_index, cue) in cues.iter().enumerate() {
        let midpoint_ms = cue.start_ms + (cue.end_ms - cue.start_ms) / 2;
        let shot_index = shot_boundaries.partition_point(|boundary| *boundary <= midpoint_ms);
        cue_groups[shot_index].push((midpoint_ms, cue_index));
    }

    let mut representatives = vec![None; cue_groups.len()];
    let mut representative_targets: HashMap<u32, Vec<usize>> = HashMap::new();
    let mut paths_by_sample: HashMap<u32, PathBuf> = HashMap::new();
    let mut shot_thumbnails = vec![None; cue_groups.len()];
    for (shot_index, group) in cue_groups.iter_mut().enumerate() {
        if group.is_empty() {
            continue;
        }
        group.sort_unstable_by_key(|(midpoint, _)| *midpoint);
        let representative_time = group[group.len() / 2].0;
        let shot_start = shot_index
            .checked_sub(1)
            .and_then(|index| shot_boundaries.get(index))
            .copied()
            .unwrap_or(0);
        let shot_end = shot_boundaries
            .get(shot_index)
            .copied()
            .unwrap_or(duration_ms);
        let feature_index = scene_features
            .iter()
            .enumerate()
            .filter(|(_, feature)| feature.time_ms >= shot_start && feature.time_ms < shot_end)
            .min_by_key(|(_, feature)| feature.time_ms.abs_diff(representative_time))
            .map(|(index, _)| index)
            .or_else(|| {
                scene_features
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, feature)| feature.time_ms.abs_diff(representative_time))
                    .map(|(index, _)| index)
            })
            .ok_or_else(|| "No decoded frame is available for a subtitle shot.".to_string())?;
        representatives[shot_index] = Some(feature_index);
        let sample_id = nearest_sample(
            &sorted_sample_pts,
            scene_features[feature_index].time_ms,
            1_000_000,
        )?;
        let path = if let Some(path) = paths_by_sample.get(&sample_id) {
            path.clone()
        } else {
            let path = media_dir.join(format!("shot-{:06}.jpg", shot_index + 1));
            representative_targets
                .entry(sample_id)
                .or_default()
                .push(shot_index);
            paths_by_sample.insert(sample_id, path.clone());
            path
        };
        shot_thumbnails[shot_index] = Some(path);
    }
    let total_shots = representative_targets.len() as u32;
    let mut completed_shots = 0;
    progress.report(
        ProgressPhase::ExtractingStills,
        completed_shots,
        total_shots,
        None,
    );
    let targets_by_keyframe =
        group_targets_by_keyframe(representative_targets, sync_sample_ids.as_deref())?;
    let shot_thumbnail_paths = shot_thumbnails
        .iter()
        .map(|path| path.clone().unwrap_or_default())
        .collect::<Vec<_>>();
    for (keyframe, targets) in targets_by_keyframe {
        if cancelled.load(Ordering::Relaxed) {
            return Err("Video import cancelled.".into());
        }
        let last_target_sample = targets
            .keys()
            .copied()
            .max()
            .ok_or_else(|| "No representative shot frames were selected.".to_string())?;
        decode_target_group(
            &mut video,
            &mut decoder,
            keyframe,
            last_target_sample,
            &sorted_sample_pts,
            &shot_thumbnail_paths,
            targets,
            progress,
            &mut completed_shots,
            total_shots,
            cancelled,
        )?;
    }
    if completed_shots != total_shots {
        return Err("Could not save every representative shot screenshot.".into());
    }
    let mut cue_thumbnails = vec![PathBuf::new(); cues.len()];
    for (shot_index, group) in cue_groups.iter().enumerate() {
        let Some(path) = shot_thumbnails[shot_index].as_ref() else {
            continue;
        };
        for &(_, cue_index) in group {
            cue_thumbnails[cue_index] = path.clone();
        }
    }
    if cue_thumbnails
        .iter()
        .any(|path| path.as_os_str().is_empty())
    {
        return Err("A subtitle cue was not assigned to a detected shot.".into());
    }

    let manifest = serde_json::json!({
        "video": video_path.file_name().map(|name| name.to_string_lossy().into_owned()),
        "subtitles": subtitle_path.file_name().map(|name| name.to_string_lossy().into_owned()),
        "shot_boundaries_ms": shot_boundaries,
        "cues": cues.iter().enumerate().map(|(index, cue)| serde_json::json!({
            "number": index + 1,
            "start_ms": cue.start_ms,
            "end_ms": cue.end_ms,
            "text": cue.text,
            "thumbnail": cue_thumbnails[index].file_name().map(|name| name.to_string_lossy().into_owned()),
        })).collect::<Vec<_>>(),
    });
    let manifest_bytes = serde_json::to_vec_pretty(&manifest).map_err(|error| error.to_string())?;
    std::fs::write(media_dir.join("manifest.json"), manifest_bytes)
        .map_err(|error| format!("Could not save the subtitle frame manifest: {error}"))?;

    Ok(ExtractedSubtitleVideo {
        title: video_title,
        video_path: video_path.to_path_buf(),
        subtitle_path: subtitle_path.to_path_buf(),
        cues,
        thumbnails: cue_thumbnails,
        media_dir,
    })
}

fn scene_sample_times(duration_ms: u64) -> Vec<u64> {
    // The broad scan is matched to random-access frames, avoiding a full GOP decode
    // for every timestamp. Longer clips use a lighter cadence; exact cut samples are
    // still taken in a second pass near strong candidates.
    let sample_count = ((duration_ms as f64 / 5_000.0).ceil() as usize)
        .clamp(MIN_SCENE_SAMPLES, MAX_SCENE_SAMPLES);
    (0..sample_count)
        .map(|index| {
            ((u128::from(duration_ms) * (index as u128 + 1)) / (sample_count as u128 + 1)) as u64
        })
        .collect()
}

fn sample_targets(
    times_ms: &[u64],
    sorted_sample_pts: &[(i64, u32)],
    timescale: u32,
) -> Result<Vec<(u32, u64)>, String> {
    let mut unique_targets = BTreeMap::new();
    for time_ms in times_ms {
        let ticks = (u128::from(*time_ms) * u128::from(timescale) + 500) / 1000;
        let target_pts = i64::try_from(ticks)
            .map_err(|_| "The scene timestamp is outside the video timeline range.".to_string())?;
        let (sample_pts, sample_id) = nearest_sample_entry(sorted_sample_pts, target_pts)?;
        let sample_time_ms =
            (mp4_timestamp_to_microseconds(sample_pts, timescale).max(0) / 1000) as u64;
        unique_targets.entry(sample_id).or_insert(sample_time_ms);
    }
    Ok(unique_targets.into_iter().collect())
}

fn group_targets_by_keyframe(
    targets_by_sample: HashMap<u32, Vec<usize>>,
    sync_sample_ids: Option<&[u32]>,
) -> Result<BTreeMap<u32, HashMap<u32, Vec<usize>>>, String> {
    let mut targets_by_keyframe = BTreeMap::new();
    for (sample_id, indexes) in targets_by_sample {
        let keyframe = preceding_sync_sample(sample_id, sync_sample_ids)?;
        targets_by_keyframe
            .entry(keyframe)
            .or_insert_with(HashMap::new)
            .entry(sample_id)
            .or_insert_with(Vec::new)
            .extend(indexes);
    }
    Ok(targets_by_keyframe)
}

#[allow(clippy::too_many_arguments)]
fn decode_scene_samples(
    video: &mut VideoIndex,
    decoder: &mut H264Decoder,
    times_ms: &[u64],
    target_sample_pts: &[(i64, u32)],
    sorted_sample_pts: &[(i64, u32)],
    timescale: u32,
    sync_sample_ids: Option<&[u32]>,
    phase: ProgressPhase,
    progress: &mut ProgressReporter<'_>,
    cancelled: &AtomicBool,
) -> Result<Vec<SceneFeature>, String> {
    let sample_targets = sample_targets(times_ms, target_sample_pts, timescale)?;
    let mut targets_by_sample = HashMap::new();
    for (target_index, (sample_id, _)) in sample_targets.iter().enumerate() {
        targets_by_sample.insert(*sample_id, vec![target_index]);
    }
    let targets_by_keyframe = group_targets_by_keyframe(targets_by_sample, sync_sample_ids)?;
    let total = sample_targets.len() as u32;
    let mut completed = 0;
    let mut features = Vec::with_capacity(sample_targets.len());
    progress.report(phase, completed, total, None);

    for (keyframe, mut targets) in targets_by_keyframe {
        if cancelled.load(Ordering::Relaxed) {
            return Err("Video import cancelled.".into());
        }
        let last_target_sample =
            targets.keys().copied().max().ok_or_else(|| {
                "No shot-analysis frames were assigned to a keyframe.".to_string()
            })?;
        decode_scene_group(
            video,
            decoder,
            keyframe,
            last_target_sample,
            sorted_sample_pts,
            &sample_targets,
            &mut targets,
            &mut features,
            progress,
            phase,
            &mut completed,
            total,
            cancelled,
        )?;
    }
    if completed != total {
        return Err("The video decoder could not analyze every selected shot frame.".into());
    }
    Ok(features)
}

#[allow(clippy::too_many_arguments)]
fn decode_scene_group(
    video: &mut VideoIndex,
    decoder: &mut H264Decoder,
    keyframe_sample: u32,
    last_target_sample: u32,
    sorted_sample_pts: &[(i64, u32)],
    sample_targets: &[(u32, u64)],
    targets: &mut HashMap<u32, Vec<usize>>,
    features: &mut Vec<SceneFeature>,
    progress: &mut ProgressReporter<'_>,
    phase: ProgressPhase,
    completed: &mut u32,
    total: u32,
    cancelled: &AtomicBool,
) -> Result<(), String> {
    if keyframe_sample > last_target_sample {
        return Err("The keyframe index is after a shot-analysis frame.".into());
    }
    let target_ids = targets.keys().copied().collect::<Vec<_>>();
    decode_target_frames(
        video,
        decoder,
        keyframe_sample,
        &target_ids,
        sorted_sample_pts,
        true,
        cancelled,
        |sample_id, picture| {
            let Some(indexes) = targets.remove(&sample_id) else {
                return Ok(());
            };
            let frame = scale_h264_picture(picture, SCENE_FEATURE_WIDTH, SCENE_FEATURE_HEIGHT)?;
            for index in indexes {
                let time_ms = sample_targets
                    .get(index)
                    .map(|(_, time_ms)| *time_ms)
                    .ok_or_else(|| "The shot-analysis timestamp is missing.".to_string())?;
                features.push(scene_feature(&frame, time_ms)?);
                *completed += 1;
            }
            let preview = progress.sampled_preview(picture);
            progress.report(phase, *completed, total, preview);
            Ok(())
        },
    )?;
    if !targets.is_empty() {
        return Err("The video decoder could not produce a selected shot frame.".into());
    }
    Ok(())
}

fn decode_target_frames(
    video: &mut VideoIndex,
    decoder: &mut H264Decoder,
    keyframe_sample: u32,
    target_sample_ids: &[u32],
    sorted_sample_pts: &[(i64, u32)],
    analyzing: bool,
    cancelled: &AtomicBool,
    mut on_frame: impl FnMut(u32, &H264Picture) -> Result<(), String>,
) -> Result<(), String> {
    if target_sample_ids.is_empty() {
        return Ok(());
    }
    let first_sample = keyframe_sample
        .checked_sub(1)
        .ok_or_else(|| "The video keyframe index is outside the timeline.".to_string())?
        as usize;
    let first = video
        .samples
        .get(first_sample)
        .ok_or_else(|| "The video keyframe index is outside the timeline.".to_string())?;
    if !first.is_sync {
        return Err("The selected random access sample is not a keyframe.".into());
    }
    let last_sample = target_sample_ids
        .iter()
        .copied()
        .max()
        .ok_or_else(|| "The frame selection is empty.".to_string())?
        .min(video.total_samples) as usize;
    let analysis_keyframe_only = analyzing
        && target_sample_ids
            .iter()
            .all(|sample_id| *sample_id == keyframe_sample);
    decoder.set_skip_deblock(analysis_keyframe_only);
    decoder.reset();
    decoder
        .configure_avcc(&video.avcc)
        .map_err(|error| format!("Could not initialize the H.264 decoder: {error}"))?;
    let mut pending = target_sample_ids
        .iter()
        .copied()
        .collect::<std::collections::HashSet<_>>();
    for sample_index in first_sample..last_sample {
        if cancelled.load(Ordering::Relaxed) {
            return Err("Video import cancelled.".into());
        }
        if pending.is_empty() {
            break;
        }
        let pts_us = video
            .samples
            .get(sample_index)
            .map(|sample| sample.presentation_time_us)
            .ok_or_else(|| "The video sample has no presentation timestamp.".to_string())?;
        let sample = video.read_sample(sample_index)?;
        let pictures = decoder.decode(&sample, pts_us).map_err(|error| {
            if cancelled.load(Ordering::Relaxed) {
                "Video import cancelled.".to_string()
            } else {
                format!("Could not decode {} video: {error}", video.codec_name)
            }
        })?;
        if cancelled.load(Ordering::Relaxed) {
            return Err("Video import cancelled.".into());
        }
        deliver_target_frames(pictures, sorted_sample_pts, &mut pending, &mut on_frame)?;
    }
    if !pending.is_empty() {
        let pictures = decoder.flush();
        if cancelled.load(Ordering::Relaxed) {
            return Err("Video import cancelled.".into());
        }
        deliver_target_frames(pictures, sorted_sample_pts, &mut pending, &mut on_frame)?;
    }
    if !pending.is_empty() {
        return Err("The video decoder could not reach every selected frame.".into());
    }
    Ok(())
}

fn deliver_target_frames(
    pictures: Vec<H264Picture>,
    sorted_sample_pts: &[(i64, u32)],
    pending: &mut std::collections::HashSet<u32>,
    on_frame: &mut impl FnMut(u32, &H264Picture) -> Result<(), String>,
) -> Result<(), String> {
    for picture in pictures {
        let sample_id = nearest_sample_pts(sorted_sample_pts, picture.pts)?;
        if !pending.remove(&sample_id) {
            continue;
        }
        on_frame(sample_id, &picture)?;
    }
    Ok(())
}

fn scaled_dimensions(
    source_width: u32,
    source_height: u32,
    max_width: u32,
    max_height: u32,
) -> Result<(u32, u32), String> {
    if source_width == 0 || source_height == 0 {
        return Err("The video decoder returned an empty frame.".into());
    }
    let scale = (max_width as f64 / source_width as f64)
        .min(max_height as f64 / source_height as f64)
        .min(1.0);
    Ok((
        ((source_width as f64 * scale).round() as u32).max(1),
        ((source_height as f64 * scale).round() as u32).max(1),
    ))
}

fn scale_h264_picture(
    picture: &H264Picture,
    max_width: u32,
    max_height: u32,
) -> Result<RgbFrame, String> {
    let (width, height) = (picture.width, picture.height);
    let y_len = picture
        .y_stride
        .checked_mul(height as usize)
        .ok_or_else(|| "The H.264 frame dimensions overflowed.".to_string())?;
    let chroma_len = picture
        .uv_stride
        .checked_mul(picture.chroma_height as usize)
        .ok_or_else(|| "The H.264 chroma dimensions overflowed.".to_string())?;
    if width == 0
        || height == 0
        || picture.chroma_width == 0
        || picture.chroma_height == 0
        || picture.y_stride < width as usize
        || picture.uv_stride < picture.chroma_width as usize
        || picture.y.len() < y_len
        || picture.u.len() < chroma_len
        || picture.v.len() < chroma_len
    {
        return Err("The H.264 decoder returned an invalid YUV frame.".into());
    }
    let (out_width, out_height) = scaled_dimensions(width, height, max_width, max_height)?;
    let rgb_len = (out_width as usize)
        .checked_mul(out_height as usize)
        .and_then(|pixels| pixels.checked_mul(3))
        .ok_or_else(|| "The H.264 frame is too large to convert to RGB.".to_string())?;
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(rgb_len)
        .map_err(|_| "Could not allocate an RGB video frame.".to_string())?;
    pixels.resize(rgb_len, 0);

    let (kr, kb) = match picture.color.matrix {
        5..=7 => (0.299_f32, 0.114_f32),
        9 | 10 => (0.2627_f32, 0.0593_f32),
        _ => (0.2126_f32, 0.0722_f32),
    };
    let kg = 1.0 - kr - kb;
    // Sample a small grid in each output pixel's source footprint. This box-filter approximation
    // downsamples the YUV planes directly instead of converting every source pixel to RGB and then
    // resizing the full-resolution RGB image. A 4K 16:9 scene-analysis frame takes about 83,000
    // source sample points instead of converting over 8 million pixels.
    let max_taps = if out_width <= 64 && out_height <= 64 {
        8_u32
    } else {
        4_u32
    };
    let taps_x = ((width as f64 / f64::from(out_width)).ceil() as u32).clamp(1, max_taps) as usize;
    let taps_y =
        ((height as f64 / f64::from(out_height)).ceil() as u32).clamp(1, max_taps) as usize;
    let scale_x = width as f64 / f64::from(out_width);
    let scale_y = height as f64 / f64::from(out_height);
    let inverse_sample_count = 1.0 / (taps_x * taps_y) as f32;
    let x_samples = (0..out_width as usize)
        .map(|out_x| {
            (0..taps_x)
                .map(|tap_x| {
                    let source_x = ((out_x as f64 + (tap_x as f64 + 0.5) / taps_x as f64) * scale_x)
                        .floor() as usize;
                    let source_x = source_x.min(width as usize - 1);
                    (source_x, source_x / 2)
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    let y_samples = (0..out_height as usize)
        .map(|out_y| {
            (0..taps_y)
                .map(|tap_y| {
                    let source_y = ((out_y as f64 + (tap_y as f64 + 0.5) / taps_y as f64) * scale_y)
                        .floor() as usize;
                    let source_y = source_y.min(height as usize - 1);
                    (
                        source_y * picture.y_stride,
                        (source_y / 2) * picture.uv_stride,
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect::<Vec<_>>();
    for out_y in 0..out_height as usize {
        for out_x in 0..out_width as usize {
            let mut y = 0.0;
            let mut cb = 0.0;
            let mut cr = 0.0;
            for &(y_row, uv_row) in &y_samples[out_y] {
                for &(x_column, uv_column) in &x_samples[out_x] {
                    y += f32::from(picture.y[y_row + x_column]);
                    let chroma_index = uv_row + uv_column;
                    cb += f32::from(picture.u[chroma_index]);
                    cr += f32::from(picture.v[chroma_index]);
                }
            }
            let y = y * inverse_sample_count;
            let cb = cb * inverse_sample_count;
            let cr = cr * inverse_sample_count;
            let (luma, blue_diff, red_diff) = if picture.color.full_range {
                ((y / 255.0), (cb - 128.0) / 255.0, (cr - 128.0) / 255.0)
            } else {
                (
                    (y - 16.0) / 219.0,
                    (cb - 128.0) / 224.0,
                    (cr - 128.0) / 224.0,
                )
            };
            let red = luma + 2.0 * (1.0 - kr) * red_diff;
            let blue = luma + 2.0 * (1.0 - kb) * blue_diff;
            let green = luma
                - 2.0 * kb * (1.0 - kb) / kg * blue_diff
                - 2.0 * kr * (1.0 - kr) / kg * red_diff;
            let pixel = (out_y * out_width as usize + out_x) * 3;
            pixels[pixel] = (red * 255.0).round().clamp(0.0, 255.0) as u8;
            pixels[pixel + 1] = (green * 255.0).round().clamp(0.0, 255.0) as u8;
            pixels[pixel + 2] = (blue * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    Ok(RgbFrame {
        width: out_width,
        height: out_height,
        pixels,
    })
}

fn scene_feature(frame: &RgbFrame, time_ms: u64) -> Result<SceneFeature, String> {
    let width = frame.width;
    let height = frame.height;
    let rgb = &frame.pixels;
    let mut luma = Vec::with_capacity((width * height) as usize);
    let mut luma_grid = vec![0.0; 64];
    let mut luma_histogram = vec![0.0; 16];
    let mut color_histogram = vec![0.0; 64];
    let mut region_colors = vec![0.0; 27];
    let mut region_counts = [0.0_f32; 9];
    let pixel_count = (width * height).max(1) as f32;
    for y in 0..height {
        for x in 0..width {
            let pixel = ((y * width + x) * 3) as usize;
            let red = rgb[pixel] as f32 / 255.0;
            let green = rgb[pixel + 1] as f32 / 255.0;
            let blue = rgb[pixel + 2] as f32 / 255.0;
            let value = red * 0.2126 + green * 0.7152 + blue * 0.0722;
            luma.push(value);
            let grid_x = (x * 8 / width).min(7) as usize;
            let grid_y = (y * 8 / height).min(7) as usize;
            luma_grid[grid_y * 8 + grid_x] += value;
            let luma_bin = ((value * 16.0) as usize).min(15);
            luma_histogram[luma_bin] += 1.0;
            let red_bin = ((red * 4.0) as usize).min(3);
            let green_bin = ((green * 4.0) as usize).min(3);
            let blue_bin = ((blue * 4.0) as usize).min(3);
            color_histogram[red_bin * 16 + green_bin * 4 + blue_bin] += 1.0;
            let region_x = (x * 3 / width).min(2) as usize;
            let region_y = (y * 3 / height).min(2) as usize;
            let region = region_y * 3 + region_x;
            region_colors[region * 3] += red;
            region_colors[region * 3 + 1] += green;
            region_colors[region * 3 + 2] += blue;
            region_counts[region] += 1.0;
        }
    }
    let mut grid_counts = [0.0_f32; 64];
    for y in 0..height {
        for x in 0..width {
            let index = ((y * 8 / height).min(7) * 8 + (x * 8 / width).min(7)) as usize;
            grid_counts[index] += 1.0;
        }
    }
    for (value, count) in luma_grid.iter_mut().zip(grid_counts) {
        *value /= count.max(1.0);
    }
    for value in &mut luma_histogram {
        *value /= pixel_count;
    }
    for value in &mut color_histogram {
        *value /= pixel_count;
    }
    for region in 0..9 {
        let count = region_counts[region].max(1.0);
        for channel in 0..3 {
            region_colors[region * 3 + channel] /= count;
        }
    }

    let mut edge_histogram = vec![0.0; 8];
    let mut edge_energy = 0.0;
    let mut edge_count = 0_u32;
    if width > 2 && height > 2 {
        for y in 1..height - 1 {
            for x in 1..width - 1 {
                let index = (y * width + x) as usize;
                let horizontal = luma[index + 1] - luma[index - 1];
                let vertical = luma[index + width as usize] - luma[index - width as usize];
                let magnitude = (horizontal * horizontal + vertical * vertical).sqrt();
                let orientation = vertical.atan2(horizontal) + std::f32::consts::PI;
                let bin = ((orientation / (2.0 * std::f32::consts::PI) * 8.0) as usize).min(7);
                edge_histogram[bin] += magnitude;
                edge_energy += magnitude;
                edge_count += 1;
            }
        }
    }
    if edge_energy > 0.0 {
        for value in &mut edge_histogram {
            *value /= edge_energy;
        }
    }
    if edge_count > 0 {
        edge_energy /= edge_count as f32;
    }

    Ok(SceneFeature {
        time_ms,
        luma_grid,
        luma_histogram,
        color_histogram,
        region_colors,
        edge_histogram,
        edge_energy,
    })
}

fn mean_absolute_difference(left: &[f32], right: &[f32]) -> f32 {
    let count = left.len().min(right.len());
    if count == 0 {
        return 0.0;
    }
    left.iter()
        .zip(right)
        .take(count)
        .map(|(left, right)| (left - right).abs())
        .sum::<f32>()
        / count as f32
}

fn histogram_distance(left: &[f32], right: &[f32]) -> f32 {
    (left
        .iter()
        .zip(right)
        .map(|(left, right)| (left - right).abs())
        .sum::<f32>()
        * 0.5)
        .clamp(0.0, 1.0)
}

fn scene_difference(left: &SceneFeature, right: &SceneFeature) -> (f32, f32) {
    let color_score = (histogram_distance(&left.color_histogram, &right.color_histogram) * 0.52
        + mean_absolute_difference(&left.region_colors, &right.region_colors) * 0.48)
        .clamp(0.0, 1.0);
    let structural_score =
        (mean_absolute_difference(&left.luma_grid, &right.luma_grid) * 2.0 * 0.56
            + histogram_distance(&left.luma_histogram, &right.luma_histogram) * 0.22
            + histogram_distance(&left.edge_histogram, &right.edge_histogram) * 0.18
            + (left.edge_energy - right.edge_energy).abs() * 0.04)
            .clamp(0.0, 1.0);
    (color_score, structural_score)
}

fn average_scene_features(features: &[SceneFeature], time_ms: u64) -> Option<SceneFeature> {
    let first = features.first()?;
    let count = features.len() as f32;
    let mut result = SceneFeature {
        time_ms,
        luma_grid: vec![0.0; first.luma_grid.len()],
        luma_histogram: vec![0.0; first.luma_histogram.len()],
        color_histogram: vec![0.0; first.color_histogram.len()],
        region_colors: vec![0.0; first.region_colors.len()],
        edge_histogram: vec![0.0; first.edge_histogram.len()],
        edge_energy: 0.0,
    };
    for feature in features {
        for (sum, value) in result.luma_grid.iter_mut().zip(&feature.luma_grid) {
            *sum += value;
        }
        for (sum, value) in result
            .luma_histogram
            .iter_mut()
            .zip(&feature.luma_histogram)
        {
            *sum += value;
        }
        for (sum, value) in result
            .color_histogram
            .iter_mut()
            .zip(&feature.color_histogram)
        {
            *sum += value;
        }
        for (sum, value) in result.region_colors.iter_mut().zip(&feature.region_colors) {
            *sum += value;
        }
        for (sum, value) in result
            .edge_histogram
            .iter_mut()
            .zip(&feature.edge_histogram)
        {
            *sum += value;
        }
        result.edge_energy += feature.edge_energy;
    }
    for values in [
        &mut result.luma_grid,
        &mut result.luma_histogram,
        &mut result.color_histogram,
        &mut result.region_colors,
        &mut result.edge_histogram,
    ] {
        for value in values {
            *value /= count;
        }
    }
    result.edge_energy /= count;
    Some(result)
}

fn scene_candidates(features: &[SceneFeature]) -> Vec<SceneCandidate> {
    if features.len() < 2 {
        return Vec::new();
    }
    let mut scores = vec![0.0; features.len()];
    let mut colors = vec![0.0; features.len()];
    let mut structures = vec![0.0; features.len()];
    for index in 1..features.len() {
        let (adjacent_color, adjacent_structure) =
            scene_difference(&features[index - 1], &features[index]);
        let mut best = adjacent_color * 0.48 + adjacent_structure * 0.52;
        let mut best_color = adjacent_color;
        let mut best_structure = adjacent_structure;
        if index >= 2 {
            let (broader_color, broader_structure) =
                scene_difference(&features[index - 2], &features[index]);
            let broader = (broader_color * 0.48 + broader_structure * 0.52) * 0.72;
            if broader > best {
                best = broader;
                best_color = broader_color * 0.72;
            }
            best_structure = best_structure.max(broader_structure * 0.72);
        }
        let previous_start = index.saturating_sub(2);
        let current_end = (index + 2).min(features.len());
        if let (Some(previous), Some(current)) = (
            average_scene_features(
                &features[previous_start..index],
                features[index - 1].time_ms,
            ),
            average_scene_features(&features[index..current_end], features[index].time_ms),
        ) {
            let (window_color, window_structure) = scene_difference(&previous, &current);
            let internal_drift = (if index >= 2 {
                let (drift_color, _) = scene_difference(&features[index - 2], &features[index - 1]);
                drift_color
            } else {
                0.0
            }) + (if index + 1 < features.len() {
                let (drift_color, _) = scene_difference(&features[index], &features[index + 1]);
                drift_color
            } else {
                0.0
            });
            let penalty = (internal_drift * 0.12).min(0.10);
            let window_score =
                ((window_color * 0.48 + window_structure * 0.52) * 1.18 - penalty).max(0.0);
            if window_score > best {
                best = window_score;
                best_color = (window_color - penalty).max(0.0);
            }
            best_structure = best_structure.max((window_structure - penalty).max(0.0));
        }
        scores[index] = best.clamp(0.0, 1.0);
        colors[index] = best_color.min(1.0);
        structures[index] = best_structure.min(1.0);
    }

    let nonzero = scores
        .iter()
        .copied()
        .filter(|score| *score > 0.0)
        .collect::<Vec<_>>();
    if nonzero.is_empty() {
        return Vec::new();
    }
    let average = nonzero.iter().sum::<f32>() / nonzero.len() as f32;
    let mut sorted = nonzero.clone();
    sorted.sort_by(f32::total_cmp);
    let percentile = |values: &[f32], fraction: f32| {
        if values.is_empty() {
            return 0.0;
        }
        let index = ((values.len() - 1) as f32 * fraction).floor() as usize;
        values[index.min(values.len() - 1)]
    };
    let median = percentile(&sorted, 0.50);
    let soft_floor = percentile(&sorted, 0.70);
    let hard_floor = percentile(&sorted, 0.84);
    let color_values = colors
        .iter()
        .copied()
        .filter(|score| *score > 0.0)
        .collect::<Vec<_>>();
    let structural_values = structures
        .iter()
        .copied()
        .filter(|score| *score > 0.0)
        .collect::<Vec<_>>();
    let average_color = color_values.iter().sum::<f32>() / color_values.len().max(1) as f32;
    let average_structure =
        structural_values.iter().sum::<f32>() / structural_values.len().max(1) as f32;
    // Palette and composition are scored separately, then combined with local
    // prominence so a lighting drift or a burst of motion does not dominate.
    let adaptive_floor = 0.105_f32
        .max(average * 1.18)
        .max(median * 1.38)
        .max(soft_floor * 0.92);
    let major_floor = (adaptive_floor * 1.24)
        .max(average * 1.48)
        .max(hard_floor * 0.90);

    let mut candidates = Vec::new();
    for index in 1..features.len() {
        let score = scores[index];
        // Keep stills only for strongly different shots, not ordinary movement
        // or lighting changes between neighboring samples.
        if score < MIN_SCENE_CHANGE_SCORE || score < adaptive_floor {
            continue;
        }
        let local_start = index.saturating_sub(2).max(1);
        let local_end = (index + 2).min(features.len() - 1);
        let local_max = scores[local_start..=local_end]
            .iter()
            .copied()
            .fold(score, f32::max);
        if score < local_max * 0.90 {
            continue;
        }
        let color_score = colors[index];
        let structural_score = structures[index];
        let context_start = index.saturating_sub(5).max(1);
        let context_end = (index + 5).min(features.len() - 1);
        let mut context = Vec::new();
        for context_index in context_start..=context_end {
            if context_index != index {
                context.push(scores[context_index]);
            }
        }
        let context_average = context.iter().sum::<f32>() / context.len().max(1) as f32;
        let prominence = score - context_average;
        let has_color_change = color_score >= 0.085_f32.max(average_color * 1.15);
        let has_structural_change = structural_score >= 0.105_f32.max(average_structure * 1.15);
        let is_major = score >= major_floor;
        if !(has_color_change || has_structural_change || is_major) {
            continue;
        }
        if prominence < adaptive_floor * 0.12 && !is_major {
            continue;
        }
        let final_score =
            score + prominence.max(0.0) * 0.55 + color_score * 0.48 + structural_score * 0.58;
        candidates.push(SceneCandidate {
            time_ms: features[index].time_ms,
            left_time_ms: features[index - 1].time_ms,
            right_time_ms: features[index].time_ms,
            score: final_score,
            color_score,
            structural_score,
        });
    }
    candidates.sort_by(|left, right| {
        let left_boundary = left.color_score + left.structural_score * 0.82;
        let right_boundary = right.color_score + right.structural_score * 0.82;
        right_boundary
            .total_cmp(&left_boundary)
            .then_with(|| right.score.total_cmp(&left.score))
            .then_with(|| left.time_ms.cmp(&right.time_ms))
    });
    candidates
}

fn scene_refinement_times(
    features: &[SceneFeature],
    candidates: &[SceneCandidate],
    duration_ms: u64,
) -> Vec<u64> {
    if features.len() < 2 || candidates.is_empty() {
        return Vec::new();
    }
    // Sample inside the strongest coarse transition brackets to localize cuts.
    let maximum_samples = MAX_SCENE_REFINEMENT_SAMPLES.min(16.max(candidates.len() * 2));
    let mut selected = Vec::new();
    let mut occupied = std::collections::BTreeSet::new();
    for candidate in candidates {
        let span = candidate
            .right_time_ms
            .saturating_sub(candidate.left_time_ms);
        if span < 300 {
            continue;
        }
        for numerator in [1_u64, 2] {
            let time = candidate.left_time_ms + span * numerator / 3;
            if time == 0 || time >= duration_ms || !occupied.insert(time) {
                continue;
            }
            selected.push(time);
            if selected.len() >= maximum_samples {
                return selected;
            }
        }
    }
    selected.sort_unstable();
    selected
}

fn select_scene_boundaries(
    features: &[SceneFeature],
    duration_ms: u64,
    coarse_sample_count: usize,
) -> Vec<u64> {
    let candidates = scene_candidates(features);
    if candidates.is_empty() {
        return Vec::new();
    }
    let approximate_step = duration_ms / (coarse_sample_count as u64 + 1);
    // Greedy score ranking keeps one strong candidate from each nearby cluster.
    let minimum_gap = (approximate_step / 3).clamp(700, 2_500);
    let maximum_boundaries = (duration_ms / 8_000).clamp(12, 512) as usize;
    let mut ranked = candidates;
    ranked.sort_by(|left, right| {
        let left_rank = left.color_score + left.structural_score * 0.82;
        let right_rank = right.color_score + right.structural_score * 0.82;
        right_rank
            .total_cmp(&left_rank)
            .then_with(|| right.score.total_cmp(&left.score))
            .then_with(|| left.time_ms.cmp(&right.time_ms))
    });
    let mut selected = Vec::new();
    for candidate in ranked {
        if candidate.time_ms <= minimum_gap
            || candidate.time_ms >= duration_ms.saturating_sub(minimum_gap)
        {
            continue;
        }
        if selected
            .iter()
            .all(|selected_time: &u64| selected_time.abs_diff(candidate.time_ms) >= minimum_gap)
        {
            selected.push(candidate.time_ms);
            if selected.len() >= maximum_boundaries {
                break;
            }
        }
    }
    selected.sort_unstable();
    selected
}

#[allow(clippy::too_many_arguments)]
fn decode_target_group(
    video: &mut VideoIndex,
    decoder: &mut H264Decoder,
    keyframe_sample: u32,
    last_target_sample: u32,
    sorted_sample_pts: &[(i64, u32)],
    thumbnails: &[PathBuf],
    mut targets: HashMap<u32, Vec<usize>>,
    progress: &ProgressReporter<'_>,
    completed_shots: &mut u32,
    total_shots: u32,
    cancelled: &AtomicBool,
) -> Result<(), String> {
    if keyframe_sample > last_target_sample {
        return Err("The keyframe index is after a representative shot frame.".into());
    }
    let target_ids = targets.keys().copied().collect::<Vec<_>>();
    decode_target_frames(
        video,
        decoder,
        keyframe_sample,
        &target_ids,
        sorted_sample_pts,
        false,
        cancelled,
        |sample_id, picture| {
            let Some(shot_indexes) = targets.remove(&sample_id) else {
                return Ok(());
            };
            let frame = scale_h264_picture(picture, THUMBNAIL_WIDTH, THUMBNAIL_HEIGHT)?;
            for shot_index in &shot_indexes {
                let thumbnail = thumbnails.get(*shot_index).ok_or_else(|| {
                    "The representative shot screenshot path is missing.".to_string()
                })?;
                save_thumbnail(&frame, thumbnail)?;
            }
            *completed_shots += shot_indexes.len() as u32;
            progress.report(
                ProgressPhase::ExtractingStills,
                *completed_shots,
                total_shots,
                Some(frame),
            );
            Ok(())
        },
    )?;
    if !targets.is_empty() {
        return Err("The video decoder could not produce every representative shot frame.".into());
    }
    Ok(())
}

fn nearest_sample(
    sorted_sample_pts: &[(i64, u32)],
    time_ms: u64,
    timescale: u32,
) -> Result<u32, String> {
    if sorted_sample_pts.is_empty() || timescale == 0 {
        return Err("The video has no usable timestamps.".into());
    }
    let ticks = (u128::from(time_ms) * u128::from(timescale) + 500) / 1000;
    let target_pts = i64::try_from(ticks)
        .map_err(|_| "The subtitle timestamp is outside the video timeline range.".to_string())?;
    nearest_sample_pts(sorted_sample_pts, target_pts)
}

fn nearest_sample_pts(sorted_sample_pts: &[(i64, u32)], target_pts: i64) -> Result<u32, String> {
    Ok(nearest_sample_entry(sorted_sample_pts, target_pts)?.1)
}

fn nearest_sample_entry(
    sorted_sample_pts: &[(i64, u32)],
    target_pts: i64,
) -> Result<(i64, u32), String> {
    if sorted_sample_pts.is_empty() {
        return Err("The video has no usable timestamps.".into());
    }
    let insertion = sorted_sample_pts.partition_point(|(pts, _)| *pts < target_pts);
    let before = insertion
        .checked_sub(1)
        .and_then(|index| sorted_sample_pts.get(index));
    let after = sorted_sample_pts.get(insertion);
    match (before, after) {
        (Some(before), Some(after)) => {
            if before.0.abs_diff(target_pts) <= after.0.abs_diff(target_pts) {
                Ok(*before)
            } else {
                Ok(*after)
            }
        }
        (Some(sample), None) | (None, Some(sample)) => Ok(*sample),
        (None, None) => Err("The subtitle timestamp does not match a video frame.".into()),
    }
}

fn preceding_sync_sample(target_sample: u32, sync_samples: Option<&[u32]>) -> Result<u32, String> {
    let Some(sync_samples) = sync_samples else {
        // ISO BMFF specifies that every sample is a random access point when stss is absent.
        return Ok(target_sample);
    };
    let index = sync_samples.partition_point(|sample_id| *sample_id <= target_sample);
    index
        .checked_sub(1)
        .and_then(|index| sync_samples.get(index))
        .copied()
        .ok_or_else(|| "The video has no keyframe before a subtitle cue.".into())
}

fn save_thumbnail(frame: &RgbFrame, path: &Path) -> Result<(), String> {
    let file = File::create(path)
        .map_err(|error| format!("Could not save the screenshot {}: {error}", path.display()))?;
    image::codecs::jpeg::JpegEncoder::new_with_quality(file, 82)
        .encode(
            &frame.pixels,
            frame.width,
            frame.height,
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|error| "Could not encode a video screenshot: ".to_owned() + &error.to_string())
}

fn path_stem(path: &Path) -> Result<String, String> {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .map(str::to_owned)
        .filter(|stem| !stem.trim().is_empty())
        .ok_or_else(|| format!("Could not read a title from {}.", path.display()))
}

fn safe_component(value: &str) -> String {
    value
        .chars()
        .take(120)
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, ' ' | '-' | '_' | '.') {
                character
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim()
        .trim_matches('.')
        .to_owned()
}

fn format_time(milliseconds: u64) -> String {
    let total_seconds = milliseconds / 1000;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        total_seconds / 3600,
        (total_seconds / 60) % 60,
        total_seconds % 60,
        milliseconds % 1000
    )
}
