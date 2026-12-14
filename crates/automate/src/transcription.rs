//! Local subtitle transcription using downloadable Parakeet and Cohere weights.

use scrupulous_studio_ui::{ScriptApp, SubtitleTranscriptionCue};
use std::{
    collections::VecDeque,
    fs::{self, File},
    io::{BufRead, BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
    time::{Duration, Instant},
};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::audio::AudioDecoderOptions,
    errors::Error as MediaError,
    formats::{FormatOptions, TrackType, probe::Hint},
    io::MediaSourceStream,
    meta::MetadataOptions,
};

const TARGET_SAMPLE_RATE: u32 = 16_000;
const CHUNK_SECONDS: usize = 15;
const CHUNK_SAMPLES: usize = TARGET_SAMPLE_RATE as usize * CHUNK_SECONDS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ModelId {
    ParakeetUltra,
    CohereTranscribe2,
}

impl ModelId {
    fn label(self) -> &'static str {
        match self {
            Self::ParakeetUltra => "Parakeet Ultra",
            Self::CohereTranscribe2 => "Cohere Transcribe 2.0",
        }
    }

    fn spec(self) -> ModelSpec {
        match self {
            Self::ParakeetUltra => ModelSpec {
                repository: "handy-computer/parakeet-ultra-gguf",
                filename_prefix: "parakeet-ultra",
                q8_size: "740 MB",
                q4_size: "486 MB",
                max_bytes: 1_000_000_000,
                license: "CC BY 4.0",
                summary: "Fast multilingual speech recognition with token timing.",
            },
            Self::CohereTranscribe2 => ModelSpec {
                repository: "handy-computer/cohere-transcribe-2.0-gguf",
                filename_prefix: "cohere-transcribe-2.0",
                q8_size: "2.35 GB",
                q4_size: "1.40 GB",
                max_bytes: 2_800_000_000,
                license: "Apache 2.0",
                summary: "Multilingual recognition with word timing and transcript styles.",
            },
        }
    }

    fn languages(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Self::ParakeetUltra => &[
                ("bg", "Bulgarian"),
                ("cs", "Czech"),
                ("da", "Danish"),
                ("de", "German"),
                ("el", "Greek"),
                ("en", "English"),
                ("es", "Spanish"),
                ("et", "Estonian"),
                ("fi", "Finnish"),
                ("fr", "French"),
                ("hr", "Croatian"),
                ("hu", "Hungarian"),
                ("it", "Italian"),
                ("lt", "Lithuanian"),
                ("lv", "Latvian"),
                ("mt", "Maltese"),
                ("nl", "Dutch"),
                ("pl", "Polish"),
                ("pt", "Portuguese"),
                ("ro", "Romanian"),
                ("ru", "Russian"),
                ("sk", "Slovak"),
                ("sl", "Slovenian"),
                ("sv", "Swedish"),
                ("uk", "Ukrainian"),
            ],
            Self::CohereTranscribe2 => &[
                ("ar", "Arabic"),
                ("de", "German"),
                ("el", "Greek"),
                ("en", "English"),
                ("es", "Spanish"),
                ("fr", "French"),
                ("it", "Italian"),
                ("ja", "Japanese"),
                ("ko", "Korean"),
                ("nl", "Dutch"),
                ("pl", "Polish"),
                ("pt", "Portuguese"),
                ("vi", "Vietnamese"),
                ("zh", "Chinese"),
            ],
        }
    }
}

#[derive(Clone, Copy)]
struct ModelSpec {
    repository: &'static str,
    filename_prefix: &'static str,
    q8_size: &'static str,
    q4_size: &'static str,
    max_bytes: u64,
    license: &'static str,
    summary: &'static str,
}

#[derive(Clone, Debug)]
struct TranscriptSegment {
    start_ms: Option<i64>,
    end_ms: Option<i64>,
    text: String,
}

#[derive(Clone, Debug)]
struct TranscriptionResult {
    text: String,
    segments: Vec<TranscriptSegment>,
    model_id: ModelId,
    elapsed_seconds: f64,
    timing_available: bool,
}

#[derive(Clone, Debug)]
struct TaskProgress {
    message: String,
    percent: Option<u8>,
    completed: Option<usize>,
    total: Option<usize>,
}

enum TaskMessage {
    DownloadProgress { received: u64, total: Option<u64> },
    DownloadFinished(Result<PathBuf, String>),
    TranscriptionProgress(TaskProgress),
    TranscriptionFinished(Result<TranscriptionResult, String>),
}

