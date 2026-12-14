//! Video Review and its desktop editor integration.

mod project;

use crate::{
    model_download, subtitle_video, video_action,
    video_progress::{ProgressAction, ShotProgress, load_still_texture},
};
use project::{
    find_paired_subtitle, load_subtitle_video_media_project, load_subtitle_video_review,
    save_subtitle_video_review, save_subtitle_video_review_to_dir, update_saved_video_review_paths,
    video_media_project_root,
};
use scrupulous_studio_engine::Session;
use scrupulous_studio_ui::{ScriptApp, SubtitleVideoToolbarAction, SubtitleVideoToolbarState};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    time::{Duration, Instant},
};

struct ActiveSubtitleVideoLoad {
    receiver: Receiver<Result<subtitle_video::ExtractedSubtitleVideo, String>>,
    latest: Arc<Mutex<Option<subtitle_video::LoadUpdate>>>,
    progress: Option<(subtitle_video::ProgressPhase, u32, u32)>,
    preview: Option<egui::TextureHandle>,
    filename: String,
    started: Instant,
    cancelled: Arc<AtomicBool>,
}

impl ActiveSubtitleVideoLoad {
    fn show(&mut self, ctx: &egui::Context) {
        let latest = self.latest.lock().ok().and_then(|mut latest| latest.take());
        if let Some(update) = latest {
            self.progress = Some((update.phase, update.completed, update.total));
            if let Some(frame) = update.preview {
                let size = [frame.width as usize, frame.height as usize];
                let image = egui::ColorImage::from_rgb(size, &frame.pixels);
                if let Some(preview) = &mut self.preview {
                    preview.set(image, egui::TextureOptions::LINEAR);
                } else {
                    self.preview = Some(ctx.load_texture(
                        "video-import-preview",
                        image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
            }
        }

        let (stage, detail, fraction) = if let Some((phase, completed, total)) = self.progress {
            let (stage, unit) = match phase {
                subtitle_video::ProgressPhase::AnalyzingShots => {
                    ("Analyzing shot changes", "frames analyzed")
                }
                subtitle_video::ProgressPhase::RefiningCuts => {
                    ("Refining shot cuts", "cut samples analyzed")
                }
                subtitle_video::ProgressPhase::ExtractingStills => {
                    ("Saving shot screenshots", "screenshots saved")
                }
            };
            (
                stage,
                format!("{completed} of {total} {unit}"),
                (total > 0).then(|| completed as f32 / total as f32),
            )
        } else {
            ("Reading video and subtitles…", String::new(), None)
        };
        let cancelling = self.cancelled.load(Ordering::Relaxed);
        let progress = ShotProgress {
            title: "Loading Video + Subtitles",
            filename: &self.filename,
            stage: if cancelling {
                "Cancelling import…"
            } else {
                stage
            },
            detail: &detail,
            fraction,
            preview: self.preview.as_ref(),
            started: self.started,
            cancel_label: "Cancel import",
            cancelling,
            can_run_in_background: false,
        };
        if let Some(ProgressAction::Cancel) =
            progress.show(ctx, egui::Id::NULL.with("subtitle-video-load"))
        {
            self.cancelled.store(true, Ordering::Relaxed);
            ctx.request_repaint();
        }
    }
}

impl Drop for ActiveSubtitleVideoLoad {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

struct SubtitleVideoCueEdit {
    cue: scrupulous_switcher::srt::SubtitleCue,
    thumbnail: PathBuf,
    action_before: String,
    action_between: String,
    possible_character_names: Vec<String>,
    possible_speaker: Option<String>,
    speaker_dialogue: Option<String>,
}

struct PossibleSubtitleCharacter {
    name: String,
    cue_indices: Vec<usize>,
    speaker_cue_indices: Vec<usize>,
}

struct SubtitleVideoReview {
    title: String,
    video_path: PathBuf,
    subtitle_path: PathBuf,
    media_dir: PathBuf,
    media_project_root: Option<PathBuf>,
    cues: Vec<SubtitleVideoCueEdit>,
    textures: Vec<Option<egui::TextureHandle>>,
    sync_confirmed: bool,
    saved: bool,
    error: Option<String>,
    action_generation: video_action::ActionGeneration,
    action_model: video_action::ModelVariant,
    confirm_clear_actions: bool,
    possible_characters: Vec<PossibleSubtitleCharacter>,
}

fn normalized_character_name(name: &str) -> String {
    name.split(|character: char| !character.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join(" ")
}

fn strip_subtitle_markup(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    let mut in_tag = false;
    for character in text.chars() {
        match character {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => plain.push(character),
            _ => {}
        }
    }
    plain
}

fn is_possible_character_word(word: &str) -> bool {
    scrupulous_studio_ui::known_character_name(word).is_some()
}

fn subtitle_speaker_label(text: &str) -> Option<(String, String)> {
    let plain = strip_subtitle_markup(text);
    let mut lines = plain.lines();
    let first_line = lines.next()?.trim();
    let (speaker, first_dialogue) = first_line.split_once(':')?;
    let speaker = speaker
        .trim()
        .trim_start_matches(['-', '–', '—'])
        .trim()
        .trim_matches(['[', ']', '(', ')']);
    let parts = speaker
        .split_whitespace()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>();
    if parts.is_empty() || parts.len() > 3 || speaker.chars().count() > 48 {
        return None;
    }
    if !parts.iter().all(|part| is_possible_character_word(part)) {
        return None;
    }
    let name = parts
        .iter()
        .map(|part| {
            scrupulous_studio_ui::known_character_name(part)
                .unwrap_or(part)
                .to_owned()
        })
        .collect::<Vec<_>>()
        .join(" ");
    let mut dialogue_lines = Vec::with_capacity(1 + lines.size_hint().0);
    if !first_dialogue.trim().is_empty() {
        dialogue_lines.push(first_dialogue.trim().to_owned());
    }
    dialogue_lines.extend(
        lines
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_owned),
    );
    Some((name, dialogue_lines.join("\n")))
}

fn refresh_possible_subtitle_characters(review: &mut SubtitleVideoReview) {
    let mut by_name = std::collections::HashMap::<String, PossibleSubtitleCharacter>::new();
    for (cue_index, cue) in review.cues.iter_mut().enumerate() {
        cue.possible_character_names.clear();
        cue.possible_speaker = None;
        cue.speaker_dialogue = None;
        let plain = strip_subtitle_markup(&cue.cue.text);
        if let Some((speaker, dialogue)) = subtitle_speaker_label(&cue.cue.text) {
            cue.possible_speaker = Some(speaker.clone());
            cue.speaker_dialogue = Some(dialogue);
            cue.possible_character_names.push(speaker);
        }
        let mut word = String::new();
        let mut at_sentence_start = true;
        for character in plain.chars().chain(std::iter::once(' ')) {
            if character.is_alphanumeric() {
                word.push(character);
                continue;
            }

            if !word.is_empty() {
                // Sentence-initial capitalization is not enough to suggest a character:
                // the name database also contains words such as "May" and "Will".
                let capitalized = word.chars().next().is_some_and(char::is_uppercase);
                if !at_sentence_start && capitalized && word.chars().count() > 1 {
                    if let Some(name) = scrupulous_studio_ui::known_character_name(&word) {
                        if !cue
                            .possible_character_names
                            .iter()
                            .any(|existing| existing.eq_ignore_ascii_case(name))
                        {
                            cue.possible_character_names.push(name.to_owned());
                        }
                    }
                }
                word.clear();
                at_sentence_start = false;
            }

            if matches!(character, '.' | '!' | '?' | ':') {
                at_sentence_start = true;
            }
        }
        for name in &cue.possible_character_names {
            let key = normalized_character_name(name);
            let possible = by_name
                .entry(key)
                .or_insert_with(|| PossibleSubtitleCharacter {
                    name: name.clone(),
                    cue_indices: Vec::new(),
                    speaker_cue_indices: Vec::new(),
                });
            possible.cue_indices.push(cue_index);
            if cue
                .possible_speaker
                .as_deref()
                .is_some_and(|speaker| speaker.eq_ignore_ascii_case(name))
            {
                possible.speaker_cue_indices.push(cue_index);
            }
        }
    }
    review.possible_characters = by_name.into_values().collect();
    review
        .possible_characters
        .sort_by_key(|character| character.name.to_lowercase());
}

impl SubtitleVideoReview {
    fn action_fields_id(&self) -> egui::Id {
        egui::Id::unique((
            "subtitle-video-action-fields",
            &self.video_path,
            &self.subtitle_path,
        ))
    }

    fn clear_action_blocks(&mut self, ctx: &egui::Context) {
        self.action_generation = video_action::ActionGeneration::default();
        let fields_id = self.action_fields_id();
        ctx.data_mut(|data| {
            for (index, cue) in self.cues.iter_mut().enumerate() {
                cue.action_before.clear();
                cue.action_between.clear();
                data.remove::<egui::text_edit::TextEditState>(fields_id.with((index, "before")));
                data.remove::<egui::text_edit::TextEditState>(fields_id.with((index, "between")));
            }
        });
        self.saved = false;
    }

    fn show_clear_action_blocks_confirmation(&mut self, ctx: &egui::Context) -> bool {
        let modal_id = egui::Id::unique("clear-subtitle-video-action-blocks");
        let modal = egui::Modal::new(modal_id).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.heading("Permanently delete all Action blocks?");
            ui.label(
                "This clears all drafted and handwritten Action text before and between dialogue \
                 cues in this review.",
            );
            if self.action_generation.is_running() {
                ui.label("Action drafting will stop.");
            }
            ui.label("Save Project to keep the change.");
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let cancel = ui.button("Cancel").clicked();
                let delete = ui
                    .button(
                        egui::RichText::new("Delete All Action Blocks")
                            .color(ui.visuals().error_fg_color),
                    )
                    .clicked();
                delete.then_some(true).or(cancel.then_some(false))
            })
            .inner
        });
        let choice = modal
            .inner
            .or_else(|| modal.should_close().then_some(false));
        if let Some(confirmed) = choice {
            self.confirm_clear_actions = false;
            if confirmed {
                self.clear_action_blocks(ctx);
            }
            ctx.request_repaint();
        }
        choice == Some(true)
    }
}

