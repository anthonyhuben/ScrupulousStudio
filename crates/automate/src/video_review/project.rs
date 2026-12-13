//! Saved reviews and paired media project files.

use super::{SubtitleVideoCueEdit, SubtitleVideoReview};
use crate::video_action;
use scrupulous_studio_engine::io;
use std::path::{Path, PathBuf};

#[derive(serde::Deserialize, serde::Serialize)]
struct SavedSubtitleVideoReview {
    version: u32,
    #[serde(default)]
    review_mode: bool,
    title: String,
    video_path: PathBuf,
    subtitle_path: PathBuf,
    sync_confirmed: bool,
    #[serde(default)]
    action_model: video_action::ModelVariant,
    cues: Vec<SavedSubtitleVideoCue>,
}

#[derive(serde::Deserialize, serde::Serialize)]
struct SavedSubtitleVideoCue {
    start_ms: u64,
    end_ms: u64,
    text: String,
    action_before: String,
    action_between: String,
    #[serde(default)]
    thumbnail: String,
}

#[derive(serde::Deserialize)]
struct ImportedSubtitleVideoManifest {
    video: Option<String>,
    subtitles: Option<String>,
    cues: Vec<ImportedSubtitleVideoCue>,
}

#[derive(serde::Deserialize)]
struct ImportedSubtitleVideoCue {
    start_ms: u64,
    end_ms: u64,
    #[serde(default)]
    text: Option<String>,
    thumbnail: String,
}

pub(super) fn find_paired_subtitle(video_path: &Path) -> Option<PathBuf> {
    let parent = video_path.parent()?;
    let stem = video_path.file_stem()?.to_str()?;
    scrupulous_switcher::subtitle::SUPPORTED_TEXT_EXTENSIONS
        .iter()
        .map(|extension| parent.join(format!("{stem}.{extension}")))
        .find(|candidate| {
            let Ok(metadata) = std::fs::metadata(candidate) else {
                return false;
            };
            if metadata.len() > 16 * 1024 * 1024 {
                return false;
            }
            std::fs::read(candidate).is_ok_and(|bytes| {
                scrupulous_switcher::subtitle::read_cues_from_bytes(
                    &bytes,
                    candidate
                        .extension()
                        .and_then(|extension| extension.to_str()),
                )
                .is_ok()
            })
        })
}

const MAX_SAVED_SUBTITLE_REVIEW_BYTES: u64 = 32 * 1024 * 1024;

fn project_video_review_dir(project_path: &Path) -> PathBuf {
    let mut folder_name = project_path
        .file_name()
        .map(std::ffi::OsStr::to_os_string)
        .unwrap_or_else(|| "Scrupulous.scrupulous-project".into());
    folder_name.push(".media");
    project_path.with_file_name(folder_name)
}

fn subtitle_video_image_names(cues: &[SubtitleVideoCueEdit]) -> Vec<String> {
    let mut names_by_path = std::collections::HashMap::<PathBuf, String>::new();
    let mut next_name = 1;
    cues.iter()
        .map(|cue| {
            if let Some(name) = names_by_path.get(&cue.thumbnail) {
                return name.clone();
            }
            let name = format!("image-{next_name:06}.jpg");
            next_name += 1;
            names_by_path.insert(cue.thumbnail.clone(), name.clone());
            name
        })
        .collect()
}

pub(super) fn video_media_project_root(review: &SubtitleVideoReview) -> PathBuf {
    if let Some(root) = &review.media_project_root {
        return root.clone();
    }
    if let Some(root) = review.media_dir.parent()
        && root
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.to_ascii_lowercase().ends_with(".scrupulous-media"))
    {
        return root.to_path_buf();
    }
    let safe_title = review
        .title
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
        .to_owned();
    review
        .video_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!(
            "{}.scrupulous-media",
            if safe_title.is_empty() {
                "Video Subtitles"
            } else {
                safe_title.as_str()
            }
        ))
}