/// Subtitle Editor side panel for model downloads and local transcription.
pub struct TranscriptionPanel {
    model_root: PathBuf,
    model: ModelId,
    quantization: &'static str,
    language: String,
    cohere_style: &'static str,
    media_path: Option<PathBuf>,
    engine_path: Option<PathBuf>,
    result: Option<TranscriptionResult>,
    progress: Option<TaskProgress>,
    receiver: Option<Receiver<TaskMessage>>,
    cancellation: Option<Arc<AtomicBool>>,
    error: Option<String>,
}

impl TranscriptionPanel {
    pub fn new(model_root: PathBuf) -> Self {
        Self {
            model_root,
            model: ModelId::ParakeetUltra,
            quantization: "Q4_K_M",
            language: "auto".into(),
            cohere_style: "verbatim",
            media_path: None,
            engine_path: find_transcription_engine(),
            result: None,
            progress: None,
            receiver: None,
            cancellation: None,
            error: None,
        }
    }

    pub fn poll(&mut self, app: &mut ScriptApp, ctx: &egui::Context) {
        let Some(receiver) = &self.receiver else {
            return;
        };
        let mut finished = false;
        loop {
            match receiver.try_recv() {
                Ok(TaskMessage::DownloadProgress { received, total }) => {
                    let percent = total
                        .map(|total| (received.saturating_mul(100) / total.max(1)).min(100) as u8);
                    self.progress = Some(TaskProgress {
                        message: format!("Downloading model · {}", format_bytes(received)),
                        percent,
                        completed: None,
                        total: None,
                    });
                }
                Ok(TaskMessage::DownloadFinished(result)) => {
                    self.progress = None;
                    self.cancellation = None;
                    self.error = result.err();
                    finished = true;
                }
                Ok(TaskMessage::TranscriptionProgress(progress)) => {
                    self.progress = Some(progress);
                }
                Ok(TaskMessage::TranscriptionFinished(result)) => {
                    self.progress = None;
                    match result {
                        Ok(result) => {
                            app.error = None;
                            self.result = Some(result);
                            self.error = None;
                        }
                        Err(error) => self.error = Some(error),
                    }
                    finished = true;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.progress = None;
                    self.cancellation = None;
                    finished = true;
                    break;
                }
            }
        }
        if finished {
            self.receiver = None;
            self.cancellation = None;
        }
        if self.receiver.is_some() {
            ctx.request_repaint_after(Duration::from_millis(120));
        }
    }

    pub fn show(&mut self, app: &mut ScriptApp, ui: &mut egui::Ui) {
        ui.heading("Local Transcription");
        ui.label("Download a model once, then transcribe offline on this device.");
        ui.add_space(6.0);
        ui.separator();

        ui.label(egui::RichText::new("MEDIA FILE").small().strong());
        ui.horizontal(|ui| {
            if ui
                .add_enabled(!self.is_busy(), egui::Button::new("＋ Add video or audio"))
                .clicked()
            {
                let extensions = [
                    "mp4", "mov", "m4v", "3gp", "3g2", "mkv", "webm", "m4a", "mp3", "wav", "flac",
                    "ogg", "aiff", "caf", "oga", "aif",
                ];
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Choose video or audio to transcribe")
                    .add_filter("Supported video and audio", &extensions)
                    .pick_file()
                {
                    self.media_path = Some(path);
                    self.result = None;
                    self.error = None;
                }
            }
        });
        if let Some(path) = &self.media_path {
            ui.label(
                path.file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("Selected media"),
            )
            .on_hover_text(path.display().to_string());
        } else {
            ui.small("MP4, MOV, MKV, WebM, M4A, WAV, MP3, FLAC, OGG, AIFF, and CAF");
        }

        ui.add_space(8.0);
        ui.label(egui::RichText::new("LOCAL MODEL").small().strong());
        ui.add_enabled_ui(!self.is_busy(), |ui| {
            egui::ComboBox::from_id_salt("subtitle-transcription-model")
                .selected_text(self.model.label())
                .show_ui(ui, |ui| {
                    for model in [ModelId::ParakeetUltra, ModelId::CohereTranscribe2] {
                        if ui
                            .selectable_value(&mut self.model, model, model.label())
                            .changed()
                        {
                            self.language = "auto".into();
                            self.result = None;
                            self.error = None;
                        }
                    }
                });
        });
        ui.small(format!(
            "{} · {}",
            self.model.spec().summary,
            self.model.spec().license
        ));
        ui.add_enabled_ui(!self.is_busy(), |ui| {
            ui.horizontal(|ui| {
                ui.label("Weights");
                ui.selectable_value(&mut self.quantization, "Q4_K_M", "Q4 · lower memory");
                ui.selectable_value(&mut self.quantization, "Q8_0", "Q8 · higher fidelity");
            });
        });

        ui.add_enabled_ui(!self.is_busy(), |ui| {
            ui.horizontal(|ui| {
                ui.label("Language");
                egui::ComboBox::from_id_salt("subtitle-transcription-language")
                    .selected_text(if self.language == "auto" {
                        "Auto detect"
                    } else {
                        self.model
                            .languages()
                            .iter()
                            .find(|(code, _)| *code == self.language.as_str())
                            .map_or("Auto detect", |(_, label)| *label)
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.language, "auto".into(), "Auto detect");
                        for (code, label) in self.model.languages() {
                            ui.selectable_value(&mut self.language, (*code).into(), *label);
                        }
                    });
            });
            if self.model == ModelId::CohereTranscribe2 {
                ui.horizontal(|ui| {
                    ui.label("Transcript style");
                    ui.selectable_value(&mut self.cohere_style, "verbatim", "Verbatim");
                    ui.selectable_value(&mut self.cohere_style, "clean", "Clean");
                });
            }
        });