fn is_primary_video_cue(cues: &[SubtitleVideoCueEdit], index: usize) -> bool {
    index == 0 || cues[index - 1].thumbnail != cues[index].thumbnail
}

fn draftable_video_cues(
    cues: &[SubtitleVideoCueEdit],
) -> impl Iterator<Item = (usize, &SubtitleVideoCueEdit)> {
    cues.iter().enumerate().filter(|(index, cue)| {
        cue.action_before.trim().is_empty() && is_primary_video_cue(cues, *index)
    })
}

fn format_subtitle_time(milliseconds: u64) -> String {
    let seconds = milliseconds / 1000;
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        seconds / 3600,
        (seconds / 60) % 60,
        seconds % 60,
        milliseconds % 1000
    )
}

/// Desktop Video Review state, including the media import and local drafting workers.
pub struct VideoReview {
    load: Option<ActiveSubtitleVideoLoad>,
    review: Option<SubtitleVideoReview>,
    error: Option<String>,
    active: bool,
    model_root: PathBuf,
}

impl VideoReview {
    pub fn new(model_root: PathBuf) -> Self {
        Self {
            load: None,
            review: None,
            error: None,
            active: false,
            model_root,
        }
    }

    pub fn enter(&mut self) {
        self.active = true;
    }

    pub fn leave(&mut self) {
        self.active = false;
    }

    pub fn has_open_project_or_import(&self) -> bool {
        self.load.is_some() || self.review.is_some()
    }