pub(super) fn update_saved_video_review_paths(
    review: &mut SubtitleVideoReview,
    media_dir: PathBuf,
) {
    review.media_dir = media_dir.clone();
    let thumbnail_names = subtitle_video_image_names(&review.cues);
    for (cue, thumbnail_name) in review.cues.iter_mut().zip(thumbnail_names) {
        cue.thumbnail = media_dir.join("images").join(thumbnail_name);
    }
    for texture in &mut review.textures {
        *texture = None;
    }
    review.saved = true;
}

pub(super) fn save_subtitle_video_review(
    project_path: &Path,
    review: &SubtitleVideoReview,
    review_mode: bool,
) -> Result<PathBuf, String> {
    save_subtitle_video_review_to_dir(&project_video_review_dir(project_path), review, review_mode)
}

pub(super) fn save_subtitle_video_review_to_dir(
    media_dir: &Path,
    review: &SubtitleVideoReview,
    review_mode: bool,
) -> Result<PathBuf, String> {
    let media_dir = media_dir.to_path_buf();
    let image_dir = media_dir.join("images");
    std::fs::create_dir_all(&image_dir).map_err(|error| {
        format!(
            "Could not create project media folder {}: {error}",
            image_dir.display()
        )
    })?;
    let thumbnail_names = subtitle_video_image_names(&review.cues);
    let mut copied_names = std::collections::HashSet::new();
    for (cue, filename) in review.cues.iter().zip(&thumbnail_names) {
        if !copied_names.insert(filename.clone()) {
            continue;
        }
        let destination = image_dir.join(filename);
        if cue.thumbnail != destination {
            std::fs::copy(&cue.thumbnail, &destination).map_err(|error| {
                format!(
                    "Could not copy screenshot {} into the project folder: {error}",
                    cue.thumbnail.display()
                )
            })?;
        }
    }
    let saved = SavedSubtitleVideoReview {
        version: 3,
        review_mode,
        title: review.title.clone(),
        video_path: review.video_path.clone(),
        subtitle_path: review.subtitle_path.clone(),
        sync_confirmed: review.sync_confirmed,
        action_model: review.action_model,
        cues: review
            .cues
            .iter()
            .zip(&thumbnail_names)
            .map(|(cue, thumbnail)| SavedSubtitleVideoCue {
                start_ms: cue.cue.start_ms,
                end_ms: cue.cue.end_ms,
                text: cue.cue.text.clone(),
                action_before: cue.action_before.clone(),
                action_between: cue.action_between.clone(),
                thumbnail: thumbnail.clone(),
            })
            .collect(),
    };
    let bytes = serde_json::to_vec_pretty(&saved).map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_SAVED_SUBTITLE_REVIEW_BYTES {
        return Err("The saved video review is larger than 32 MB.".into());
    }
    io::atomic_write(&media_dir.join("review.json"), &bytes).map_err(|error| error.to_string())?;
    Ok(media_dir)
}

pub(super) fn load_subtitle_video_review(
    project_path: &Path,
) -> Result<Option<(SubtitleVideoReview, bool)>, String> {
    load_saved_subtitle_video_review_dir(&project_video_review_dir(project_path))
}