        ui.add_space(6.0);
        let model_path = model_path(&self.model_root, self.model, self.quantization);
        let installed = model_path.as_ref().is_ok_and(|path| {
            fs::metadata(path)
                .is_ok_and(|metadata| metadata.is_file() && metadata.len() > 1_000_000)
        });
        if !installed {
            ui.label(format!(
                "Download {} weights ({}) to use it offline.",
                self.quantization_label(),
                self.selected_model_size()
            ));
            ui.horizontal(|ui| {
                if let Some(progress) = &self.progress
                    && self.is_downloading()
                {
                    ui.label(progress.message.clone());
                    if let Some(percent) = progress.percent {
                        ui.label(format!("{percent}%"));
                    }
                    if ui.button("Cancel").clicked()
                        && let Some(cancelled) = &self.cancellation
                    {
                        cancelled.store(true, Ordering::Relaxed);
                    }
                } else if ui
                    .add_enabled(!self.is_busy(), egui::Button::new("Download model"))
                    .clicked()
                {
                    self.start_download();
                }
            });
        } else {
            ui.colored_label(
                egui::Color32::from_rgb(83, 173, 130),
                "Model ready on this device",
            );
        }

        if self.engine_path.is_none() {
            ui.add_space(5.0);
            let build_script = if cfg!(target_os = "windows") {
                "scripts/build-transcription-engine.ps1"
            } else {
                "scripts/build-transcription-engine.sh"
            };
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!("Transcription engine missing. Build it with {build_script}."),
            );
        }

        let can_transcribe = !self.is_busy()
            && installed
            && self.engine_path.as_ref().is_some_and(|path| path.is_file())
            && self.media_path.as_ref().is_some_and(|path| path.is_file());
        if ui
            .add_enabled(can_transcribe, egui::Button::new("Transcribe locally"))
            .clicked()
        {
            self.start_transcription();
        }

        if let Some(progress) = &self.progress
            && !self.is_downloading()
        {
            ui.label(&progress.message);
            if let Some(percent) = progress.percent {
                ui.add(egui::ProgressBar::new(f32::from(percent) / 100.0).show_percentage());
            }
            if let (Some(completed), Some(total)) = (progress.completed, progress.total) {
                ui.small(format!("{completed} of {total} sections"));
            }
        }
        if let Some(error) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }

        if let Some(result) = &self.result {
            ui.separator();
            ui.label(format!(
                "{} · {:.1}s · {} cues",
                result.model_id.label(),
                result.elapsed_seconds,
                result.segments.len()
            ));
            let mut preview = result.text.clone();
            ui.add(
                egui::TextEdit::multiline(&mut preview)
                    .desired_rows(6)
                    .interactive(false),
            );
            if result.timing_available {
                if ui
                    .add_enabled(
                        !self.is_busy(),
                        egui::Button::new(format!(
                            "Add {} cues to subtitles",
                            result.segments.len()
                        )),
                    )
                    .clicked()
                {
                    let cues: Vec<_> = result
                        .segments
                        .iter()
                        .filter_map(|segment| {
                            Some(SubtitleTranscriptionCue {
                                start_ms: u64::try_from(segment.start_ms?).ok()?,
                                end_ms: u64::try_from(segment.end_ms?).ok()?,
                                text: segment.text.clone(),
                            })
                        })
                        .collect();
                    if let Err(error) = app.append_transcription_cues(&cues) {
                        self.error = Some(error);
                    } else {
                        self.error = None;
                    }
                }
            } else {
                ui.small("This model result has no timing data, so it cannot create timed cues.");
            }
        }

        ui.add_space(8.0);
        ui.small(format!(
            "Model files are stored in {}",
            self.model_root.display()
        ));
    }

    fn is_busy(&self) -> bool {
        self.receiver.is_some()
    }

    fn is_downloading(&self) -> bool {
        self.cancellation.is_some()
    }

    fn quantization_label(&self) -> &'static str {
        if self.quantization == "Q8_0" {
            "Q8"
        } else {
            "Q4"
        }
    }

    fn selected_model_size(&self) -> &'static str {
        if self.quantization == "Q8_0" {
            self.model.spec().q8_size
        } else {
            self.model.spec().q4_size
        }
    }

    fn start_download(&mut self) {
        if self.is_busy() {
            return;
        }
        self.error = None;
        let model_root = self.model_root.clone();
        let model = self.model;
        let quantization = self.quantization;
        let cancelled = Arc::new(AtomicBool::new(false));
        let cancelled_worker = Arc::clone(&cancelled);
        let (sender, receiver) = mpsc::channel();
        self.receiver = Some(receiver);
        self.cancellation = Some(cancelled);
        self.progress = Some(TaskProgress {
            message: "Starting model download…".into(),
            percent: None,
            completed: None,
            total: None,
        });
        thread::spawn(move || {
            let result = download_model(
                &model_root,
                model,
                quantization,
                &cancelled_worker,
                |received, total| {
                    let _ = sender.send(TaskMessage::DownloadProgress { received, total });
                },
            );
            let _ = sender.send(TaskMessage::DownloadFinished(result));
        });
    }

    fn start_transcription(&mut self) {
        if self.is_busy() {
            return;
        }
        let (Some(media_path), Some(engine_path)) =
            (self.media_path.clone(), self.engine_path.clone())
        else {
            return;
        };
        let Ok(model_path) = model_path(&self.model_root, self.model, self.quantization) else {
            self.error = Some("Could not locate the selected model weights.".into());
            return;
        };
        self.error = None;
        self.result = None;
        let model = self.model;
        let language = self.language.clone();
        let style = self.cohere_style;
        let (sender, receiver) = mpsc::channel();
        self.receiver = Some(receiver);
        self.progress = Some(TaskProgress {
            message: "Reading media and preparing audio…".into(),
            percent: None,
            completed: None,
            total: None,
        });
        thread::spawn(move || {
            let progress_sender = sender.clone();
            let result = transcribe_media(
                &media_path,
                &engine_path,
                &model_path,
                model,
                &language,
                style,
                |progress| {
                    let _ = progress_sender.send(TaskMessage::TranscriptionProgress(progress));
                },
            );
            let _ = sender.send(TaskMessage::TranscriptionFinished(result));
        });
    }
}

