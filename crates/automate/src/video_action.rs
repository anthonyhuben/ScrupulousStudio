//! Background drafting for the representative stills in Video Review.
mod model;
mod worker;

use crate::video_progress::{ProgressAction, ShotProgress, load_still_texture};
pub use worker::run_if_requested;

use std::{
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    time::Instant,
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelVariant {
    #[default]
    Small,
    Medium,
    Large,
    Gemma3Q3,
}

impl ModelVariant {
    pub const ALL: [Self; 4] = [Self::Small, Self::Medium, Self::Large, Self::Gemma3Q3];

    pub fn parameter_label(self) -> &'static str {
        match self {
            Self::Small => "0.8B",
            Self::Medium => "2B",
            Self::Large => "4B",
            Self::Gemma3Q3 => "Gemma 3 4B",
        }
    }

    pub fn selector_label(self) -> &'static str {
        match self {
            Self::Small => "0.8B · 837 MB · Q6_K",
            Self::Medium => "2B · 1.64 GB · Q4_K_M",
            Self::Large => "4B · 1.86 GB · IQ2_XS",
            Self::Gemma3Q3 => "Gemma 3 4B Abliterated · 2.79 GB · Q3_K_S",
        }
    }

    pub fn cache_dir(self, model_root: &Path) -> PathBuf {
        match self {
            // Keep the original cache path so existing 0.8B downloads remain usable.
            Self::Small => model_root.to_path_buf(),
            Self::Medium => model_root.join("2b"),
            Self::Large => model_root.join("4b"),
            Self::Gemma3Q3 => model_root.join("gemma3-4b-abliterated-q3_k_s"),
        }
    }

    pub(crate) fn worker_arg(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
            Self::Gemma3Q3 => "gemma3_q3",
        }
    }

    pub(crate) fn from_worker_arg(value: &str) -> Option<Self> {
        match value {
            "small" => Some(Self::Small),
            "medium" => Some(Self::Medium),
            "large" => Some(Self::Large),
            "gemma3_q3" => Some(Self::Gemma3Q3),
            _ => None,
        }
    }
}

pub const FIRST_USE: &str =
    "The first draft downloads the selected vision model. Drafting runs on this device.";

pub fn model_downloaded(cache_dir: &Path, variant: ModelVariant) -> bool {
    model::is_downloaded(cache_dir, variant)
}

pub struct Target {
    pub cue_index: usize,
    pub frame: PathBuf,
}

enum Progress {
    Loading,
    Downloading(u64),
    Drafting { cue_index: usize, retrying: bool },
}

enum Message {
    Progress(Progress),
    Frame(usize, Result<String, String>),
    Finished(Result<(), String>),
}

struct Worker {
    receiver: Receiver<Message>,
    cancelled: Arc<AtomicBool>,
    variant: ModelVariant,
    total: usize,
    completed: usize,
    applied: usize,
    failed: usize,
    last_error: Option<String>,
    progress: Progress,
    started: Instant,
    phase_started: Instant,
    show_window: bool,
    preview: Option<(usize, Option<egui::TextureHandle>)>,
}