pub(super) fn load_saved_subtitle_video_review_dir(
    media_dir: &Path,
) -> Result<Option<(SubtitleVideoReview, bool)>, String> {
    let media_dir = media_dir.to_path_buf();
    let review_path = media_dir.join("review.json");
    if !review_path.exists() {
        return Ok(None);
    }
    let metadata = std::fs::metadata(&review_path).map_err(|error| error.to_string())?;
    if metadata.len() > MAX_SAVED_SUBTITLE_REVIEW_BYTES {
        return Err("The saved video review is larger than 32 MB.".into());
    }
    let bytes = std::fs::read(&review_path).map_err(|error| error.to_string())?;
    let saved: SavedSubtitleVideoReview =
        serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    if !matches!(saved.version, 1 | 2 | 3) || saved.cues.is_empty() || saved.cues.len() > 5_000 {
        return Err("The saved video review has an unsupported format.".into());
    }
    let review_mode = saved.review_mode;
    let image_dir = media_dir.join("images");
    let mut cues = Vec::with_capacity(saved.cues.len());
    for (index, cue) in saved.cues.into_iter().enumerate() {
        if cue.start_ms >= cue.end_ms {
            return Err(format!(
                "Saved subtitle cue {} has invalid timing.",
                index + 1
            ));
        }
        let thumbnail_name = if saved.version == 1 {
            format!("cue-{:06}.jpg", index + 1)
        } else {
            let name = Path::new(&cue.thumbnail);
            if cue.thumbnail.is_empty()
                || name.file_name().and_then(|name| name.to_str()) != Some(cue.thumbnail.as_str())
            {
                return Err(format!(
                    "Saved subtitle cue {} has an invalid screenshot name.",
                    index + 1
                ));
            }
            cue.thumbnail.clone()
        };
        let thumbnail = image_dir.join(thumbnail_name);
        if !thumbnail.is_file() {
            return Err(format!(
                "Screenshot {} is missing from the project media folder.",
                thumbnail.display()
            ));
        }
        cues.push(SubtitleVideoCueEdit {
            cue: scrupulous_switcher::srt::SubtitleCue {
                start_ms: cue.start_ms,
                end_ms: cue.end_ms,
                text: cue.text,
            },
            thumbnail,
            action_before: cue.action_before,
            action_between: cue.action_between,
            possible_character_names: Vec::new(),
            possible_speaker: None,
            speaker_dialogue: None,
        });
    }
    let texture_count = cues.len();
    Ok(Some((
        SubtitleVideoReview {
            title: saved.title,
            video_path: saved.video_path,
            subtitle_path: saved.subtitle_path,
            media_dir,
            media_project_root: None,
            cues,
            textures: (0..texture_count).map(|_| None).collect(),
            sync_confirmed: saved.sync_confirmed,
            saved: true,
            error: None,
            action_generation: video_action::ActionGeneration::default(),
            action_model: saved.action_model,
            confirm_clear_actions: false,
            possible_characters: Vec::new(),
        },
        review_mode,
    )))
}

fn safe_media_source_path(
    media_project_dir: &Path,
    file_name: Option<&str>,
    description: &str,
) -> Result<Option<PathBuf>, String> {
    let Some(file_name) = file_name else {
        return Ok(None);
    };
    let name = Path::new(file_name);
    if name.file_name().and_then(|name| name.to_str()) != Some(file_name) {
        return Err(format!(
            "The media project has an invalid {description} filename."
        ));
    }
    let parent = media_project_dir.parent().unwrap_or_else(|| Path::new("."));
    Ok(Some(parent.join(file_name)))
}