impl Drop for TranscriptionPanel {
    fn drop(&mut self) {
        if let Some(cancelled) = &self.cancellation {
            cancelled.store(true, Ordering::Relaxed);
        }
    }
}

fn model_filename(model: ModelId, quantization: &str) -> Result<String, String> {
    if quantization != "Q8_0" && quantization != "Q4_K_M" {
        return Err("Choose Q4_K_M or Q8_0 model weights.".into());
    }
    Ok(format!(
        "{}-{quantization}.gguf",
        model.spec().filename_prefix
    ))
}

fn model_path(root: &Path, model: ModelId, quantization: &str) -> Result<PathBuf, String> {
    Ok(root.join(model_filename(model, quantization)?))
}

fn download_model(
    root: &Path,
    model: ModelId,
    quantization: &str,
    cancelled: &AtomicBool,
    progress: impl Fn(u64, Option<u64>),
) -> Result<PathBuf, String> {
    fs::create_dir_all(root).map_err(|error| format!("Could not create model storage. {error}"))?;
    let destination = model_path(root, model, quantization)?;
    if fs::metadata(&destination)
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() > 1_000_000)
    {
        return Ok(destination);
    }
    let filename = model_filename(model, quantization)?;
    let spec = model.spec();
    let url = format!(
        "https://huggingface.co/{}/resolve/main/{}?download=true",
        spec.repository, filename
    );
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .build()
        .into();
    let mut response = agent
        .get(&url)
        .header("User-Agent", "ScrupulousStudio/0.4.0")
        .call()
        .map_err(|error| format!("Model download failed. {error}"))?;
    let total = response
        .headers()
        .get("content-length")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<u64>().ok());
    let mut reader = response.body_mut().as_reader();
    let mut staging = tempfile::NamedTempFile::new_in(root)
        .map_err(|error| format!("Could not stage the model download. {error}"))?;
    let mut received = 0_u64;
    let mut buffer = vec![0_u8; 1024 * 1024];
    let mut last_report = Instant::now();
    loop {
        if cancelled.load(Ordering::Relaxed) {
            return Err("Model download cancelled.".into());
        }
        let count = reader
            .read(&mut buffer)
            .map_err(|error| format!("Model download was interrupted. {error}"))?;
        if count == 0 {
            break;
        }
        received = received.saturating_add(count as u64);
        if received > spec.max_bytes {
            return Err("The downloaded file is larger than the expected model size.".into());
        }
        staging
            .write_all(&buffer[..count])
            .map_err(|error| format!("Could not write model weights. {error}"))?;
        if last_report.elapsed() >= Duration::from_millis(160) {
            progress(received, total);
            last_report = Instant::now();
        }
    }
    if cancelled.load(Ordering::Relaxed) {
        return Err("Model download cancelled.".into());
    }
    if received < 1_000_000 || total.is_some_and(|expected| expected != received) {
        return Err("The downloaded model file is incomplete. Try again.".into());
    }
    staging
        .as_file()
        .sync_all()
        .map_err(|error| format!("Could not finish saving model weights. {error}"))?;
    staging
        .persist(&destination)
        .map_err(|error| format!("Could not save model weights. {}", error.error))?;
    progress(received, total.or(Some(received)));
    Ok(destination)
}