impl Worker {
    fn progress_details(&self) -> (&'static str, String, Option<f32>) {
        let drafted = self.completed as f32 / self.total as f32;
        match self.progress {
            Progress::Downloading(bytes) => {
                let total = model::total_bytes(self.variant);
                (
                    "Downloading vision model…",
                    format!(
                        "{} · {} / {} MB",
                        self.variant.parameter_label(),
                        bytes / 1_000_000,
                        total / 1_000_000
                    ),
                    (total > 0).then(|| (bytes as f32 / total as f32).min(1.0)),
                )
            }
            Progress::Loading => ("Loading vision model…", String::new(), None),
            Progress::Drafting {
                cue_index,
                retrying,
            } => {
                let stage = if retrying {
                    "Retrying on CPU…"
                } else {
                    "Analyzing shot screenshot…"
                };
                let current = (self.completed + 1).min(self.total);
                let seconds = self.phase_started.elapsed().as_secs();
                (
                    stage,
                    format!(
                        "Shot {current} of {} · Cue {} · {seconds}s",
                        self.total,
                        cue_index + 1
                    ),
                    Some(drafted),
                )
            }
        }
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub struct ActionGeneration {
    worker: Option<Worker>,
    status: Option<String>,
    error: Option<String>,
}

impl ActionGeneration {
    pub fn is_running(&self) -> bool {
        self.worker.is_some()
    }

    pub fn show_progress(&mut self, ui: &mut egui::Ui) {
        if let Some(worker) = &mut self.worker
            && !worker.show_window
        {
            let cancelling = worker.cancelled.load(Ordering::Relaxed);
            let (stage, detail, fraction) = worker.progress_details();
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::ProgressBar::new(fraction.unwrap_or(0.0))
                        .desired_width(250.0)
                        .text(if cancelling { "Cancelling…" } else { stage }),
                );
                if ui.button("Show progress").clicked() {
                    worker.show_window = true;
                }
                if ui
                    .add_enabled(!cancelling, egui::Button::new("Cancel"))
                    .clicked()
                {
                    worker.cancelled.store(true, Ordering::Relaxed);
                }
            });
            if !cancelling && !detail.is_empty() {
                ui.small(detail);
            }
        }
        if let Some(status) = &self.status {
            ui.small(status);
        }
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
    }

    pub fn show_window<'a>(
        &mut self,
        ctx: &egui::Context,
        title: &str,
        still_path: impl FnOnce(usize) -> Option<&'a Path>,
    ) {
        let Some(worker) = &mut self.worker else {
            return;
        };
        if !worker.show_window {
            return;
        }
        let preview = if let Progress::Drafting { cue_index, .. } = worker.progress {
            if worker
                .preview
                .as_ref()
                .is_none_or(|(index, _)| *index != cue_index)
            {
                let texture = still_path(cue_index)
                    .and_then(|path| load_still_texture(ctx, "video-drafting-preview", path).ok());
                worker.preview = Some((cue_index, texture));
            }
            worker
                .preview
                .as_ref()
                .and_then(|(_, texture)| texture.as_ref())
        } else {
            None
        };
        let (stage, detail, fraction) = worker.progress_details();
        let cancelling = worker.cancelled.load(Ordering::Relaxed);
        let progress = ShotProgress {
            title: "Drafting Actions from Shots",
            filename: title,
            stage: if cancelling {
                "Cancelling drafting…"
            } else {
                stage
            },
            detail: &detail,
            fraction,
            preview,
            started: worker.started,
            cancel_label: "Cancel drafting",
            cancelling,
            can_run_in_background: true,
        };
        match progress.show(ctx, egui::Id::NULL.with("video-action-progress")) {
            Some(ProgressAction::Cancel) => worker.cancelled.store(true, Ordering::Relaxed),
            Some(ProgressAction::RunInBackground) => {
                worker.show_window = false;
                worker.preview = None;
            }
            None => return,
        }
        ctx.request_repaint();
    }

    pub fn start(
        &mut self,
        ctx: &egui::Context,
        cache_dir: PathBuf,
        variant: ModelVariant,
        targets: Vec<Target>,
    ) {
        if self.is_running() || targets.is_empty() {
            return;
        }
        self.status = None;
        self.error = None;
        let total = targets.len();
        let (sender, receiver) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = Arc::clone(&cancelled);
        let ctx = ctx.clone();
        match std::thread::Builder::new()
            .name("scrupulous-studio-video-action".into())
            .spawn(move || {
                let notify = |message| {
                    let _ = sender.send(message);
                    ctx.request_repaint();
                };
                let result =
                    worker::draft(&cache_dir, variant, targets, &worker_cancelled, &notify);
                notify(Message::Finished(result));
            }) {
            Ok(_) => {
                let started = Instant::now();
                self.worker = Some(Worker {
                    receiver,
                    cancelled,
                    variant,
                    total,
                    completed: 0,
                    applied: 0,
                    failed: 0,
                    last_error: None,
                    progress: Progress::Loading,
                    started,
                    phase_started: started,
                    show_window: true,
                    preview: None,
                });
            }
            Err(error) => self.error = Some(format!("Could not start Action drafting. {error}")),
        }
    }

    pub fn poll(&mut self, mut apply: impl FnMut(usize, String) -> bool) {
        let Some(worker) = &mut self.worker else {
            return;
        };
        let result = loop {
            match worker.receiver.try_recv() {
                Ok(Message::Progress(progress)) => {
                    worker.progress = progress;
                    worker.phase_started = Instant::now();
                }
                Ok(Message::Frame(index, result)) => {
                    worker.completed += 1;
                    match result {
                        Ok(text) => worker.applied += usize::from(apply(index, text)),
                        Err(error) => {
                            worker.failed += 1;
                            worker.last_error = Some(format!("Cue {} · {error}", index + 1));
                        }
                    }
                }
                Ok(Message::Finished(result)) => break result,
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => {
                    break Err("The Action drafting worker stopped unexpectedly.".into());
                }
            }
        };
        let count = worker.applied;
        let drafted = if count == 1 {
            "Drafted 1 Action block.".into()
        } else {
            format!("Drafted {count} Action blocks.")
        };
        self.status = Some(if worker.cancelled.load(Ordering::Relaxed) {
            format!("Drafting cancelled. {drafted}")
        } else {
            drafted
        });
        self.error = result.err().or_else(|| {
            let detail = worker.last_error.take()?;
            Some(if worker.failed == 1 {
                detail
            } else {
                format!("{} frames could not be drafted. {detail}", worker.failed)
            })
        });
        self.worker = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drafting_preview_can_be_dismissed_while_the_worker_finishes() {
        let ctx = egui::Context::default();
        let folder = tempfile::tempdir().unwrap();
        let frame = folder.path().join("shot.jpg");
        image::RgbImage::from_pixel(32, 18, image::Rgb([255, 0, 0]))
            .save(&frame)
            .unwrap();
        let (sender, receiver) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let started = Instant::now();
        let mut generation = ActionGeneration {
            worker: Some(Worker {
                receiver,
                cancelled: Arc::clone(&cancelled),
                variant: ModelVariant::default(),
                total: 1,
                completed: 0,
                applied: 0,
                failed: 0,
                last_error: None,
                progress: Progress::Drafting {
                    cue_index: 2,
                    retrying: false,
                },
                started,
                phase_started: started,
                show_window: true,
                preview: None,
            }),
            ..Default::default()
        };

        ctx.run_ui(egui::RawInput::default(), |_| {
            generation.show_window(&ctx, "Clip", |index| {
                (index == 2).then_some(frame.as_path())
            });
        })
        .textures_delta
        .clear();
        assert!(matches!(
            generation.worker.as_ref().unwrap().preview,
            Some((2, Some(_)))
        ));

        ctx.run_ui(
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
            |_| generation.show_window(&ctx, "Clip", |_| Some(frame.as_path())),
        )
        .textures_delta
        .clear();
        assert!(!generation.worker.as_ref().unwrap().show_window);
        assert!(!cancelled.load(Ordering::Relaxed));

        sender
            .send(Message::Frame(2, Ok("A door opens.".into())))
            .unwrap();
        sender.send(Message::Finished(Ok(()))).unwrap();
        let mut draft = None;
        generation.poll(|index, text| {
            draft = Some((index, text));
            true
        });
        assert_eq!(draft, Some((2, "A door opens.".into())));
        assert!(!generation.is_running());
    }
}