    pub fn unsaved(&self) -> bool {
        self.review.as_ref().is_some_and(|review| !review.saved)
    }

    pub fn window_title(&self) -> Option<String> {
        self.active.then(|| {
            self.review.as_ref().map_or_else(
                || "Video + Subtitles — Scrupulous".to_owned(),
                |review| format!("{} — Video + Subtitles — Scrupulous", review.title),
            )
        })
    }

    pub fn workspace_filename(&self) -> Option<String> {
        self.review.as_ref().map(|review| {
            let title = review
                .title
                .chars()
                .map(|character| {
                    if matches!(
                        character,
                        '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'
                    ) {
                        '_'
                    } else {
                        character
                    }
                })
                .take(100)
                .collect::<String>();
            let title = title.trim();
            if title.is_empty() {
                "Video Review.scrupulous-project".into()
            } else {
                format!("{title}.scrupulous-project")
            }
        })
    }

    pub fn save_workspace_media(&self, workspace_path: &Path) -> Result<Option<PathBuf>, String> {
        self.review
            .as_ref()
            .map(|review| save_subtitle_video_review(workspace_path, review, self.active))
            .transpose()
    }

    pub fn workspace_media_saved(&mut self, media_dir: PathBuf) {
        if let Some(review) = &mut self.review {
            update_saved_video_review_paths(review, media_dir);
        }
    }

    pub fn load_workspace_media(&mut self, workspace_path: &Path) -> Result<(), String> {
        self.review = None;
        self.active = false;
        if let Some((mut review, review_mode)) = load_subtitle_video_review(workspace_path)? {
            refresh_possible_subtitle_characters(&mut review);
            self.review = Some(review);
            self.active = review_mode;
        }
        Ok(())
    }

    pub fn poll_drafting(&mut self, ctx: &egui::Context) {
        if let Some(review) = &mut self.review {
            review.action_generation.poll(|index, text| {
                let cue = &mut review.cues[index];
                if !cue.action_before.trim().is_empty() {
                    return false;
                }
                cue.action_before = text;
                review.saved = false;
                true
            });
            if review.action_generation.is_running() {
                ctx.request_repaint_after(Duration::from_millis(150));
            }
        }
    }

    pub fn show_if_active(&mut self, app: &mut ScriptApp, ui: &mut egui::Ui) -> bool {
        if !self.active {
            return false;
        }
        self.show_subtitle_video_mode(app, ui);
        true
    }

    pub fn show_resume_button(&mut self, ctx: &egui::Context) {
        if self.review.is_some() {
            egui::Area::new(egui::Id::NULL.with("resume-video-review"))
                .anchor(egui::Align2::RIGHT_TOP, egui::vec2(-14.0, 44.0))
                .show(ctx, |ui| {
                    if ui.button("Video + Subtitles").clicked() {
                        self.enter();
                    }
                });
        }
    }

    pub fn show_dialogs(&mut self, app: &mut ScriptApp, ctx: &egui::Context) {
        self.show_subtitle_video_load(app, ctx);
        self.show_subtitle_video_error(app, ctx);
        if self.active
            && app.close_dialog.is_none()
            && let Some(review) = &mut self.review
        {
            review
                .action_generation
                .show_window(ctx, &review.title, |index| {
                    review.cues.get(index).map(|edit| edit.thumbnail.as_path())
                });
        }
    }