fn transcribe_media(
    media_path: &Path,
    engine_path: &Path,
    model_path: &Path,
    model: ModelId,
    language: &str,
    style: &str,
    progress: impl Fn(TaskProgress),
) -> Result<TranscriptionResult, String> {
    if !media_path.is_file() {
        return Err("The selected media file could not be found.".into());
    }
    if !engine_path.is_file() {
        return Err("The local transcription engine could not be found.".into());
    }
    if !model_path.is_file() {
        return Err(format!("Download {} before transcribing.", model.label()));
    }

    let started = Instant::now();
    let scratch = tempfile::tempdir().map_err(|error| error.to_string())?;
    let chunks = decode_media_to_chunks(media_path, scratch.path(), &progress)?;
    if chunks.is_empty() {
        return Err("The selected file did not contain a decodable audio track.".into());
    }
    let batch_path = scratch.path().join("batch.txt");
    let batch_contents = chunks
        .iter()
        .map(|path| path.to_string_lossy())
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(&batch_path, batch_contents)
        .map_err(|error| format!("Could not prepare the audio queue. {error}"))?;

    let timestamp_mode = match model {
        ModelId::ParakeetUltra => "token",
        ModelId::CohereTranscribe2 => "word",
    };
    progress(TaskProgress {
        message: format!("Loading {} · 0 of {} sections", model.label(), chunks.len()),
        percent: Some(5),
        completed: Some(0),
        total: Some(chunks.len()),
    });
    let mut command = Command::new(engine_path);
    command.arg("-m").arg(model_path).args([
        "--timestamps",
        timestamp_mode,
        "--backend",
        "auto",
        "--quiet",
    ]);
    if !language.is_empty() && language != "auto" {
        command.args(["--language", language]);
    }
    if model == ModelId::CohereTranscribe2 && (style == "clean" || style == "verbatim") {
        command.args(["--style", style]);
    }
    command.arg("--batch").arg(&batch_path).arg("--batch-jsonl");
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|error| format!("Could not start the local transcription engine. {error}"))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| "Could not read local transcription output.".to_string())?;
    let stderr = child
        .stderr
        .take()
        .ok_or_else(|| "Could not read local transcription errors.".to_string())?;
    let stderr_reader = thread::spawn(move || {
        let mut content = String::new();
        let _ = BufReader::new(stderr).read_to_string(&mut content);
        content
    });

    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    let mut completed = 0_usize;
    let mut transcript = String::new();
    let mut segments = Vec::new();
    let mut engine_error = None;
    loop {
        line.clear();
        if reader
            .read_line(&mut line)
            .map_err(|error| format!("Could not read transcription output. {error}"))?
            == 0
        {
            break;
        }
        let Ok(row) = serde_json::from_str::<serde_json::Value>(&line) else {
            continue;
        };
        if let Some(error) = row.get("error").and_then(serde_json::Value::as_str)
            && !error.trim().is_empty()
        {
            engine_error = Some(error.to_owned());
        }
        if row.get("text").is_none() {
            continue;
        }
        let chunk_offset_ms = completed as i64 * CHUNK_SECONDS as i64 * 1_000;
        let chunk_text = row
            .get("text")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_owned();
        let mut chunk_segments = row
            .get("segments")
            .and_then(serde_json::Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|segment| {
                let text = segment.get("text")?.as_str()?.trim().to_owned();
                if text.is_empty() {
                    return None;
                }
                Some(TranscriptSegment {
                    start_ms: json_integer(segment.get("t0_ms"))
                        .map(|value| value + chunk_offset_ms),
                    end_ms: json_integer(segment.get("t1_ms")).map(|value| value + chunk_offset_ms),
                    text,
                })
            })
            .collect::<Vec<_>>();
        let chunk_text = if chunk_text.is_empty() && !chunk_segments.is_empty() {
            chunk_segments
                .iter()
                .fold(String::new(), |mut text, segment| {
                    append_caption_text(&mut text, &segment.text);
                    text
                })
        } else {
            chunk_text
        };
        if chunk_segments.is_empty() && !chunk_text.is_empty() {
            chunk_segments.push(TranscriptSegment {
                start_ms: None,
                end_ms: None,
                text: chunk_text.clone(),
            });
        }
        append_caption_text(&mut transcript, &chunk_text);
        segments.extend(chunk_segments);
        completed += 1;
        let percent = 5 + ((completed * 94) / chunks.len()) as u8;
        progress(TaskProgress {
            message: format!(
                "Transcribing audio · {completed} of {} sections",
                chunks.len()
            ),
            percent: Some(percent),
            completed: Some(completed),
            total: Some(chunks.len()),
        });
    }
    let status = child
        .wait()
        .map_err(|error| format!("Could not finish local transcription. {error}"))?;
    let stderr = stderr_reader.join().unwrap_or_default();
    if !status.success() || engine_error.is_some() {
        let error = engine_error.unwrap_or_else(|| stderr.trim().to_owned());
        return Err(if error.is_empty() {
            "The local transcription engine stopped before finishing.".into()
        } else {
            error
        });
    }
    if completed == 0 {
        return Err("The transcription engine returned no transcript.".into());
    }

    let all_timed = !segments.is_empty()
        && segments
            .iter()
            .all(|segment| segment.start_ms.is_some() && segment.end_ms.is_some());
    let segments = if all_timed {
        let grouped = group_caption_segments(&segments);
        if grouped.is_empty() {
            segments
        } else {
            grouped
        }
    } else {
        segments
    };
    Ok(TranscriptionResult {
        text: transcript.trim().to_owned(),
        segments,
        model_id: model,
        elapsed_seconds: started.elapsed().as_secs_f64(),
        timing_available: all_timed,
    })
}