pub(super) fn load_subtitle_video_media_project(
    media_project_dir: &Path,
) -> Result<SubtitleVideoReview, String> {
    let project_name = media_project_dir
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    if !project_name
        .to_ascii_lowercase()
        .ends_with(".scrupulous-media")
    {
        return Err("Choose a folder ending in .scrupulous-media.".into());
    }
    let media_project_dir = media_project_dir.to_path_buf();
    let review_dir = media_project_dir.join("subtitle-review");
    if let Some((mut review, _)) = load_saved_subtitle_video_review_dir(&review_dir)? {
        review.media_project_root = Some(media_project_dir);
        return Ok(review);
    }

    let manifest_path = review_dir.join("manifest.json");
    let metadata = std::fs::metadata(&manifest_path).map_err(|error| {
        format!(
            "Could not read the media project manifest {}: {error}",
            manifest_path.display()
        )
    })?;
    if metadata.len() > MAX_SAVED_SUBTITLE_REVIEW_BYTES {
        return Err("The media project manifest is larger than 32 MB.".into());
    }
    let bytes = std::fs::read(&manifest_path).map_err(|error| error.to_string())?;
    let manifest: ImportedSubtitleVideoManifest =
        serde_json::from_slice(&bytes).map_err(|error| error.to_string())?;
    if manifest.cues.is_empty() || manifest.cues.len() > 5_000 {
        return Err("The media project does not contain a supported subtitle cue list.".into());
    }

    let video_path =
        safe_media_source_path(&media_project_dir, manifest.video.as_deref(), "video")?
            .unwrap_or_else(|| {
                let title = project_name
                    .strip_suffix(".scrupulous-media")
                    .unwrap_or(project_name);
                media_project_dir
                    .parent()
                    .unwrap_or_else(|| Path::new("."))
                    .join(format!("{title}.mp4"))
            });
    let subtitle_path = safe_media_source_path(
        &media_project_dir,
        manifest.subtitles.as_deref(),
        "subtitle",
    )?
    .or_else(|| find_paired_subtitle(&video_path))
    .unwrap_or_else(|| video_path.with_extension("srt"));
    let title = video_path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.trim().is_empty())
        .or_else(|| {
            project_name
                .strip_suffix(".scrupulous-media")
                .filter(|stem| !stem.trim().is_empty())
        })
        .unwrap_or("Video Subtitles")
        .to_owned();

    let fallback_cues = if manifest.cues.iter().any(|cue| cue.text.is_none()) {
        let subtitle_metadata = std::fs::metadata(&subtitle_path).map_err(|error| {
            format!(
                "The media project manifest is missing cue text and its subtitle file could not be read at {}: {error}",
                subtitle_path.display()
            )
        })?;
        if subtitle_metadata.len() > 16 * 1024 * 1024 {
            return Err("The media project's subtitle file is larger than 16 MB.".into());
        }
        let extension = subtitle_path
            .extension()
            .and_then(|extension| extension.to_str())
            .ok_or_else(|| "The media project's subtitle file has no extension.".to_string())?;
        let subtitle_bytes = std::fs::read(&subtitle_path).map_err(|error| error.to_string())?;
        let cues =
            scrupulous_switcher::subtitle::read_cues_from_bytes(&subtitle_bytes, Some(extension))
                .map_err(|error| error.to_string())?;
        if cues.len() != manifest.cues.len() {
            return Err(
                "The media project cue list does not match its paired subtitle file.".into(),
            );
        }
        Some(cues)
    } else {
        None
    };

    let mut cues = Vec::with_capacity(manifest.cues.len());
    for (index, cue) in manifest.cues.into_iter().enumerate() {
        if cue.start_ms >= cue.end_ms {
            return Err(format!(
                "Media project cue {} has invalid timing.",
                index + 1
            ));
        }
        let thumbnail_name = Path::new(&cue.thumbnail);
        if cue.thumbnail.is_empty()
            || thumbnail_name.file_name().and_then(|name| name.to_str())
                != Some(cue.thumbnail.as_str())
        {
            return Err(format!(
                "Media project cue {} has an invalid screenshot name.",
                index + 1
            ));
        }
        let mut thumbnail = review_dir.join(&cue.thumbnail);
        if !thumbnail.is_file() {
            thumbnail = review_dir.join("images").join(&cue.thumbnail);
        }
        if !thumbnail.is_file() {
            return Err(format!(
                "Screenshot {} is missing from the media project.",
                thumbnail.display()
            ));
        }
        let text = cue
            .text
            .or_else(|| {
                fallback_cues
                    .as_ref()
                    .and_then(|subtitle_cues| subtitle_cues.get(index))
                    .map(|subtitle_cue| subtitle_cue.text.clone())
            })
            .ok_or_else(|| format!("Media project cue {} has no dialogue text.", index + 1))?;
        cues.push(SubtitleVideoCueEdit {
            cue: scrupulous_switcher::srt::SubtitleCue {
                start_ms: cue.start_ms,
                end_ms: cue.end_ms,
                text,
            },
            thumbnail,
            action_before: String::new(),
            action_between: String::new(),
            possible_character_names: Vec::new(),
            possible_speaker: None,
            speaker_dialogue: None,
        });
    }
    let texture_count = cues.len();
    Ok(SubtitleVideoReview {
        title,
        video_path,
        subtitle_path,
        media_dir: review_dir,
        media_project_root: Some(media_project_dir),
        cues,
        textures: (0..texture_count).map(|_| None).collect(),
        sync_confirmed: false,
        saved: false,
        error: None,
        action_generation: video_action::ActionGeneration::default(),
        action_model: video_action::ModelVariant::default(),
        confirm_clear_actions: false,
        possible_characters: Vec::new(),
    })
}