    fn open_subtitle_video_media_project(&mut self, app: &mut ScriptApp) {
        if self.load.is_some() {
            return;
        }
        if self.unsaved() {
            app.error =
                Some("Save or close the current video project before opening another.".into());
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .set_title("Open Video + Subtitles Project")
            .pick_folder()
        else {
            return;
        };
        match load_subtitle_video_media_project(&path) {
            Ok(mut review) => {
                refresh_possible_subtitle_characters(&mut review);
                app.error = None;
                app.status = format!("Opened video project {}", path.display());
                self.review = Some(review);
                self.active = true;
            }
            Err(error) => {
                app.error = Some(error.clone());
                self.error = Some(error);
            }
        }
    }

    fn save_subtitle_video_media_project(&mut self, app: &mut ScriptApp) {
        let Some(review) = self.review.as_ref() else {
            return;
        };
        let project_root = video_media_project_root(review);
        let review_dir = project_root.join("subtitle-review");
        match save_subtitle_video_review_to_dir(&review_dir, review, true) {
            Ok(media_dir) => {
                if let Some(review) = &mut self.review {
                    review.media_project_root = Some(project_root.clone());
                    update_saved_video_review_paths(review, media_dir);
                }
                app.error = None;
                app.status = format!("Saved video project {}", project_root.display());
            }
            Err(error) => app.error = Some(error),
        }
    }

    fn close_subtitle_video_media_project(&mut self, app: &mut ScriptApp) {
        if self.unsaved() {
            app.error = Some("Save the video project before closing it.".into());
            return;
        }
        self.review = None;
        app.error = None;
        app.status = "Closed video project".into();
    }

    fn choose_subtitle_video(&mut self, app: &mut ScriptApp, ctx: &egui::Context) {
        if self.has_open_project_or_import() {
            let error = "A video subtitle import is already open.".to_owned();
            app.error = Some(error.clone());
            self.error = Some(error);
            return;
        }
        self.error = None;
        app.error = None;
        let Some(video_path) = rfd::FileDialog::new()
            .set_title("Select MP4 or MKV Video")
            .add_filter("MP4 and MKV Video", &["mp4", "mkv"])
            .pick_file()
        else {
            return;
        };
        let subtitle_path = if let Some(paired_subtitle) = find_paired_subtitle(&video_path) {
            Some(paired_subtitle)
        } else {
            rfd::FileDialog::new()
                .set_title("Select the matching Timed Text Subtitle File")
                .set_directory(
                    video_path
                        .parent()
                        .unwrap_or_else(|| std::path::Path::new(".")),
                )
                .add_filter(
                    "Timed Text Subtitles",
                    scrupulous_switcher::subtitle::SUPPORTED_TEXT_EXTENSIONS,
                )
                .pick_file()
        };
        let Some(subtitle_path) = subtitle_path else {
            app.status = "Video subtitle import cancelled: no subtitle file was selected.".into();
            return;
        };
        let video_title = video_path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default();
        let subtitle_title = subtitle_path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default();
        if video_title.is_empty()
            || subtitle_title.is_empty()
            || !video_title.eq_ignore_ascii_case(subtitle_title)
        {
            let error = format!(
                "The video and subtitle file titles must match. Selected “{video_title}” and “{subtitle_title}”."
            );
            app.error = Some(error.clone());
            self.error = Some(error);
            return;
        }

        let filename = video_path
            .file_name()
            .unwrap_or(video_path.as_os_str())
            .to_string_lossy()
            .into_owned();
        let (sender, receiver) = mpsc::channel();
        let latest = Arc::new(Mutex::new(None));
        let worker_latest = Arc::clone(&latest);
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        let worker_ctx = ctx.clone();
        let worker = std::thread::Builder::new()
            .name("scrupulous-studio-video-subtitle-import".into())
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    subtitle_video::extract_for_review(
                        video_path,
                        subtitle_path,
                        &worker_latest,
                        worker_cancelled,
                    )
                }))
                .unwrap_or_else(|panic| {
                    let detail = panic
                        .downcast_ref::<String>()
                        .map(String::as_str)
                        .or_else(|| panic.downcast_ref::<&str>().copied())
                        .unwrap_or("non-string panic payload");
                    Err(format!(
                        "The built-in Rust video decoder stopped unexpectedly: {detail}"
                    ))
                });
                let _ = sender.send(result);
                worker_ctx.request_repaint();
            });
        if let Err(error) = worker {
            let error = format!("Could not start video import: {error}");
            app.error = Some(error.clone());
            self.error = Some(error);
            return;
        }
        app.error = None;
        app.status = "Analyzing video shots and subtitle timing…".into();
        self.load = Some(ActiveSubtitleVideoLoad {
            receiver,
            latest,
            progress: None,
            preview: None,
            filename,
            started: Instant::now(),
            cancelled,
        });
        ctx.request_repaint();
    }

    fn show_subtitle_video_load(&mut self, app: &mut ScriptApp, ctx: &egui::Context) {
        let Some(mut active) = self.load.take() else {
            return;
        };
        let result = match active.receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => {
                if app.close_dialog.is_none() {
                    active.show(ctx);
                }
                ctx.request_repaint_after(Duration::from_millis(100));
                self.load = Some(active);
                return;
            }
            Err(TryRecvError::Disconnected) => {
                Err("Video import ended before it could finish.".into())
            }
        };
        if active.cancelled.load(Ordering::Relaxed) {
            app.status = "Video import cancelled".into();
            ctx.request_repaint();
            return;
        }
        match result {
            Ok(extracted) => {
                let count = extracted.cues.len();
                let mut review = SubtitleVideoReview {
                    title: extracted.title,
                    video_path: extracted.video_path,
                    subtitle_path: extracted.subtitle_path,
                    media_project_root: extracted.media_dir.parent().map(Path::to_path_buf),
                    media_dir: extracted.media_dir,
                    cues: extracted
                        .cues
                        .into_iter()
                        .zip(extracted.thumbnails)
                        .map(|(cue, thumbnail)| SubtitleVideoCueEdit {
                            cue,
                            thumbnail,
                            action_before: String::new(),
                            action_between: String::new(),
                            possible_character_names: Vec::new(),
                            possible_speaker: None,
                            speaker_dialogue: None,
                        })
                        .collect(),
                    textures: (0..count).map(|_| None).collect(),
                    sync_confirmed: false,
                    saved: false,
                    error: None,
                    action_generation: video_action::ActionGeneration::default(),
                    action_model: video_action::ModelVariant::default(),
                    confirm_clear_actions: false,
                    possible_characters: Vec::new(),
                };
                refresh_possible_subtitle_characters(&mut review);
                self.review = Some(review);
                self.active = true;
                app.status = "Video and subtitles loaded".into();
            }
            Err(error) if error == "Video import cancelled." => {
                app.status = "Video import cancelled".into();
            }
            Err(error) => {
                app.status = "Video import failed".into();
                app.error = Some(error.clone());
                self.error = Some(error);
            }
        }
        ctx.request_repaint();
    }

    fn show_subtitle_video_error(&mut self, app: &mut ScriptApp, ctx: &egui::Context) {
        let Some(error) = self.error.clone() else {
            return;
        };
        let mut open = true;
        let mut close = false;
        egui::Window::new("Video + Subtitles Error")
            .id(egui::Id::NULL.with("subtitle-video-error"))
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.label("The video + subtitles project could not be opened:");
                ui.add_space(6.0);
                ui.colored_label(egui::Color32::from_rgb(210, 70, 70), &error);
                ui.separator();
                close = ui.button("Close").clicked();
            });
        if close || !open {
            self.error = None;
            if app.error.as_deref() == Some(error.as_str()) {
                app.error = None;
            }
            ctx.request_repaint();
        }
    }

    fn show_subtitle_video_mode(&mut self, app: &mut ScriptApp, ui: &mut egui::Ui) {
        let state =
            self.review
                .as_ref()
                .map_or_else(SubtitleVideoToolbarState::default, |review| {
                    SubtitleVideoToolbarState {
                        project_open: true,
                        project_saved: review.saved,
                        can_create_screenplay: review.sync_confirmed
                            && review.error.is_none()
                            && !review.action_generation.is_running(),
                    }
                });
        let toolbar_action = app.subtitle_video_mode_toolbar(ui, state);
        let frame = egui::Frame::central_panel(ui.style()).fill(ui.visuals().extreme_bg_color);
        egui::CentralPanel::default().frame(frame).show(ui, |ui| {
            if self.review.is_some() {
                self.show_subtitle_video_review(app, ui);
            } else {
                self.show_subtitle_video_mode_home(app, ui);
            }
        });
        app.show_close_dialog(ui);
        let Some(toolbar_action) = toolbar_action else {
            return;
        };
        ui.request_repaint();
        match toolbar_action {
            SubtitleVideoToolbarAction::Workspace => self.active = false,
            SubtitleVideoToolbarAction::OpenProject => {
                self.open_subtitle_video_media_project(app);
            }
            SubtitleVideoToolbarAction::ImportVideo => {
                self.choose_subtitle_video(app, ui.ctx());
            }
            SubtitleVideoToolbarAction::SaveProject => {
                self.save_subtitle_video_media_project(app);
            }
            SubtitleVideoToolbarAction::CreateScreenplay => {
                if let Some(review) = self.review.take() {
                    if review.sync_confirmed
                        && review.error.is_none()
                        && !review.action_generation.is_running()
                    {
                        self.active = false;
                        Self::import_subtitle_video(app, &review);
                    }
                    self.review = Some(review);
                }
            }
            SubtitleVideoToolbarAction::CloseProject => {
                self.close_subtitle_video_media_project(app);
            }
        }
    }

    fn show_subtitle_video_mode_home(&self, app: &ScriptApp, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(48.0);
            ui.heading("Video + Subtitles");
            ui.label("Open a saved .scrupulous-media project or import a video with its matching timed-text subtitle file.");
            ui.add_space(12.0);
            ui.small("Use the toolbar to open a media project or import matching video and subtitle files.");
            if let Some(error) = &app.error {
                ui.add_space(12.0);
                ui.colored_label(egui::Color32::from_rgb(210, 70, 70), error);
            }
        });
    }

    fn show_subtitle_video_review(&mut self, app: &mut ScriptApp, ui: &mut egui::Ui) {
        let Some(review) = self.review.as_mut() else {
            return;
        };
        let mut review_changed = false;
        let mut draft_missing = false;
        let mut draft_cue = None;
        let drafting = review.action_generation.is_running();
        let action_fields_id = review.action_fields_id();
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.heading(&review.title);
                ui.label(if review.saved { "Saved" } else { "Unsaved" });
            });
            ui.separator();
            if let Some(error) = &app.error {
                ui.colored_label(egui::Color32::from_rgb(210, 70, 70), error);
            }
            if !app.status.is_empty() {
                ui.small(&app.status);
            }
            ui.label(format!("Video: {}", review.video_path.display()));
            ui.label(format!("Subtitles: {}", review.subtitle_path.display()));
            let distinct_shot_images = review
                .cues
                .iter()
                .map(|cue| cue.thumbnail.as_path())
                .collect::<std::collections::HashSet<_>>()
                .len();
            ui.label(format!(
                "{distinct_shot_images} representative stills across {} dialogue cues. Each still appears once per detected shot.",
                review.cues.len()
            ));
            ui.label("Possible character names matched against the Names Database and the open screenplay’s character list:");
            if review.possible_characters.is_empty() {
                ui.small("No possible character names detected in the subtitle text.");
            } else {
                ui.horizontal_wrapped(|ui| {
                    for character in &review.possible_characters {
                        let speaker_count = character.speaker_cue_indices.len();
                        let label = if speaker_count > 0 {
                            format!("{} · {} cues · {} speaker labels", character.name, character.cue_indices.len(), speaker_count)
                        } else {
                            format!("{} · {} cues", character.name, character.cue_indices.len())
                        };
                        ui.label(label).on_hover_text(format!(
                            "Matched in subtitle cues {}",
                            character.cue_indices.iter().map(|index| (index + 1).to_string()).collect::<Vec<_>>().join(", ")
                        ));
                    }
                });
            }
            ui.horizontal_wrapped(|ui| {
                ui.label("Drafting model:");
                ui.add_enabled_ui(!drafting, |ui| {
                    egui::ComboBox::from_id_salt("video-action-model")
                        .selected_text(review.action_model.selector_label())
                        .show_ui(ui, |ui| {
                            for variant in video_action::ModelVariant::ALL {
                                if ui
                                    .selectable_value(
                                        &mut review.action_model,
                                        variant,
                                        variant.selector_label(),
                                    )
                                    .changed()
                                {
                                    review_changed = true;
                                }
                            }
                        });
                });
                if !drafting {
                    let has_blank_primary = draftable_video_cues(&review.cues).next().is_some();
                    draft_missing = ui
                        .add_enabled(has_blank_primary, egui::Button::new("Draft Missing Actions"))
                        .on_hover_text("Fill blank Action fields from each shot’s representative still.")
                        .clicked();
                }
                let has_action = review.cues.iter().any(|cue| {
                    !cue.action_before.is_empty() || !cue.action_between.is_empty()
                });
                if ui
                    .add_enabled(has_action, egui::Button::new("Clear All Action Blocks"))
                    .clicked()
                {
                    review.confirm_clear_actions = true;
                }
                let selected_model_dir = review.action_model.cache_dir(&self.model_root);
                let model_downloaded =
                    video_action::model_downloaded(&selected_model_dir, review.action_model);
                if model_downloaded {
                    if ui
                        .button("Open Model Folder")
                        .on_hover_text(selected_model_dir.display().to_string())
                        .clicked()
                        && let Err(error) = model_download::open_model_folder(&selected_model_dir)
                    {
                        app.error = Some(error);
                        ui.request_repaint();
                    }
                } else if !drafting {
                    ui.small(video_action::FIRST_USE);
                }
            });
            review.action_generation.show_progress(ui);
            ui.small(format!(
                "Project screenshots are stored in {}",
                review.media_dir.display()
            ));
            if let Some(error) = &review.error {
                ui.colored_label(egui::Color32::from_rgb(210, 70, 70), error);
            }
            if ui.checkbox(
                &mut review.sync_confirmed,
                "I reviewed the screenshots and confirmed the subtitles are in sync with the video.",
            ).changed() {
                review_changed = true;
            }
            ui.separator();
            let cue_count = review.cues.len();
            egui::ScrollArea::vertical()
                .id_salt("subtitle-video-cues")
                .auto_shrink([false, false])
                .show_rows(ui, 285.0, cue_count, |ui, rows| {
                        let visible_rows = rows.clone();
                        for (index, texture) in review.textures.iter_mut().enumerate() {
                            if !visible_rows.contains(&index) {
                                *texture = None;
                            }
                        }
                        for cue_index in rows {
                            ui.push_id(("subtitle-video-cue", cue_index), |ui| {
                                let thumbnail_path = review.cues[cue_index].thumbnail.clone();
                                let show_thumbnail = is_primary_video_cue(&review.cues, cue_index);
                                let texture_missing = show_thumbnail
                                    && review
                                        .textures
                                        .get(cue_index)
                                        .is_some_and(Option::is_none);
                                if texture_missing {
                                    match load_still_texture(
                                        ui.ctx(),
                                        format!("subtitle-video-frame-{cue_index}"),
                                        &thumbnail_path,
                                    ) {
                                        Ok(texture) => {
                                            if let Some(slot) = review.textures.get_mut(cue_index) {
                                                *slot = Some(texture);
                                            }
                                        }
                                        Err(error) if review.error.is_none() => {
                                            review.error = Some(format!(
                                                "Could not open screenshot {}: {error}",
                                                thumbnail_path.display()
                                            ));
                                            ui.request_repaint();
                                        }
                                        Err(_) => {}
                                    }
                                }
                                let frame_available = show_thumbnail
                                    && review
                                        .textures
                                        .get(cue_index)
                                        .is_some_and(Option::is_some);
                                let edit = &mut review.cues[cue_index];
                                ui.horizontal_top(|ui| {
                                    if show_thumbnail {
                                        if let Some(Some(texture)) =
                                            review.textures.get(cue_index)
                                        {
                                            let texture_size = texture.resolution_vec2();
                                            let scale = (320.0 / texture_size.x)
                                                .min(180.0 / texture_size.y)
                                                .min(1.0);
                                            ui.image((texture.id(), texture_size * scale));
                                        } else {
                                            ui.allocate_ui(egui::vec2(320.0, 180.0), |ui| {
                                                ui.centered_and_justified(|ui| {
                                                    ui.label("Screenshot unavailable");
                                                });
                                            });
                                        }
                                    }
                                    ui.vertical(|ui| {
                                        ui.label(format!(
                                            "Cue {} · {}–{}",
                                            cue_index + 1,
                                            format_subtitle_time(edit.cue.start_ms),
                                            format_subtitle_time(edit.cue.end_ms)
                                        ));
                                        ui.label(&edit.cue.text);
                                        if let Some(speaker) = &edit.possible_speaker {
                                            ui.small(format!("Possible speaker: {speaker}"));
                                        } else if !edit.possible_character_names.is_empty() {
                                            ui.small(format!(
                                                "Possible names: {}",
                                                edit.possible_character_names.join(", ")
                                            ));
                                        }
                                        ui.add_space(6.0);
                                        ui.add_enabled_ui(frame_available, |ui| {
                                            ui.horizontal(|ui| {
                                                ui.label("Action for this cue");
                                                if show_thumbnail
                                                    && ui.add_enabled(
                                                        !drafting && edit.action_before.trim().is_empty(),
                                                        egui::Button::new("Draft Action"),
                                                    ).on_hover_text(video_action::FIRST_USE).clicked()
                                                {
                                                    draft_cue = Some(cue_index);
                                                }
                                            });
                                            let before_response = ui.add_sized(
                                                [ui.available_width(), 70.0],
                                                egui::TextEdit::multiline(&mut edit.action_before)
                                                    .id(action_fields_id.with((cue_index, "before")))
                                                    .desired_rows(3)
                                                    .hint_text("Describe what is happening before the dialogue."),
                                            );
                                            if before_response.changed() {
                                                review_changed = true;
                                            }
                                            if cue_index + 1 < cue_count {
                                                ui.label("Action between this cue and the next");
                                                let between_response = ui.add_sized(
                                                    [ui.available_width(), 70.0],
                                                    egui::TextEdit::multiline(&mut edit.action_between)
                                                        .id(action_fields_id.with((cue_index, "between")))
                                                        .desired_rows(3)
                                                        .hint_text("Describe what happens after this cue."),
                                                );
                                                if between_response.changed() {
                                                    review_changed = true;
                                                }
                                            }
                                        });
                                    });
                                });
                                ui.separator();
                            });
                        }
                });
        });
        if review_changed {
            review.saved = false;
            ui.request_repaint();
        }
        if review.confirm_clear_actions {
            if review.show_clear_action_blocks_confirmation(ui.ctx()) {
                app.status = "Cleared all Action blocks. Save Project to keep the change.".into();
            }
            return;
        }
        if draft_missing || draft_cue.is_some() {
            let targets = draftable_video_cues(&review.cues)
                .filter(|(index, _)| draft_missing || draft_cue == Some(*index))
                .map(|(cue_index, cue)| video_action::Target {
                    cue_index,
                    frame: cue.thumbnail.clone(),
                })
                .collect();
            let selected_model = review.action_model;
            let model_dir = selected_model.cache_dir(&self.model_root);
            review
                .action_generation
                .start(ui.ctx(), model_dir, selected_model, targets);
        }
    }

    fn import_subtitle_video(app: &mut ScriptApp, review: &SubtitleVideoReview) {
        let mut document = scrupulous_studio_doc::Document::default();
        document.paragraphs.clear();
        document.title_page.title = review.title.clone();
        let cue_count = review.cues.len();
        for (index, edit) in review.cues.iter().enumerate() {
            let before = edit.action_before.trim();
            if !before.is_empty() {
                match document.allocate_id() {
                    Ok(id) => document
                        .paragraphs
                        .push(scrupulous_studio_doc::Paragraph::new(
                            id,
                            scrupulous_studio_doc::Element::Action,
                            before,
                        )),
                    Err(error) => {
                        app.error = Some(error.to_string());
                        return;
                    }
                }
            }
            if let Some(speaker) = edit.possible_speaker.as_deref() {
                match document.allocate_id() {
                    Ok(id) => document
                        .paragraphs
                        .push(scrupulous_studio_doc::Paragraph::new(
                            id,
                            scrupulous_studio_doc::Element::Character,
                            speaker.to_uppercase(),
                        )),
                    Err(error) => {
                        app.error = Some(error.to_string());
                        return;
                    }
                }
            }
            let dialogue_id = match document.allocate_id() {
                Ok(id) => id,
                Err(error) => {
                    app.error = Some(error.to_string());
                    return;
                }
            };
            document
                .paragraphs
                .push(scrupulous_studio_doc::Paragraph::new(
                    dialogue_id,
                    scrupulous_studio_doc::Element::Dialogue,
                    edit.speaker_dialogue
                        .as_ref()
                        .filter(|_| edit.possible_speaker.is_some())
                        .unwrap_or(&edit.cue.text)
                        .clone(),
                ));
            let between = if index + 1 < cue_count {
                edit.action_between.trim()
            } else {
                ""
            };
            if !between.is_empty() {
                match document.allocate_id() {
                    Ok(id) => document
                        .paragraphs
                        .push(scrupulous_studio_doc::Paragraph::new(
                            id,
                            scrupulous_studio_doc::Element::Action,
                            between,
                        )),
                    Err(error) => {
                        app.error = Some(error.to_string());
                        return;
                    }
                }
            }
        }
        match Session::new(document) {
            Ok(session) => {
                if app.adopt_imported_session(session) {
                    app.status = format!(
                        "Imported {} dialogue cues with shot-based video review. Representative stills saved to {}",
                        review.cues.len(),
                        review.media_dir.display()
                    );
                }
            }
            Err(error) => app.error = Some(error.to_string()),
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::project::load_saved_subtitle_video_review_dir;
    use super::*;

    #[test]
    fn import_progress_displays_the_frame_and_waits_for_cancelled_worker() {
        let ctx = egui::Context::default();
        let mut app = ScriptApp::without_document();
        let mut workflow = VideoReview::new(PathBuf::new());
        let (sender, receiver) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        workflow.load = Some(ActiveSubtitleVideoLoad {
            receiver,
            latest: Arc::new(Mutex::new(Some(subtitle_video::LoadUpdate {
                phase: subtitle_video::ProgressPhase::AnalyzingShots,
                completed: 1,
                total: 2,
                preview: Some(subtitle_video::RgbFrame {
                    width: 1,
                    height: 1,
                    pixels: vec![255, 0, 0],
                }),
            }))),
            progress: None,
            preview: None,
            filename: "clip.mp4".into(),
            started: Instant::now(),
            cancelled: Arc::clone(&cancelled),
        });
        ctx.run_ui(egui::RawInput::default(), |_| {
            workflow.show_dialogs(&mut app, &ctx)
        })
        .textures_delta
        .clear();
        assert!(workflow.load.as_ref().unwrap().preview.is_some());

        let escape = egui::Event::Key {
            key: egui::Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        ctx.run_ui(
            egui::RawInput {
                events: vec![escape],
                ..Default::default()
            },
            |_| {
                workflow.show_dialogs(&mut app, &ctx);
            },
        )
        .textures_delta
        .clear();
        assert!(cancelled.load(Ordering::Relaxed));
        assert!(workflow.has_open_project_or_import());

        sender
            .send(Ok(subtitle_video::ExtractedSubtitleVideo {
                title: "clip".into(),
                video_path: "clip.mp4".into(),
                subtitle_path: "clip.srt".into(),
                cues: Vec::new(),
                thumbnails: Vec::new(),
                media_dir: PathBuf::new(),
            }))
            .unwrap();
        ctx.run_ui(egui::RawInput::default(), |_| {
            workflow.show_dialogs(&mut app, &ctx)
        })
        .textures_delta
        .clear();
        assert!(!workflow.has_open_project_or_import());
        assert_eq!(app.status, "Video import cancelled");
    }

    #[test]
    fn workspace_media_round_trips_a_legacy_review() {
        let folder = tempfile::tempdir().unwrap();
        let workspace = folder.path().join("Legacy.scrupulous-project");
        let media_dir = workspace.with_extension("scrupulous-project.media");
        let images = media_dir.join("images");
        std::fs::create_dir_all(&images).unwrap();
        std::fs::write(images.join("cue-000001.jpg"), b"legacy still").unwrap();
        std::fs::write(
            media_dir.join("review.json"),
            br#"{
                "version": 1,
                "title": "Legacy",
                "video_path": "legacy.mp4",
                "subtitle_path": "legacy.srt",
                "sync_confirmed": true,
                "cues": [{
                    "start_ms": 0,
                    "end_ms": 1000,
                    "text": "Dialogue",
                    "action_before": "A light flickers.",
                    "action_between": ""
                }]
            }"#,
        )
        .unwrap();

        let mut workflow = VideoReview::new(folder.path().join("models"));
        workflow.load_workspace_media(&workspace).unwrap();
        assert_eq!(workflow.window_title(), None);
        let review = workflow.review.as_ref().unwrap();
        assert_eq!(review.action_model, video_action::ModelVariant::Small);
        assert_eq!(review.cues[0].thumbnail, images.join("cue-000001.jpg"));

        workflow.enter();
        let saved_dir = workflow.save_workspace_media(&workspace).unwrap().unwrap();
        workflow.workspace_media_saved(saved_dir);
        workflow.load_workspace_media(&workspace).unwrap();
        assert_eq!(
            workflow.window_title().as_deref(),
            Some("Legacy — Video + Subtitles — Scrupulous")
        );
        assert!(!workflow.unsaved());
        let review = workflow.review.as_ref().unwrap();
        assert!(review.sync_confirmed);
        assert_eq!(review.cues[0].action_before, "A light flickers.");
        assert_eq!(review.cues[0].thumbnail, images.join("image-000001.jpg"));
        assert_eq!(
            std::fs::read(&review.cues[0].thumbnail).unwrap(),
            b"legacy still"
        );
    }

    #[test]
    fn video_action_candidates_are_blank_primary_cues() {
        let cues = [
            ("shot-1.jpg", " "),
            ("shot-1.jpg", ""),
            ("shot-2.jpg", "The door opens."),
            ("shot-2.jpg", ""),
            ("shot-3.jpg", ""),
        ]
        .map(|(thumbnail, action_before)| SubtitleVideoCueEdit {
            cue: scrupulous_switcher::srt::SubtitleCue {
                start_ms: 0,
                end_ms: 1_000,
                text: "Dialogue".into(),
            },
            thumbnail: thumbnail.into(),
            action_before: action_before.into(),
            action_between: String::new(),
            possible_character_names: Vec::new(),
            possible_speaker: None,
            speaker_dialogue: None,
        });
        let indices: Vec<_> = draftable_video_cues(&cues)
            .map(|(index, _)| index)
            .collect();
        assert_eq!(indices, [0, 4]);
    }

    #[test]
    fn video_review_clear_actions_discards_text_and_undo_history_after_confirmation() {
        let ctx = egui::Context::default();
        let media_dir = tempfile::tempdir().unwrap();
        let thumbnail = media_dir.path().join("shot.jpg");
        std::fs::write(&thumbnail, b"thumbnail fixture").unwrap();
        let mut review = SubtitleVideoReview {
            title: "Review".into(),
            video_path: "review.mp4".into(),
            subtitle_path: "review.srt".into(),
            media_dir: media_dir.path().to_path_buf(),
            media_project_root: None,
            cues: ["First line.", "Second line."]
                .into_iter()
                .enumerate()
                .map(|(index, text)| SubtitleVideoCueEdit {
                    cue: scrupulous_switcher::srt::SubtitleCue {
                        start_ms: index as u64 * 1_000,
                        end_ms: (index as u64 + 1) * 1_000,
                        text: text.into(),
                    },
                    thumbnail: thumbnail.clone(),
                    action_before: "A door swings open.".into(),
                    action_between: "A light goes out.".into(),
                    possible_character_names: Vec::new(),
                    possible_speaker: None,
                    speaker_dialogue: None,
                })
                .collect(),
            textures: vec![None, None],
            sync_confirmed: true,
            saved: true,
            error: None,
            action_generation: video_action::ActionGeneration::default(),
            action_model: video_action::ModelVariant::default(),
            confirm_clear_actions: true,
            possible_characters: Vec::new(),
        };
        save_subtitle_video_review_to_dir(media_dir.path(), &review, true).unwrap();
        let before_id = review.action_fields_id().with((0_usize, "before"));
        let between_id = review.action_fields_id().with((1_usize, "between"));
        egui::text_edit::TextEditState::default().store(&ctx, before_id);
        egui::text_edit::TextEditState::default().store(&ctx, between_id);

        let mut output = ctx.run_ui(egui::RawInput::default(), |_| {
            assert!(!review.show_clear_action_blocks_confirmation(&ctx));
        });
        output.textures_delta.clear();
        assert!(review.confirm_clear_actions);
        let mut output = ctx.run_ui(
            egui::RawInput {
                events: vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                ..Default::default()
            },
            |_| assert!(!review.show_clear_action_blocks_confirmation(&ctx)),
        );
        output.textures_delta.clear();
        assert!(!review.confirm_clear_actions);
        assert!(review.saved);
        assert_eq!(review.cues[0].action_before, "A door swings open.");
        assert_eq!(review.cues[1].action_between, "A light goes out.");
        assert!(egui::text_edit::TextEditState::load(&ctx, before_id).is_some());
        assert!(egui::text_edit::TextEditState::load(&ctx, between_id).is_some());

        review.confirm_clear_actions = true;
        let mut confirmed = false;
        {
            let mut frame = |events| {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        events,
                        ..Default::default()
                    },
                    |_| confirmed |= review.show_clear_action_blocks_confirmation(&ctx),
                );
                output.textures_delta.clear();
                output
            };
            let _ = frame(vec![]);
            let output = frame(vec![]);
            let pos = output
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == "Delete All Action Blocks" => {
                        Some(text.visual_bounding_rect().center())
                    }
                    _ => None,
                })
                .unwrap();
            for pressed in [true, false] {
                let _ = frame(vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: egui::PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]);
            }
        }
        assert!(confirmed);
        assert!(!review.confirm_clear_actions);
        assert!(!review.saved);
        assert!(egui::text_edit::TextEditState::load(&ctx, before_id).is_none());
        assert!(egui::text_edit::TextEditState::load(&ctx, between_id).is_none());
        save_subtitle_video_review_to_dir(media_dir.path(), &review, true).unwrap();
        let (saved, _) = load_saved_subtitle_video_review_dir(media_dir.path())
            .unwrap()
            .unwrap();
        assert!(saved.sync_confirmed);
        assert_eq!(saved.cues[0].cue.text, "First line.");
        assert_eq!(saved.cues[1].cue.text, "Second line.");
        assert!(
            saved
                .cues
                .iter()
                .all(|cue| { cue.action_before.is_empty() && cue.action_between.is_empty() })
        );
    }
}