fn decode_media_to_chunks(
    media_path: &Path,
    scratch: &Path,
    progress: &impl Fn(TaskProgress),
) -> Result<Vec<PathBuf>, String> {
    progress(TaskProgress {
        message: "Decoding the media audio track…".into(),
        percent: None,
        completed: None,
        total: None,
    });
    let file = File::open(media_path).map_err(|error| format!("Could not open media. {error}"))?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = media_path
        .extension()
        .and_then(|extension| extension.to_str())
    {
        hint.with_extension(extension);
    }
    let probed = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|error| format!("Could not read this media container. {error}"))?;
    let mut format = probed.format;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(|| "No audio track was found in this file.".to_string())?;
    let track_id = track.id;
    let codec_params = track
        .codec_params
        .as_ref()
        .and_then(|params| params.audio())
        .ok_or_else(|| "The audio codec is not supported by the built-in decoder.".to_string())?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(codec_params, &AudioDecoderOptions::default())
        .map_err(|error| format!("Could not open this audio codec. {error}"))?;
    let mut resampler: Option<LinearResampler> = None;
    let mut chunks = Vec::new();
    let mut pending = Vec::with_capacity(CHUNK_SAMPLES);
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(MediaError::IoError(error))
                if error.kind() == std::io::ErrorKind::UnexpectedEof =>
            {
                break;
            }
            Err(MediaError::ResetRequired) => {
                return Err(
                    "This media changes audio tracks while streaming, which is not supported."
                        .into(),
                );
            }
            Err(error) => return Err(format!("Could not read media audio. {error}")),
        };
        if packet.track_id != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(MediaError::DecodeError(_)) | Err(MediaError::IoError(_)) => continue,
            Err(error) => return Err(format!("Could not decode media audio. {error}")),
        };
        let channels = decoded.spec().channels.count();
        if channels == 0 {
            return Err("The selected audio track has no channels.".into());
        }
        let sample_rate = decoded.spec().rate;
        if resampler.is_none() {
            resampler = Some(LinearResampler::new(sample_rate)?);
        }
        let Some(resampler) = resampler.as_mut() else {
            return Err("Could not initialize audio conversion.".into());
        };
        let mut interleaved = SampleBuffer::<f32>::new(decoded.capacity() as u64, *decoded.spec());
        interleaved.copy_interleaved_ref(decoded);
        let mono: Vec<f32> = interleaved
            .samples()
            .chunks_exact(channels)
            .map(|frame| frame.iter().copied().sum::<f32>() / channels as f32)
            .collect();
        for sample in resampler.process(&mono) {
            pending.push(sample);
            if pending.len() >= CHUNK_SAMPLES {
                chunks.push(write_wav_chunk(scratch, chunks.len(), &pending)?);
                pending.clear();
            }
        }
    }
    if let Some(resampler) = &mut resampler {
        for sample in resampler.finish() {
            pending.push(sample);
            if pending.len() >= CHUNK_SAMPLES {
                chunks.push(write_wav_chunk(scratch, chunks.len(), &pending)?);
                pending.clear();
            }
        }
    }
    if !pending.is_empty() {
        chunks.push(write_wav_chunk(scratch, chunks.len(), &pending)?);
    }
    Ok(chunks)
}

struct LinearResampler {
    source_rate: u32,
    source: VecDeque<f32>,
    source_base: u64,
    source_total: u64,
    next_output: u64,
}

impl LinearResampler {
    fn new(source_rate: u32) -> Result<Self, String> {
        if source_rate == 0 {
            return Err("The media audio track has an invalid sample rate.".into());
        }
        Ok(Self {
            source_rate,
            source: VecDeque::new(),
            source_base: 0,
            source_total: 0,
            next_output: 0,
        })
    }

    fn process(&mut self, input: &[f32]) -> Vec<f32> {
        self.source.extend(input.iter().copied());
        self.source_total = self.source_total.saturating_add(input.len() as u64);
        self.produce(false)
    }

    fn finish(&mut self) -> Vec<f32> {
        self.produce(true)
    }

    fn produce(&mut self, final_chunk: bool) -> Vec<f32> {
        let mut output = Vec::new();
        loop {
            let numerator = u128::from(self.next_output) * u128::from(self.source_rate);
            let low = (numerator / u128::from(TARGET_SAMPLE_RATE)) as u64;
            if low >= self.source_total
                || (!final_chunk && low.saturating_add(1) >= self.source_total)
            {
                break;
            }
            let high = low
                .saturating_add(1)
                .min(self.source_total.saturating_sub(1));
            let low_index = low.saturating_sub(self.source_base) as usize;
            let high_index = high.saturating_sub(self.source_base) as usize;
            let Some(low_sample) = self.source.get(low_index).copied() else {
                break;
            };
            let Some(high_sample) = self.source.get(high_index).copied() else {
                break;
            };
            let remainder =
                (numerator % u128::from(TARGET_SAMPLE_RATE)) as f32 / TARGET_SAMPLE_RATE as f32;
            output.push(low_sample + (high_sample - low_sample) * remainder);
            self.next_output = self.next_output.saturating_add(1);
        }
        let next_numerator = u128::from(self.next_output) * u128::from(self.source_rate);
        let next_low = (next_numerator / u128::from(TARGET_SAMPLE_RATE)) as u64;
        let keep_from = next_low.saturating_sub(1);
        while self.source_base < keep_from {
            if self.source.pop_front().is_none() {
                break;
            }
            self.source_base = self.source_base.saturating_add(1);
        }
        output
    }
}

fn write_wav_chunk(scratch: &Path, index: usize, samples: &[f32]) -> Result<PathBuf, String> {
    let path = scratch.join(format!("chunk-{index:05}.wav"));
    let data_bytes = samples
        .len()
        .checked_mul(std::mem::size_of::<f32>())
        .and_then(|count| u32::try_from(count).ok())
        .ok_or_else(|| "Audio section is too large for a WAV file.".to_string())?;
    let mut writer = BufWriter::new(
        File::create(&path).map_err(|error| format!("Could not create audio section. {error}"))?,
    );
    writer
        .write_all(b"RIFF")
        .map_err(|error| error.to_string())?;
    writer
        .write_all(&(36_u32.saturating_add(data_bytes)).to_le_bytes())
        .map_err(|error| error.to_string())?;
    writer
        .write_all(b"WAVEfmt ")
        .map_err(|error| error.to_string())?;
    writer
        .write_all(&16_u32.to_le_bytes())
        .map_err(|error| error.to_string())?;
    writer
        .write_all(&3_u16.to_le_bytes())
        .map_err(|error| error.to_string())?;
    writer
        .write_all(&1_u16.to_le_bytes())
        .map_err(|error| error.to_string())?;
    writer
        .write_all(&TARGET_SAMPLE_RATE.to_le_bytes())
        .map_err(|error| error.to_string())?;
    writer
        .write_all(&(TARGET_SAMPLE_RATE * 4).to_le_bytes())
        .map_err(|error| error.to_string())?;
    writer
        .write_all(&4_u16.to_le_bytes())
        .map_err(|error| error.to_string())?;
    writer
        .write_all(&32_u16.to_le_bytes())
        .map_err(|error| error.to_string())?;
    writer
        .write_all(b"data")
        .map_err(|error| error.to_string())?;
    writer
        .write_all(&data_bytes.to_le_bytes())
        .map_err(|error| error.to_string())?;
    for sample in samples {
        writer
            .write_all(&sample.to_le_bytes())
            .map_err(|error| error.to_string())?;
    }
    writer.flush().map_err(|error| error.to_string())?;
    Ok(path)
}

fn find_transcription_engine() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("SCRUPULOUS_TRANSCRIPTION_ENGINE")
        .map(PathBuf::from)
        .filter(|path| path.is_file())
    {
        return Some(path);
    }
    let executable_name = if cfg!(target_os = "windows") {
        "transcribe-cli.exe"
    } else {
        "transcribe-cli"
    };
    if let Some(executable) = std::env::current_exe().ok() {
        if let Some(parent) = executable.parent() {
            let candidates = [
                parent.join(executable_name),
                parent.join("binaries").join(executable_name),
                parent.join("transcription").join(executable_name),
                parent.join("../Resources/binaries").join(executable_name),
            ];
            if let Some(path) = candidates.into_iter().find(|path| path.is_file()) {
                return Some(path);
            }
        }
    }
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|directory| directory.join(executable_name))
        .find(|candidate| candidate.is_file())
}

fn json_integer(value: Option<&serde_json::Value>) -> Option<i64> {
    value.and_then(serde_json::Value::as_i64).or_else(|| {
        value
            .and_then(serde_json::Value::as_u64)
            .and_then(|value| i64::try_from(value).ok())
    })
}

fn append_caption_text(destination: &mut String, next: &str) {
    let Some(last) = destination.chars().last() else {
        destination.push_str(next);
        return;
    };
    let Some(first) = next.chars().next() else {
        return;
    };
    let punctuation = matches!(
        first,
        ',' | '.'
            | ':'
            | ';'
            | '!'
            | '?'
            | ')'
            | ']'
            | '}'
            | '。'
            | '、'
            | '！'
            | '？'
            | '：'
            | '；'
            | '」'
            | '』'
            | '】'
    );
    if !last.is_whitespace() && !punctuation && !is_cjk(last) && !is_cjk(first) {
        destination.push(' ');
    }
    destination.push_str(next);
}

fn is_cjk(character: char) -> bool {
    matches!(
        character as u32,
        0x2E80..=0x2EFF
            | 0x2F00..=0x2FDF
            | 0x3000..=0x30FF
            | 0x31C0..=0x31EF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xF900..=0xFAFF
            | 0xAC00..=0xD7AF
    )
}

fn sentence_terminator_count(text: &str) -> usize {
    let mut count = 0;
    let mut previous_was_terminator = false;
    for character in text.chars() {
        let is_terminator = matches!(character, '.' | '?' | '!' | '。' | '？' | '！');
        if is_terminator && !previous_was_terminator {
            count += 1;
        }
        previous_was_terminator = is_terminator;
    }
    count
}

fn group_caption_segments(segments: &[TranscriptSegment]) -> Vec<TranscriptSegment> {
    let mut grouped: Vec<TranscriptSegment> = Vec::new();
    for segment in segments {
        let (Some(start), Some(end)) = (segment.start_ms, segment.end_ms) else {
            continue;
        };
        let should_start = grouped.last().is_none_or(|current| {
            let current_end = current.end_ms.unwrap_or(start);
            let projected_chars = current.text.chars().count() + segment.text.chars().count() + 1;
            start.saturating_sub(current_end) > 650
                || end.saturating_sub(current.start_ms.unwrap_or(start)) > 7_000
                || projected_chars > 100
                || sentence_terminator_count(&current.text)
                    + sentence_terminator_count(&segment.text)
                    > 2
                || sentence_terminator_count(&current.text) >= 2
        });
        if should_start {
            grouped.push(TranscriptSegment {
                start_ms: Some(start),
                end_ms: Some(end),
                text: segment.text.clone(),
            });
        } else if let Some(current) = grouped.last_mut() {
            append_caption_text(&mut current.text, &segment.text);
            current.end_ms = Some(end);
        }
    }
    grouped
}

fn format_bytes(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.2} GB", bytes as f64 / 1_000_000_000.0)
    } else {
        format!("{:.0} MB", bytes as f64 / 1_000_000.0)
    }
}
