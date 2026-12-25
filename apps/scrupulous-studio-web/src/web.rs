use eframe::WebRunner;
use scrupulous_soundscapes::{TypewriterAudioSettings, TypewriterSound};
use scrupulous_studio_doc::Document;
use scrupulous_studio_engine::{
    Command, PitchDeckEdit, Session,
    transcription_library::{Transcription, TranscriptionLibrary},
};
use scrupulous_studio_ui::snapshot::{RasterPdfExport, RasterPdfProgress};
use scrupulous_studio_ui::{
    Appearance, CloseDialogChoice, FileAction, LIBRARY_TREE_URL, LibraryOperation, LibraryRequest,
    LibraryResponse, LibraryStoredFile, MusicalInstrument, MusicalNote, PdfImportPreview,
    PdfImportReview, PdfImportReviewAction, PdfImportSnapshot, PdfPreviewImage, ScriptApp,
    SoundscapeSettings, ThemeMode, ToolbarIconColor, View, library_blob_hash, library_files,
    parse_library_tree, validate_library_file,
};
use scrupulous_switcher::ExportFormat;
use scrupulous_switcher::pdf::{PdfExportOptions, RasterPdfMode};
use std::{
    path::PathBuf,
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
};
use wasm_bindgen::JsCast;
use wasm_bindgen::{closure::Closure, prelude::*};
use web_sys::{
    AudioBuffer, AudioBufferSourceNode, AudioContext, AudioContextState, AudioNode, ErrorEvent,
    GainNode, HtmlAudioElement, MediaElementAudioSourceNode, MessageEvent, Response, Worker,
    WorkerOptions, WorkerType,
};

const CANVAS_ID: &str = "scrupulous_studio_canvas";
// Keep the original storage keys so upgrades can restore browser settings and recovery files.
const STORAGE_DOC: &str = "scriptcraft_recovery_doc";
const STORAGE_THEME: &str = "scriptcraft_theme_mode";
const STORAGE_APPEARANCE: &str = "scriptcraft_appearance";
const STORAGE_TOOLBAR_ICON_COLOR: &str = "scriptcraft_toolbar_icon_color";
const STORAGE_TRANSCRIPTION_BOOKMARKS: &str = "scriptcraft_transcription_bookmarks";

enum WebMsg {
    LibraryRestored(Result<Vec<LibraryStoredFile>, String>),
    LibraryFinished {
        id: u64,
        result: Result<LibraryResponse, String>,
    },
    TranscriptionFolderOpened(Result<Option<(String, TranscriptionLibrary)>, String>),
    AmbientAudioError(String),
    TypewriterSoundsLoaded(Result<(AudioBuffer, AudioBuffer), String>),
    MusicalInstrumentLoaded {
        instrument: MusicalInstrument,
        result: Result<AudioBuffer, String>,
    },
    FileOpened {
        name: String,
        bytes: Vec<u8>,
    },
    PdfFileOpened {
        name: String,
        file: web_sys::File,
    },
    PdfImportProgress {
        snapshot: PdfImportSnapshot,
        image_pixels: Option<Vec<u8>>,
    },
    PdfImportFinished(Result<(Document, Vec<(scrupulous_studio_doc::Id, usize)>), String>),
    PdfImportFailed(String),
    PitchDeckImageOpened {
        document: u64,
        slide: u64,
        background: bool,
        bytes: Vec<u8>,
    },
    StoryboardSvgOpened {
        document: u64,
        shot: scrupulous_studio_doc::Id,
        bytes: Vec<u8>,
    },
}

struct WebPdfImport {
    name: String,
    worker: Worker,
    _onmessage: Closure<dyn FnMut(MessageEvent)>,
    _onerror: Closure<dyn FnMut(ErrorEvent)>,
    preview: PdfImportPreview,
}

impl Drop for WebPdfImport {
    fn drop(&mut self) {
        self.worker.terminate();
    }
}

struct WebPdfImportReview {
    name: String,
    document: Document,
    review: PdfImportReview,
}

#[derive(serde::Deserialize)]
struct PdfWorkerCompletion {
    document: Document,
    pages: Vec<(scrupulous_studio_doc::Id, usize)>,
}

struct WebAmbientTrack {
    name: &'static str,
    media: HtmlAudioElement,
    _source: MediaElementAudioSourceNode,
    gain: GainNode,
    playing: bool,
}

struct WebAmbientAudio {
    context: AudioContext,
    master_gain: GainNode,
    musical_gain: GainNode,
    typewriter_gain: GainNode,
    tracks: Vec<WebAmbientTrack>,
    instrument_buffer: Option<(MusicalInstrument, AudioBuffer)>,
    instrument_loading: Option<MusicalInstrument>,
    musical_voices: Vec<(AudioBufferSourceNode, f64)>,
    typewriter_buffers: Option<(AudioBuffer, AudioBuffer)>,
    typewriter_loading: bool,
    typewriter_load_failed: bool,
    typewriter_voices: Vec<(AudioBufferSourceNode, f64)>,
    pending_typewriter_sounds: Vec<(TypewriterSound, web_time::Instant, bool)>,
    typing_fade: f32,
    last_typing: Option<web_time::Instant>,
}

impl WebAmbientAudio {
    fn new(ctx: &egui::Context, tx: &Sender<WebMsg>) -> Result<Self, String> {
        let context = AudioContext::new().map_err(audio_error)?;
        let master_gain = context.create_gain().map_err(audio_error)?;
        master_gain.gain().set_value(0.0);
        master_gain
            .unchecked_ref::<AudioNode>()
            .connect_with_audio_node(context.destination().unchecked_ref())
            .map_err(audio_error)?;
        let musical_gain = context.create_gain().map_err(audio_error)?;
        musical_gain.gain().set_value(0.0);
        musical_gain
            .unchecked_ref::<AudioNode>()
            .connect_with_audio_node(context.destination().unchecked_ref())
            .map_err(audio_error)?;
        let typewriter_gain = context.create_gain().map_err(audio_error)?;
        typewriter_gain.gain().set_value(0.0);
        typewriter_gain
            .unchecked_ref::<AudioNode>()
            .connect_with_audio_node(context.destination().unchecked_ref())
            .map_err(audio_error)?;

        let document = web_sys::window()
            .and_then(|window| window.document())
            .ok_or_else(|| "the browser document is unavailable".to_string())?;
        let page_url = document.url().map_err(audio_error)?;
        let mut tracks = Vec::with_capacity(5);
        for (name, file) in [
            ("Rain", "rain.mp3"),
            ("Cafe", "cafe.mp3"),
            ("Fire", "fire.mp3"),
            ("Thunder", "thunder.mp3"),
            ("Wind", "wind.mp3"),
        ] {
            let url = web_sys::Url::new_with_base(file, &page_url)
                .map_err(audio_error)?
                .href();
            let media = HtmlAudioElement::new_with_src(&url).map_err(audio_error)?;
            media.set_loop(true);
            media.set_preload("none");

            let source = context
                .create_media_element_source(media.unchecked_ref())
                .map_err(audio_error)?;
            let gain = context.create_gain().map_err(audio_error)?;
            gain.gain().set_value(0.0);
            source
                .unchecked_ref::<AudioNode>()
                .connect_with_audio_node(gain.unchecked_ref())
                .map_err(audio_error)?;
            gain.unchecked_ref::<AudioNode>()
                .connect_with_audio_node(master_gain.unchecked_ref())
                .map_err(audio_error)?;

            tracks.push(WebAmbientTrack {
                name,
                media,
                _source: source,
                gain,
                playing: false,
            });
        }

        let resume = context.resume().map_err(audio_error)?;
        watch_audio_promise(
            resume,
            "Audio unavailable: The browser could not start audio. Click Soundscapes to retry.",
            tx.clone(),
            ctx.clone(),
        );

        Ok(Self {
            context,
            master_gain,
            musical_gain,
            typewriter_gain,
            tracks,
            instrument_buffer: None,
            instrument_loading: None,
            musical_voices: Vec::with_capacity(16),
            typewriter_buffers: None,
            typewriter_loading: false,
            typewriter_load_failed: false,
            typewriter_voices: Vec::with_capacity(16),
            pending_typewriter_sounds: Vec::with_capacity(16),
            typing_fade: 0.0,
            last_typing: None,
        })
    }

    fn update(
        &mut self,
        settings: SoundscapeSettings,
        typewriter: TypewriterAudioSettings,
        typewriter_preview: bool,
        typewriter_sounds: Vec<TypewriterSound>,
        typing_active: bool,
        user_gesture: bool,
        notes: Vec<MusicalNote>,
        tx: &Sender<WebMsg>,
        ctx: &egui::Context,
    ) -> Result<bool, String> {
        if user_gesture && self.context.state() == AudioContextState::Suspended {
            let resume = self.context.resume().map_err(audio_error)?;
            watch_audio_promise(
                resume,
                "Audio unavailable: The browser could not resume audio. Click Soundscapes to retry.",
                tx.clone(),
                ctx.clone(),
            );
        }

        let now = web_time::Instant::now();
        if typing_active {
            self.last_typing = Some(now);
        }

        let master = if settings.enabled {
            settings.master_volume.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let fade_target = if master <= 0.0 {
            0.0
        } else if !settings.typing_only
            || self.last_typing.is_some_and(|last| {
                now.duration_since(last) < web_time::Duration::from_millis(3500)
            })
        {
            1.0
        } else {
            0.0
        };
        if self.typing_fade < fade_target {
            self.typing_fade = (self.typing_fade + 0.08).min(fade_target);
        } else if self.typing_fade > fade_target {
            self.typing_fade = (self.typing_fade - 0.02).max(fade_target);
        }
        set_audio_gain(&self.master_gain, master * self.typing_fade);

        let track_settings = [
            (settings.rain_enabled, settings.rain_volume),
            (settings.cafe_enabled, settings.cafe_volume),
            (settings.fire_enabled, settings.fire_volume),
            (settings.thunder_enabled, settings.thunder_volume),
            (settings.wind_enabled, settings.wind_volume),
        ];
        let mut any_playing = false;
        for (track, (enabled, volume)) in self.tracks.iter_mut().zip(track_settings) {
            let volume = if enabled { volume.clamp(0.0, 1.0) } else { 0.0 };
            set_audio_gain(&track.gain, volume);
            let should_play = master * self.typing_fade > 0.001 && volume > 0.001;
            if should_play && !track.playing {
                let play = track.media.play().map_err(|error| {
                    format!(
                        "Audio unavailable: Could not start {}: {error:?}",
                        track.name
                    )
                })?;
                track.playing = true;
                watch_audio_promise(
                    play,
                    match track.name {
                        "Rain" => "Audio unavailable: Could not play rain",
                        "Cafe" => "Audio unavailable: Could not play cafe ambience",
                        "Fire" => "Audio unavailable: Could not play fire ambience",
                        "Thunder" => "Audio unavailable: Could not play thunder",
                        _ => "Audio unavailable: Could not play wind",
                    },
                    tx.clone(),
                    ctx.clone(),
                );
            } else if !should_play && track.playing {
                track.media.pause().map_err(audio_error)?;
                track.playing = false;
            }
            any_playing |= track.playing;
        }

        let musical_keys_active = settings.musical_keys_active();
        let instrument = settings.musical_keys_instrument;
        set_audio_gain(
            &self.musical_gain,
            if musical_keys_active {
                settings.master_volume.clamp(0.0, 1.0) * 0.55
            } else {
                0.0
            },
        );
        if musical_keys_active {
            let instrument_ready = self
                .instrument_buffer
                .as_ref()
                .is_some_and(|(loaded, _)| *loaded == instrument);
            if !instrument_ready && self.instrument_loading != Some(instrument) {
                self.instrument_loading = Some(instrument);
                let context = self.context.clone();
                let tx = tx.clone();
                let ctx = ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let result = load_musical_instrument(context, instrument).await;
                    let _ = tx.send(WebMsg::MusicalInstrumentLoaded { instrument, result });
                    ctx.request_repaint();
                });
            }
            if let Some((loaded, buffer)) = &self.instrument_buffer
                && *loaded == instrument
            {
                let now = self.context.current_time();
                self.musical_voices.retain(|(_, ends_at)| *ends_at > now);
                let free_voices = 16_usize.saturating_sub(self.musical_voices.len());
                for note in notes.into_iter().take(free_voices) {
                    let source =
                        play_musical_note(&self.context, buffer, &self.musical_gain, note)?;
                    self.musical_voices.push((source, now + 0.5));
                }
            }
        }

        let typewriter_volume =
            if (typewriter.enabled || typewriter_preview) && typewriter.volume > 0.0 {
                typewriter.volume.clamp(0.0, 1.0)
            } else {
                0.0
            };
        set_audio_gain(&self.typewriter_gain, typewriter_volume * 0.65);
        if typewriter_volume > 0.0 {
            self.pending_typewriter_sounds.extend(
                typewriter_sounds
                    .into_iter()
                    .map(|sound| (sound, now, typewriter_preview)),
            );
            if self.pending_typewriter_sounds.len() > 16 {
                let excess = self.pending_typewriter_sounds.len() - 16;
                self.pending_typewriter_sounds.drain(..excess);
            }

            if self.typewriter_buffers.is_none()
                && !self.typewriter_loading
                && (!self.typewriter_load_failed || !self.pending_typewriter_sounds.is_empty())
            {
                self.typewriter_loading = true;
                self.typewriter_load_failed = false;
                let context = self.context.clone();
                let tx = tx.clone();
                let ctx = ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let result = load_typewriter_sounds(&context).await;
                    let _ = tx.send(WebMsg::TypewriterSoundsLoaded(result));
                    ctx.request_repaint();
                });
            }

            if let Some((key, carriage_return)) = &self.typewriter_buffers {
                let audio_now = self.context.current_time();
                self.typewriter_voices
                    .retain(|(_, ends_at)| *ends_at > audio_now);
                let voices_left = 16_usize.saturating_sub(self.typewriter_voices.len());
                let queued = std::mem::take(&mut self.pending_typewriter_sounds);
                for (sound, queued_at, preview) in queued.into_iter().take(voices_left) {
                    let max_age = if preview {
                        web_time::Duration::from_millis(650)
                    } else {
                        web_time::Duration::from_millis(100)
                    };
                    if queued_at.elapsed() >= max_age {
                        continue;
                    }
                    let buffer = match sound {
                        TypewriterSound::Key => key,
                        TypewriterSound::Return => carriage_return,
                    };
                    let source =
                        play_typewriter_sound(&self.context, buffer, &self.typewriter_gain)?;
                    self.typewriter_voices
                        .push((source, audio_now + buffer.duration()));
                }
            } else {
                self.pending_typewriter_sounds
                    .retain(|(_, queued_at, preview)| {
                        let max_age = if *preview {
                            web_time::Duration::from_millis(650)
                        } else {
                            web_time::Duration::from_millis(100)
                        };
                        queued_at.elapsed() < max_age
                    });
            }
        } else {
            self.pending_typewriter_sounds.clear();
        }

        if !any_playing
            && !musical_keys_active
            && typewriter_volume <= 0.0
            && self.context.state() == AudioContextState::Running
        {
            let _ = self.context.suspend();
        }
        let audio_now = self.context.current_time();
        self.typewriter_voices
            .retain(|(_, ends_at)| *ends_at > audio_now);
        Ok(any_playing || !self.typewriter_voices.is_empty())
    }
}

fn instrument_file(instrument: MusicalInstrument) -> &'static str {
    match instrument {
        MusicalInstrument::Piano => "steinway.wav",
        MusicalInstrument::Guitar => "steel-guitar.wav",
        MusicalInstrument::Harpsichord => "harpsichord.wav",
        MusicalInstrument::Xylophone => "xylophone.wav",
    }
}

async fn load_musical_instrument(
    context: AudioContext,
    instrument: MusicalInstrument,
) -> Result<AudioBuffer, String> {
    load_audio_buffer(&context, instrument_file(instrument)).await
}

async fn load_typewriter_sounds(
    context: &AudioContext,
) -> Result<(AudioBuffer, AudioBuffer), String> {
    let key = load_audio_buffer(context, "keyany.wav").await?;
    let carriage_return = load_audio_buffer(context, "keyenter.wav").await?;
    Ok((key, carriage_return))
}

#[wasm_bindgen(module = "/src/library_storage.js")]
extern "C" {
    #[wasm_bindgen(js_name = readLibrary)]
    fn read_library_storage() -> js_sys::Promise;
    #[wasm_bindgen(js_name = writeLibrary)]
    fn write_library_storage(path: &str, bytes: &[u8]) -> js_sys::Promise;
}

async fn restore_library_storage() -> Result<Vec<LibraryStoredFile>, String> {
    let value = wasm_bindgen_futures::JsFuture::from(read_library_storage())
        .await
        .map_err(|error| format!("Could not read Library storage. {}", audio_error(error)))?;
    let entries = js_sys::Array::from(&value);
    let mut files = Vec::new();
    for entry in entries.iter() {
        let pair = js_sys::Array::from(&entry);
        if let Some(path) = pair.get(0).as_string() {
            let bytes = js_sys::Uint8Array::new(&pair.get(1));
            if bytes.length() as usize <= scrupulous_studio_doc::MAX_FILE_BYTES {
                files.push(LibraryStoredFile {
                    path,
                    bytes: bytes.to_vec(),
                });
            }
        }
    }
    Ok(files)
}

async fn save_library_storage(file: &LibraryStoredFile) -> Result<(), String> {
    wasm_bindgen_futures::JsFuture::from(write_library_storage(&file.path, &file.bytes))
        .await
        .map_err(|error| format!("Could not save Library document. {}", audio_error(error)))?;
    Ok(())
}

async fn download_library_document(url: &str) -> Result<Vec<u8>, String> {
    let window = web_sys::window().ok_or("The browser window is unavailable.")?;
    let response = wasm_bindgen_futures::JsFuture::from(window.fetch_with_str(url))
        .await
        .map_err(|error| format!("Download failed. {}", audio_error(error)))?
        .dyn_into::<Response>()
        .map_err(audio_error)?;
    if !response.ok() {
        return Err(format!("Download failed. HTTP {}.", response.status()));
    }
    let buffer =
        wasm_bindgen_futures::JsFuture::from(response.array_buffer().map_err(audio_error)?)
            .await
            .map_err(audio_error)?;
    let bytes = js_sys::Uint8Array::new(&buffer);
    if bytes.length() as usize > scrupulous_studio_doc::MAX_FILE_BYTES {
        return Err("The downloaded document exceeds the file size limit.".into());
    }
    Ok(bytes.to_vec())
}

async fn import_library_folder() -> Result<Option<Vec<LibraryStoredFile>>, String> {
    use wasm_bindgen_futures::JsFuture;
    let document = web_sys::window()
        .and_then(|window| window.document())
        .ok_or("The browser document is unavailable.")?;
    let input = document
        .create_element("input")
        .map_err(audio_error)?
        .dyn_into::<web_sys::HtmlInputElement>()
        .map_err(|error| audio_error(error.into()))?;
    input.set_type("file");
    input
        .set_attribute("webkitdirectory", "")
        .map_err(audio_error)?;
    input.set_hidden(true);
    let body = document
        .body()
        .ok_or("The browser document body is unavailable.")?;
    body.append_child(&input).map_err(audio_error)?;
    let picked = js_sys::Promise::new(&mut |resolve, _| {
        input.set_onchange(Some(&resolve));
        input.set_oncancel(Some(&resolve));
    });
    if let Err(error) = input.show_picker() {
        input.remove();
        return Err(format!("Could not select a folder. {}", audio_error(error)));
    }
    let outcome = JsFuture::from(picked).await;
    let selected = input.files();
    input.set_onchange(None);
    input.set_oncancel(None);
    input.remove();
    outcome.map_err(audio_error)?;
    let Some(selected) = selected.filter(|files| files.length() > 0) else {
        return Ok(None);
    };
    let catalog = library_files();
    let mut files = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for file in (0..selected.length()).filter_map(|index| selected.item(index)) {
        let name = file.name();
        let Some(known) = catalog
            .iter()
            .find(|known| known.path.rsplit('/').next() == Some(name.as_str()))
        else {
            continue;
        };
        if !seen.insert(known.path.clone()) {
            continue;
        }
        if file.size() > scrupulous_studio_doc::MAX_FILE_BYTES as f64 {
            return Err(format!("{} exceeds the file size limit.", name));
        }
        let buffer = JsFuture::from(file.array_buffer())
            .await
            .map_err(audio_error)?;
        files.push(LibraryStoredFile {
            path: known.path.clone(),
            bytes: js_sys::Uint8Array::new(&buffer).to_vec(),
        });
    }
    Ok(Some(files))
}

async fn run_library_request(request: LibraryRequest) -> Result<LibraryResponse, String> {
    match request.operation {
        LibraryOperation::CheckUpdates => {
            let tree = parse_library_tree(&download_library_document(LIBRARY_TREE_URL).await?)?;
            Ok(LibraryResponse::Checked(tree))
        }
        LibraryOperation::Download(files) => {
            let tree = parse_library_tree(&download_library_document(LIBRARY_TREE_URL).await?)?;
            let mut saved = Vec::new();
            let mut errors = Vec::new();
            for file in files {
                let result: Result<LibraryStoredFile, String> = async {
                    let sha = tree.get(&file.path).ok_or("File is missing from GitHub.")?;
                    let bytes = download_library_document(&file.url).await?;
                    if library_blob_hash(&bytes) != *sha {
                        return Err("GitHub changed during the download. Please retry.".into());
                    }
                    validate_library_file(&file.path, &bytes)?;
                    let stored = LibraryStoredFile {
                        path: file.path.clone(),
                        bytes,
                    };
                    save_library_storage(&stored).await?;
                    Ok(stored)
                }
                .await;
                match result {
                    Ok(file) => saved.push(file),
                    Err(error) => errors.push(format!("{}: {error}", file.path)),
                }
            }
            Ok(LibraryResponse::Downloaded {
                files: saved,
                errors,
            })
        }
        LibraryOperation::ImportFolder => {
            let Some(files) = import_library_folder().await? else {
                return Ok(LibraryResponse::Cancelled);
            };
            let mut saved = Vec::new();
            let mut errors = Vec::new();
            for file in files {
                let result = match validate_library_file(&file.path, &file.bytes) {
                    Ok(()) => save_library_storage(&file).await,
                    Err(error) => Err(error),
                };
                match result {
                    Ok(()) => saved.push(file),
                    Err(error) => errors.push(format!("{}: {error}", file.path)),
                }
            }
            if saved.is_empty() && errors.is_empty() {
                errors.push("No catalog documents were found in the selected folder.".into());
            }
            Ok(LibraryResponse::Imported {
                files: saved,
                errors,
            })
        }
    }
}

async fn load_audio_buffer(context: &AudioContext, file: &str) -> Result<AudioBuffer, String> {
    let window =
        web_sys::window().ok_or_else(|| "the browser window is unavailable".to_string())?;
    let document = window
        .document()
        .ok_or_else(|| "the browser document is unavailable".to_string())?;
    let page_url = document.url().map_err(audio_error)?;
    let url = web_sys::Url::new_with_base(file, &page_url)
        .map_err(audio_error)?
        .href();
    let response = wasm_bindgen_futures::JsFuture::from(window.fetch_with_str(&url))
        .await
        .map_err(audio_error)?
        .dyn_into::<Response>()
        .map_err(audio_error)?;
    if !response.ok() {
        return Err(format!("{file} returned HTTP {}", response.status()));
    }
    let bytes = wasm_bindgen_futures::JsFuture::from(response.array_buffer().map_err(audio_error)?)
        .await
        .map_err(audio_error)?
        .dyn_into::<js_sys::ArrayBuffer>()
        .map_err(audio_error)?;
    let decoded = context.decode_audio_data(&bytes).map_err(audio_error)?;
    wasm_bindgen_futures::JsFuture::from(decoded)
        .await
        .map_err(audio_error)?
        .dyn_into::<AudioBuffer>()
        .map_err(audio_error)
}

fn play_typewriter_sound(
    context: &AudioContext,
    buffer: &AudioBuffer,
    gain: &GainNode,
) -> Result<AudioBufferSourceNode, String> {
    let source = context.create_buffer_source().map_err(audio_error)?;
    source.set_buffer(Some(buffer));
    source
        .unchecked_ref::<AudioNode>()
        .connect_with_audio_node(gain.unchecked_ref())
        .map_err(audio_error)?;
    source.start().map_err(audio_error)?;
    Ok(source)
}

fn play_musical_note(
    context: &AudioContext,
    buffer: &AudioBuffer,
    gain: &GainNode,
    note: MusicalNote,
) -> Result<AudioBufferSourceNode, String> {
    let source: AudioBufferSourceNode = context.create_buffer_source().map_err(audio_error)?;
    source.set_buffer(Some(buffer));
    source
        .unchecked_ref::<AudioNode>()
        .connect_with_audio_node(gain.unchecked_ref())
        .map_err(audio_error)?;
    let offset = f64::from(note.midi_number().saturating_sub(26)) * 0.5;
    source
        .start_with_when_and_grain_offset_and_grain_duration(0.0, offset, 0.5)
        .map_err(audio_error)?;
    Ok(source)
}

impl Drop for WebAmbientAudio {
    fn drop(&mut self) {
        for track in &self.tracks {
            let _ = track.media.pause();
        }
        let _ = self.context.close();
    }
}

fn set_audio_gain(node: &GainNode, value: f32) {
    let gain = node.gain();
    if (gain.value() - value).abs() > 0.001 {
        gain.set_value(value);
    }
}

fn audio_error(error: JsValue) -> String {
    format!("{error:?}")
}

fn watch_audio_promise(
    promise: js_sys::Promise,
    error_prefix: &'static str,
    tx: Sender<WebMsg>,
    ctx: egui::Context,
) {
    wasm_bindgen_futures::spawn_local(async move {
        if let Err(error) = wasm_bindgen_futures::JsFuture::from(promise).await {
            let message = format!("{error_prefix}: {error:?}");
            let _ = tx.send(WebMsg::AmbientAudioError(message));
            ctx.request_repaint();
        }
    });
}

struct ActiveRasterPdfExport {
    mode: RasterPdfMode,
    filename: String,
    stage: RasterPdfExportStage,
}

enum RasterPdfExportStage {
    Preparing {
        document: Box<Document>,
        options: PdfExportOptions,
    },
    Rendering(Box<RasterPdfExport>),
}

pub struct WebApp {
    app: ScriptApp,
    ambient_audio: Option<WebAmbientAudio>,
    ambient_audio_error: Option<String>,
    tx: Sender<WebMsg>,
    rx: Receiver<WebMsg>,
    pending: Option<FileAction>,
    pdf_import: Option<WebPdfImport>,
    pdf_review: Option<WebPdfImportReview>,
    raster_pdf_export: Option<ActiveRasterPdfExport>,
    last_autosave: web_time::Instant,
    saved_appearance: Appearance,
    saved_toolbar_icon_color: ToolbarIconColor,
}

impl WebApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let saved_appearance = local_storage_get(STORAGE_APPEARANCE)
            .and_then(|json| serde_json::from_str::<Appearance>(&json).ok())
            .unwrap_or_else(|| Appearance {
                mode: match local_storage_get(STORAGE_THEME).as_deref() {
                    Some("Dark") => ThemeMode::Dark,
                    Some("Light") => ThemeMode::Light,
                    _ => ThemeMode::default(),
                },
                ..Appearance::default()
            });

        ScriptApp::configure_theme(&cc.egui_ctx, saved_appearance.mode);

        let recovered_session = local_storage_get(STORAGE_DOC)
            .and_then(|json| serde_json::from_str::<Document>(&json).ok())
            .and_then(|doc| Session::new(doc).ok());

        let mut app = recovered_session.map_or_else(ScriptApp::without_document, ScriptApp::new);
        app.view = View::Home;
        app.set_table_read_supported(false);
        if let Some(json) = local_storage_get(STORAGE_TRANSCRIPTION_BOOKMARKS) {
            app.restore_transcription_bookmarks(&json);
        }
        app.set_appearance(&cc.egui_ctx, saved_appearance.clone());
        let saved_toolbar_icon_color = local_storage_get(STORAGE_TOOLBAR_ICON_COLOR)
            .and_then(|json| serde_json::from_str::<ToolbarIconColor>(&json).ok())
            .unwrap_or_default();
        app.toolbar_icon_color = saved_toolbar_icon_color;

        let (tx, rx) = channel();
        app.begin_library_restore();
        {
            let tx = tx.clone();
            let ctx = cc.egui_ctx.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let result = restore_library_storage().await;
                let _ = tx.send(WebMsg::LibraryRestored(result));
                ctx.request_repaint();
            });
        }

        Self {
            app,
            ambient_audio: None,
            ambient_audio_error: None,
            tx,
            rx,
            pending: None,
            pdf_import: None,
            pdf_review: None,
            raster_pdf_export: None,
            last_autosave: web_time::Instant::now(),
            saved_appearance,
            saved_toolbar_icon_color,
        }
    }

    fn sync_ambient_audio(&mut self, ctx: &egui::Context, user_gesture: bool) {
        let settings = self.app.soundscapes;
        let typewriter_preview = self.app.typewriter_settings_open;
        let typewriter = TypewriterAudioSettings {
            enabled: self.app.typewriter_active() && self.app.typewriter.sounds,
            volume: self.app.typewriter.volume,
        };
        let typewriter_audio_requested =
            typewriter.volume > 0.0 && (typewriter.enabled || typewriter_preview);
        if !settings.enabled {
            self.app.soundscapes_audio_status = None;
        }
        if !typewriter_audio_requested {
            self.app.typewriter_audio_status = None;
        }

        let has_selected_track = [
            (settings.rain_enabled, settings.rain_volume),
            (settings.cafe_enabled, settings.cafe_volume),
            (settings.fire_enabled, settings.fire_volume),
            (settings.thunder_enabled, settings.thunder_volume),
            (settings.wind_enabled, settings.wind_volume),
        ]
        .into_iter()
        .any(|(enabled, volume)| enabled && volume > 0.0);
        let has_musical_keys = settings.musical_keys_active();
        let ambient_audio_requested = settings.enabled
            && settings.master_volume > 0.0
            && (has_selected_track || has_musical_keys);
        if !ambient_audio_requested && !typewriter_audio_requested {
            self.ambient_audio_error = None;
        }
        let should_initialize = (ambient_audio_requested || typewriter_audio_requested)
            && self.ambient_audio.is_none()
            && self.ambient_audio_error.is_none();

        if should_initialize {
            match WebAmbientAudio::new(ctx, &self.tx) {
                Ok(audio) => self.ambient_audio = Some(audio),
                Err(error) => {
                    let message = format!("Audio unavailable: {error}");
                    self.ambient_audio_error = Some(message.clone());
                    if ambient_audio_requested {
                        self.app.soundscapes_audio_status = Some(message.clone());
                    }
                    if typewriter_audio_requested {
                        self.app.typewriter_audio_status = Some(message);
                    }
                }
            }
        }

        let typewriter_sounds = self.app.take_typewriter_sounds();
        let notes = self.app.take_musical_notes();
        let result = self.ambient_audio.as_mut().map(|audio| {
            audio.update(
                settings,
                typewriter,
                typewriter_preview,
                typewriter_sounds,
                self.app.typing_occurred,
                user_gesture,
                notes,
                &self.tx,
                ctx,
            )
        });
        if let Some(result) = result {
            match result {
                Ok(is_playing) if is_playing => {
                    ctx.request_repaint_after(web_time::Duration::from_millis(33));
                }
                Ok(_) => {}
                Err(error) => {
                    let message = if error.starts_with("Audio unavailable:") {
                        error
                    } else {
                        format!("Audio unavailable: {error}")
                    };
                    self.ambient_audio = None;
                    self.ambient_audio_error = Some(message.clone());
                    if ambient_audio_requested {
                        self.app.soundscapes_audio_status = Some(message.clone());
                    }
                    if typewriter_audio_requested {
                        self.app.typewriter_audio_status = Some(message);
                    }
                }
            }
        }
    }

    fn open_transcription_folder(&mut self, ctx: &egui::Context) {
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        self.app.begin_transcription_load();
        wasm_bindgen_futures::spawn_local(async move {
            let result = read_transcription_folder()
                .await
                .map_err(|error| format!("Could not open the library folder — {error:?}"));
            let _ = tx.send(WebMsg::TranscriptionFolderOpened(result));
            ctx.request_repaint();
        });
    }

    fn open_file_dialog(&self, ctx: &egui::Context) {
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let handle = rfd::AsyncFileDialog::new()
                .set_title("Open Document")
                .add_filter(
                    "All Supported Files",
                    scrupulous_switcher::ALL_SUPPORTED_EXTENSIONS,
                )
                .add_filter(
                    "Scrupulous Project Workspace (*.scrupulous-project)",
                    &["scrupulous-project"],
                )
                .add_filter("Scrupulous Document (*.scrupulous)", &["scrupulous"])
                .add_filter(
                    "Scrupulous Pitch Deck (*.scrupulous-deck)",
                    &["scrupulous-deck"],
                )
                .add_filter(
                    "Scrupulous Storyboard (*.scrupulous-board)",
                    &["scrupulous-board"],
                )
                .add_filter(
                    "Scrupulous Subtitles (*.scrupulous-subs)",
                    &["scrupulous-subs"],
                )
                .add_filter("Fade In (*.fadein)", &["fadein"])
                .add_filter("FDX Screenplay (*.fdx, *.fdr)", &["fdx", "fdr"])
                .add_filter("Open Screenwriting Format (*.xml)", &["xml"])
                .add_filter("Fountain (*.fountain)", &["fountain"])
                .add_filter("Scruple Modern Screenplay (.scrupule)", &["scrupule"])
                .add_filter(
                    "Timed Text Subtitles",
                    scrupulous_switcher::subtitle::SUPPORTED_TEXT_EXTENSIONS,
                )
                .add_filter("Trelby (*.trelby)", &["trelby"])
                .add_filter("Screenplay PDF (*.pdf)", &["pdf"])
                .add_filter("Screenplay PNG image (*.png)", &["png"])
                .add_filter("Comic Book Archive (*.cbz)", &["cbz"])
                .add_filter("Word (*.docx)", &["docx"])
                .add_filter("AbiWord (*.abw)", &["abw"])
                .add_filter("OpenDocument Text (*.odt)", &["odt"])
                .add_filter("WriterDuet (*.wdz)", &["wdz"])
                .pick_file()
                .await;

            if let Some(file) = handle {
                let name = file.file_name();
                if scrupulous_switcher::extension(std::path::Path::new(&name)) == "pdf" {
                    let _ = tx.send(WebMsg::PdfFileOpened {
                        name,
                        file: file.inner().clone(),
                    });
                } else {
                    let bytes = file.read().await;
                    let _ = tx.send(WebMsg::FileOpened { name, bytes });
                }
                ctx.request_repaint();
            }
        });
    }

    fn start_pdf_import(&mut self, ctx: &egui::Context, name: String, file: web_sys::File) {
        self.pdf_import.take();
        self.pdf_review = None;

        let Some(document) = web_sys::window().and_then(|window| window.document()) else {
            self.app.error = Some("The browser document is unavailable".into());
            return;
        };
        let page_url = match document.url() {
            Ok(url) => url,
            Err(error) => {
                self.app.error = Some(format!("Could not locate the PDF worker: {error:?}"));
                return;
            }
        };
        let worker_url = match web_sys::Url::new_with_base("pdf-import-worker.js", &page_url) {
            Ok(url) => url.href(),
            Err(error) => {
                self.app.error = Some(format!("Could not locate the PDF worker: {error:?}"));
                return;
            }
        };
        let options = WorkerOptions::new();
        options.set_type(WorkerType::Module);
        let worker = match Worker::new_with_options(&worker_url, &options) {
            Ok(worker) => worker,
            Err(error) => {
                self.app.error = Some(format!("Could not start the PDF import worker: {error:?}"));
                return;
            }
        };

        let tx = self.tx.clone();
        let repaint = ctx.clone();
        let onmessage = Closure::wrap(Box::new(move |event: MessageEvent| {
            let data = event.data();
            let get_string = |key: &str| {
                js_sys::Reflect::get(&data, &JsValue::from_str(key))
                    .ok()
                    .and_then(|value| value.as_string())
            };
            match get_string("kind").as_deref() {
                Some("progress") => {
                    let Some(json) = get_string("snapshot") else {
                        let _ = tx.send(WebMsg::PdfImportFailed(
                            "The PDF worker sent an invalid progress update".into(),
                        ));
                        repaint.request_repaint();
                        return;
                    };
                    let snapshot = match serde_json::from_str::<PdfImportSnapshot>(&json) {
                        Ok(snapshot) => snapshot,
                        Err(error) => {
                            let _ = tx.send(WebMsg::PdfImportFailed(format!(
                                "Could not read PDF import progress: {error}"
                            )));
                            repaint.request_repaint();
                            return;
                        }
                    };
                    let image_pixels = js_sys::Reflect::get(&data, &JsValue::from_str("pixels"))
                        .ok()
                        .filter(|value| !value.is_null() && !value.is_undefined())
                        .map(|buffer| js_sys::Uint8Array::new(&buffer).to_vec());
                    let _ = tx.send(WebMsg::PdfImportProgress {
                        snapshot,
                        image_pixels,
                    });
                }
                Some("done") => {
                    let result = get_string("result")
                        .ok_or_else(|| "The PDF worker returned no import result".to_string())
                        .and_then(|json| {
                            serde_json::from_str::<PdfWorkerCompletion>(&json)
                                .map(|completion| (completion.document, completion.pages))
                                .map_err(|error| format!("Could not read imported PDF: {error}"))
                        });
                    let _ = tx.send(WebMsg::PdfImportFinished(result));
                }
                Some("error") => {
                    let _ = tx.send(WebMsg::PdfImportFailed(
                        get_string("message").unwrap_or_else(|| "PDF import failed".into()),
                    ));
                }
                _ => {
                    let _ = tx.send(WebMsg::PdfImportFailed(
                        "The PDF worker sent an unknown response".into(),
                    ));
                }
            }
            repaint.request_repaint();
        }) as Box<dyn FnMut(MessageEvent)>);
        worker.set_onmessage(Some(onmessage.as_ref().unchecked_ref()));

        let tx = self.tx.clone();
        let repaint = ctx.clone();
        let onerror = Closure::wrap(Box::new(move |event: ErrorEvent| {
            let message = event.message();
            let _ = tx.send(WebMsg::PdfImportFailed(if message.is_empty() {
                "The PDF import worker stopped unexpectedly".into()
            } else {
                message
            }));
            repaint.request_repaint();
        }) as Box<dyn FnMut(ErrorEvent)>);
        worker.set_onerror(Some(onerror.as_ref().unchecked_ref()));

        let preview = PdfImportPreview::new(name.clone());
        let preferences = match serde_json::to_string(&self.app.writer_preferences) {
            Ok(preferences) => preferences,
            Err(error) => {
                worker.terminate();
                self.app.error = Some(format!("Could not prepare PDF import: {error}"));
                return;
            }
        };
        self.pdf_import = Some(WebPdfImport {
            name,
            worker,
            _onmessage: onmessage,
            _onerror: onerror,
            preview,
        });
        if let Some(active) = self.pdf_import.as_mut() {
            let payload = js_sys::Object::new();
            let _ = js_sys::Reflect::set(&payload, &"file".into(), file.as_ref());
            let _ = js_sys::Reflect::set(
                &payload,
                &"preferences".into(),
                &JsValue::from_str(&preferences),
            );
            if let Err(error) = active.worker.post_message(payload.as_ref()) {
                self.pdf_import.take();
                self.app.error = Some(format!("Could not send the PDF to the worker: {error:?}"));
            }
        }
    }

    fn cancel_pdf_import(&mut self) {
        if self.pdf_import.take().is_some() {
            self.app.status = "PDF import cancelled".into();
        }
    }

    fn open_pitch_deck_image_dialog(&self, ctx: &egui::Context, slide: u64, background: bool) {
        let document = self.app.active_document;
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let handle = rfd::AsyncFileDialog::new()
                .set_title(if background {
                    "Choose Pitch Deck Background Image"
                } else {
                    "Add Pitch Deck Photo"
                })
                .add_filter("PNG or JPEG image", &["png", "jpg", "jpeg"])
                .pick_file()
                .await;
            if let Some(file) = handle {
                let bytes = file.read().await;
                let _ = tx.send(WebMsg::PitchDeckImageOpened {
                    document,
                    slide,
                    background,
                    bytes,
                });
                ctx.request_repaint();
            }
        });
    }

    fn open_storyboard_svg_dialog(&self, ctx: &egui::Context) {
        let document = self.app.active_document;
        let Some(shot) = self.app.active_storyboard_shot() else {
            return;
        };
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let handle = rfd::AsyncFileDialog::new()
                .set_title("Import SVG Drawing")
                .add_filter("SVG image", &["svg"])
                .pick_file()
                .await;
            if let Some(file) = handle {
                let bytes = file.read().await;
                let _ = tx.send(WebMsg::StoryboardSvgOpened {
                    document,
                    shot,
                    bytes,
                });
                ctx.request_repaint();
            }
        });
    }

    fn download_active_script(&mut self, ext: &str, export: bool) {
        let title = self.app.session.document.title_page.title.trim();
        let base_name = if title.is_empty() {
            match self.app.session.document.kind {
                scrupulous_studio_doc::DocumentKind::PitchDeck => "Pitch Deck",
                scrupulous_studio_doc::DocumentKind::Storyboard => "Storyboard",
                scrupulous_studio_doc::DocumentKind::Novel => "Novel",
                scrupulous_studio_doc::DocumentKind::AcademicWriting => "Academic Paper",
                _ => "Screenplay",
            }
        } else {
            title
        };
        let filename = format!("{base_name}.{ext}");
        let path = std::path::Path::new(&filename);

        // Filename-based exports apply the writer's typography preference. Save calls the
        // suffix-based serializer directly and checkpoints after dispatch.
        let encoded = if export {
            scrupulous_switcher::encode_export(path, &self.app.session.document)
        } else {
            scrupulous_switcher::encode(path, &self.app.session.document)
        };
        match encoded {
            Ok(bytes) => {
                let mime = match ext {
                    "scrupulous"
                    | "scrupulous-deck"
                    | "scrupulous-board"
                    | "scrupulous-subs"
                    | "scrupulous-recovery" => "application/octet-stream",
                    "fdx" | "xml" => "application/xml",
                    "fountain" | "txt" | "srt" | "ass" | "ssa" => "text/plain; charset=utf-8",
                    "vtt" => "text/vtt; charset=utf-8",
                    "typ" => "text/plain; charset=utf-8",
                    "pdf" => "application/pdf",
                    "epub" => "application/epub+zip",
                    "fb2" => "application/xml; charset=utf-8",
                    "wdz" => "application/zip",
                    "html" | "htm" => "text/html; charset=utf-8",
                    "tex" => "application/x-tex",
                    "adoc" | "asciidoc" => "text/asciidoc; charset=utf-8",
                    "md" | "markdown" => "text/markdown; charset=utf-8",
                    "rtf" => "application/rtf",
                    "docx" => {
                        "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
                    }
                    "abw" => "application/x-abiword",
                    "odt" => "application/vnd.oasis.opendocument.text",
                    _ => "application/json",
                };
                if let Err(e) = trigger_download(&filename, &bytes, mime) {
                    self.app.error = Some(format!("Download failed: {e:?}"));
                } else {
                    if !export {
                        if let Err(error) = self.app.sync_current() {
                            self.app.error = Some(error);
                            return;
                        }
                        self.app.session.checkpoint();
                        self.app.checkpoint_script();
                    }
                    self.app.status = format!("Downloaded {filename}");
                }
            }
            Err(e) => {
                self.app.error = Some(format!("Could not serialize document: {e}"));
            }
        }
    }

    fn download_project_workspace(&mut self) {
        if let Err(error) = self.app.sync_current() {
            self.app.error = Some(error);
            return;
        }
        let filename = "workspace.scrupulous-project";
        match scrupulous_studio_engine::library::encode(&self.app.library) {
            Ok(bytes) => {
                if let Err(error) = trigger_download(filename, &bytes, "application/octet-stream") {
                    self.app.error = Some(format!("Download failed: {error:?}"));
                } else {
                    self.app.checkpoint_library();
                    self.app.status = format!("Downloaded {filename}");
                }
            }
            Err(error) => self.app.error = Some(error.to_string()),
        }
    }

    fn export_format(&mut self, format: ExportFormat) {
        if !format.supports_document_kind(self.app.session.document.kind) {
            self.app.error = Some(format!(
                "{} export is not supported for {} documents.",
                format.label(),
                self.app.session.document.kind.label()
            ));
            return;
        }
        if format == ExportFormat::Png {
            let document = &self.app.session.document;
            let mut stem = document
                .title_page
                .title
                .chars()
                .map(|character| {
                    if character.is_control() || matches!(character, '/' | '\\' | ':') {
                        '_'
                    } else {
                        character
                    }
                })
                .take(100)
                .collect::<String>();
            stem = stem.trim().to_owned();
            if stem.is_empty() {
                stem = "Screenplay".into();
            }
            let has_title_page = document.include_title_page;
            let pages = match scrupulous_studio_ui::snapshot::render_document_png_pages(document) {
                Ok(pages) => pages,
                Err(error) => {
                    self.app.error = Some(format!("Could not render PNG pages: {error}"));
                    return;
                }
            };
            for (index, bytes) in pages.iter().enumerate() {
                let page_name = if has_title_page && index == 0 {
                    format!("{stem} - Title Page.png")
                } else {
                    let number = if has_title_page { index } else { index + 1 };
                    format!("{stem} - Page {number:03}.png")
                };
                if let Err(error) = trigger_download(&page_name, bytes, "image/png") {
                    self.app.error = Some(format!("PNG export download failed: {error:?}"));
                    return;
                }
            }
            self.app.status = format!("Exported {} PNG page image(s)", pages.len());
            return;
        }
        if format == ExportFormat::Cbz {
            let document = &self.app.session.document;
            let pages = match scrupulous_studio_ui::snapshot::render_document_png_pages(document) {
                Ok(pages) => pages,
                Err(error) => {
                    self.app.error = Some(format!("Could not render CBZ pages: {error}"));
                    return;
                }
            };
            let title = document.title_page.title.trim();
            let filename = if title.is_empty() {
                format.default_filename().to_owned()
            } else {
                format!("{title}.cbz")
            };
            match scrupulous_switcher::cbz::write_webp_pages(&pages) {
                Ok(bytes) => {
                    if let Err(error) =
                        trigger_download(&filename, &bytes, "application/vnd.comicbook+zip")
                    {
                        self.app.error = Some(format!("CBZ export download failed: {error:?}"));
                    } else {
                        self.app.status = format!(
                            "Exported {} compressed WebP page image(s) as {filename}",
                            pages.len()
                        );
                    }
                }
                Err(error) => self.app.error = Some(format!("Could not export CBZ: {error}")),
            }
            return;
        }
        if format == ExportFormat::ZipSvg {
            let document = &self.app.session.document;
            let filename_stem = self
                .app
                .session
                .path
                .as_deref()
                .and_then(std::path::Path::file_stem)
                .map(|stem| stem.to_string_lossy().into_owned());
            let script_name = scrupulous_switcher::page_images_zip::script_name(
                filename_stem.as_deref(),
                &document.title_page.title,
            );
            let filename = format!("{script_name}.zip");
            match scrupulous_switcher::page_images_zip::write_svg_pages(document, &script_name) {
                Ok(bytes) => {
                    if let Err(error) = trigger_download(&filename, &bytes, "application/zip") {
                        self.app.error = Some(format!("SVG page ZIP download failed: {error:?}"));
                    } else {
                        self.app.status = format!("Exported SVG page images as {filename}");
                    }
                }
                Err(error) => {
                    self.app.error = Some(format!("Could not export SVG page ZIP: {error}"));
                }
            }
            return;
        }
        if let Some(image_format) = format.page_image_archive_format() {
            let document = &self.app.session.document;
            let filename_stem = self
                .app
                .session
                .path
                .as_deref()
                .and_then(std::path::Path::file_stem)
                .map(|stem| stem.to_string_lossy().into_owned());
            let script_name = scrupulous_switcher::page_images_zip::script_name(
                filename_stem.as_deref(),
                &document.title_page.title,
            );
            let filename = format!("{script_name}.zip");
            let pages = match scrupulous_studio_ui::snapshot::render_document_png_pages(document) {
                Ok(pages) => pages,
                Err(error) => {
                    self.app.error = Some(format!("Could not render page images: {error}"));
                    return;
                }
            };
            match scrupulous_switcher::page_images_zip::write_pages(
                &pages,
                &script_name,
                image_format,
            ) {
                Ok(bytes) => {
                    if let Err(error) = trigger_download(&filename, &bytes, "application/zip") {
                        self.app.error = Some(format!("Page-image ZIP download failed: {error:?}"));
                    } else {
                        self.app.status = format!(
                            "Exported {} {} page image(s) as {filename}",
                            pages.len(),
                            image_format.extension().to_ascii_uppercase()
                        );
                    }
                }
                Err(error) => {
                    self.app.error = Some(format!("Could not export page-image ZIP: {error}"));
                }
            }
            return;
        }
        if self
            .app
            .writer_preferences
            .show_export_options_before_saving
        {
            if format == ExportFormat::Pdf {
                self.app.open_pdf_export_options();
                return;
            }
            let Some(options) = self.app.take_export_options(format) else {
                self.app.open_export_options(format);
                return;
            };
            self.export_format_with_options(format, &options);
            return;
        }
        if let Some(options) = self.app.take_export_options(format) {
            self.export_format_with_options(format, &options);
            return;
        }
        self.export_format_with_options(
            format,
            &scrupulous_switcher::DocumentExportOptions::default(),
        );
    }

    fn export_format_with_options(
        &mut self,
        format: ExportFormat,
        options: &scrupulous_switcher::DocumentExportOptions,
    ) {
        let title = self.app.session.document.title_page.title.trim();
        let filename = if title.is_empty() {
            if self.app.session.document.kind.is_long_form() {
                format!(
                    "{}.{}",
                    self.app.session.document.kind.label(),
                    format.extension()
                )
            } else {
                format.default_filename().to_owned()
            }
        } else {
            format!("{title}.{}", format.extension())
        };
        let encoded = scrupulous_switcher::encode_format_with_options(
            format,
            &self.app.session.document,
            options,
        );
        match encoded {
            Ok(bytes) => {
                // The format selected above determines the bytes. The MIME type describes
                // those bytes to the browser and is independent of the download filename.
                let mime = match format {
                    ExportFormat::Pdf => "application/pdf",
                    ExportFormat::Fountain
                    | ExportFormat::SimplifiedFountain
                    | ExportFormat::FormattedText
                    | ExportFormat::UnformattedText => "text/plain",
                    ExportFormat::Ebook => "application/epub+zip",
                    ExportFormat::Fb2 => "application/xml; charset=utf-8",
                    ExportFormat::WriterDuet => "application/zip",
                    ExportFormat::Latex => "application/x-tex",
                    ExportFormat::Typst => "text/plain; charset=utf-8",
                    ExportFormat::AsciiDoc => "text/asciidoc; charset=utf-8",
                    ExportFormat::Org => "text/org; charset=utf-8",
                    ExportFormat::ReStructuredText => "text/x-rst; charset=utf-8",
                    ExportFormat::SubRip
                    | ExportFormat::AdvancedSubStationAlpha
                    | ExportFormat::SubStationAlpha => "text/plain; charset=utf-8",
                    ExportFormat::WebVtt => "text/vtt; charset=utf-8",
                    ExportFormat::Markdown => "text/markdown; charset=utf-8",
                    ExportFormat::Scruple => "application/x-scruple; charset=utf-8",
                    ExportFormat::Html => "text/html; charset=utf-8",
                    ExportFormat::Dita => "application/dita+xml; charset=utf-8",
                    ExportFormat::RichText | ExportFormat::Scrivener => "application/rtf",
                    ExportFormat::Docx => {
                        "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
                    }
                    ExportFormat::AbiWord => "application/x-abiword",
                    ExportFormat::OpenDocumentText => "application/vnd.oasis.opendocument.text",
                    _ => "application/octet-stream",
                };
                if let Err(e) = trigger_download(&filename, &bytes, mime) {
                    self.app.error = Some(format!("Export download failed: {e:?}"));
                } else {
                    self.app.status = format!("Exported {filename}");
                }
            }
            Err(e) => {
                self.app.error = Some(format!("Export failed: {e}"));
            }
        }
    }

    fn request(&mut self, action: FileAction, ctx: &egui::Context) {
        let needs_prompt = if action == FileAction::CloseDocument {
            self.app.has_document() && self.app.session.dirty() && !self.app.is_workspace_empty()
        } else {
            matches!(
                action,
                FileAction::New
                    | FileAction::NewNovel
                    | FileAction::NewAcademicWriting
                    | FileAction::NewMultiCamSitcom
                    | FileAction::NewStoryboard
                    | FileAction::NewPitchDeck
                    | FileAction::NewSubtitles
                    | FileAction::Sample
                    | FileAction::Open
            ) && self.app.unsaved()
        };

        if needs_prompt {
            self.pending = Some(action);
        } else {
            self.perform(action, ctx);
        }
    }

    fn perform(&mut self, action: FileAction, ctx: &egui::Context) {
        match action {
            FileAction::New => {
                if self.app.adopt_session(Session::blank()) {
                    self.app.status = "New screenplay".into();
                }
            }
            FileAction::NewNovel => {
                if self.app.adopt_session(Session::blank_novel()) {
                    self.app.status = "New novel".into();
                }
            }
            FileAction::NewAcademicWriting => {
                if self.app.adopt_session(Session::blank_academic_writing()) {
                    self.app.status = "New Academic Writing document".into();
                }
            }
            FileAction::NewStoryboard => {
                if self.app.adopt_session(Session::blank_storyboard()) {
                    self.app.status = "New Storyboard".into();
                }
            }
            FileAction::NewPitchDeck => {
                if self.app.adopt_session(Session::blank_pitch_deck()) {
                    self.app.status = "New Pitch Deck".into();
                }
            }
            FileAction::OpenTranscriptionFolder => self.open_transcription_folder(ctx),
            FileAction::ReloadTranscriptionFolder => {}
            FileAction::ExportTranscriptionResults => {
                if let Some(csv) = self.app.transcription_results_csv() {
                    let message = match trigger_download(
                        "library-search.csv",
                        csv.as_bytes(),
                        "text/csv;charset=utf-8",
                    ) {
                        Ok(()) => "Downloaded library-search.csv".into(),
                        Err(error) => format!("Could not export search results — {error:?}"),
                    };
                    self.app.transcription_feedback(message);
                }
            }
            FileAction::NewSubtitles => {
                if self.app.adopt_session(Session::blank_subtitles()) {
                    self.app.status = "New Subtitle Track".into();
                }
            }
            FileAction::AddPitchDeckPhoto(slide) => {
                self.open_pitch_deck_image_dialog(ctx, slide, false)
            }
            FileAction::SetPitchDeckBackgroundImage(slide) => {
                self.open_pitch_deck_image_dialog(ctx, slide, true)
            }
            FileAction::NewMultiCamSitcom => {
                if self.app.adopt_session(Session::blank_multi_cam_sitcom()) {
                    self.app.status = "New Multi-Cam Sitcom".into();
                }
            }
            FileAction::Sample => match Session::sample() {
                Ok(s) => {
                    if self.app.adopt_session(s) {
                        self.app.status = "Turning Over a New Leaf · sample screenplay".into();
                    }
                }
                Err(e) => self.app.error = Some(e.to_string()),
            },
            FileAction::Open => {
                self.open_file_dialog(ctx);
            }
            FileAction::Save => match self.app.writer_preferences.default_save_format {
                scrupulous_studio_doc::DefaultSaveFormat::ScrupulousStudioProject => {
                    self.download_project_workspace();
                }
                scrupulous_studio_doc::DefaultSaveFormat::FinalDraft
                | scrupulous_studio_doc::DefaultSaveFormat::OpenScreenplay => {
                    let native_extension =
                        scrupulous_switcher::native_document_extension(&self.app.session.document);
                    if native_extension != "scrupulous"
                        || !self.app.session.document.kind.is_screenplay()
                    {
                        self.download_active_script(native_extension, false);
                    } else if self.app.writer_preferences.default_save_format
                        == scrupulous_studio_doc::DefaultSaveFormat::FinalDraft
                    {
                        self.download_active_script("fdx", false);
                    } else {
                        self.download_active_script("xml", false);
                    }
                }
            },
            FileAction::SaveAs => {
                let native_extension =
                    scrupulous_switcher::native_document_extension(&self.app.session.document);
                let default_extension = if native_extension == "scrupulous"
                    && self.app.session.document.kind.is_screenplay()
                {
                    match self.app.writer_preferences.default_save_format {
                        scrupulous_studio_doc::DefaultSaveFormat::FinalDraft => "fdx",
                        scrupulous_studio_doc::DefaultSaveFormat::OpenScreenplay => "xml",
                        scrupulous_studio_doc::DefaultSaveFormat::ScrupulousStudioProject => {
                            "scrupulous"
                        }
                    }
                } else {
                    native_extension
                };
                self.download_active_script(default_extension, false);
            }
            FileAction::Export(ext) => {
                if ext == "pdf"
                    && self
                        .app
                        .writer_preferences
                        .show_export_options_before_saving
                {
                    if !ExportFormat::Pdf.supports_document_kind(self.app.session.document.kind) {
                        self.app.error = Some(format!(
                            "{} export is not supported for {} documents.",
                            ExportFormat::Pdf.label(),
                            self.app.session.document.kind.label()
                        ));
                        return;
                    }
                    self.app.open_pdf_export_options();
                    return;
                }
                self.download_active_script(ext, true);
            }
            FileAction::ExportPdfWithOptions => {
                let Some(options) = self.app.take_pdf_export_options() else {
                    return;
                };
                let filename = self.app.pdf_export_filename();
                match scrupulous_switcher::pdf::write_with_options(
                    &self.app.session.document,
                    &options,
                ) {
                    Ok(bytes) => {
                        if let Err(error) = trigger_download(&filename, &bytes, "application/pdf") {
                            self.app.error = Some(format!("PDF download failed: {error:?}"));
                        } else {
                            self.app.status = format!("Exported {filename}");
                        }
                    }
                    Err(error) => self.app.error = Some(error.to_string()),
                }
            }
            FileAction::ExportRasterPdf(mode) => {
                self.app.open_raster_pdf_export_options(mode);
            }
            FileAction::ExportRasterPdfWithOptions(mode) => {
                let Some(options) = self.app.take_pdf_export_options() else {
                    return;
                };
                if self.raster_pdf_export.is_some() {
                    self.app.status = "A PDF export is already in progress".into();
                    return;
                }
                self.raster_pdf_export = Some(ActiveRasterPdfExport {
                    mode,
                    filename: self.app.pdf_export_filename(),
                    stage: RasterPdfExportStage::Preparing {
                        document: Box::new(self.app.session.document.clone()),
                        options,
                    },
                });
                ctx.request_repaint();
            }
            FileAction::ExportFormat(format) => {
                self.export_format(format);
            }
            FileAction::ImportStoryboardSvg => self.open_storyboard_svg_dialog(ctx),
            FileAction::ExportStoryboardSvg => match self.app.export_storyboard_svg() {
                Ok(svg) => {
                    let filename = "storyboard-drawing.svg";
                    if let Err(error) = trigger_download(filename, svg.as_bytes(), "image/svg+xml")
                    {
                        self.app.error = Some(format!("SVG download failed: {error:?}"));
                    } else {
                        self.app.status = format!("Exported {filename}");
                    }
                }
                Err(error) => self.app.error = Some(error),
            },
            FileAction::ImportFormat(_) => {
                // The browser picker carries only the filename and bytes into FileOpened.
                // Carrying the selected ImportFormat as well would let browser imports use
                // an explicit adapter for shared suffixes such as TXT, as desktop does.
                self.open_file_dialog(ctx);
            }
            FileAction::ImportSubtitleVideo => {
                self.app.error = Some(
                    "Video subtitle review requires the desktop app's built-in Rust MP4 decoder."
                        .into(),
                );
            }
            FileAction::CloseDocument => {
                if let Err(e) = self.app.close_document(false) {
                    self.app.error = Some(e);
                }
                if !self.app.unsaved() {
                    local_storage_remove(STORAGE_DOC);
                }
            }
            FileAction::OpenProject => {
                self.open_file_dialog(ctx);
            }
            FileAction::SaveProject => {
                self.download_project_workspace();
            }
            FileAction::ExportSchedule => {
                let filename = "production.csv";
                let text = if self.app.view == scrupulous_studio_ui::View::Schedule {
                    scrupulous_studio_engine::production::schedule_csv(&self.app.session.document)
                } else {
                    scrupulous_studio_engine::production::breakdown_csv(&self.app.session.document)
                };
                let _ = trigger_download(filename, text.as_bytes(), "text/csv");
                self.app.status = format!("Exported {filename}");
            }
            FileAction::ExportAppearances(format, all) => {
                let filename = format!("appearances.{format}");
                match self.app.appearance_export(format, all) {
                    Ok(bytes) => {
                        let mime = if format == "pdf" {
                            "application/pdf"
                        } else {
                            "text/plain"
                        };
                        let _ = trigger_download(&filename, &bytes, mime);
                        self.app.status = format!("Exported {filename}");
                    }
                    Err(e) => self.app.error = Some(e),
                }
            }
            FileAction::ExportGenderAnalysis => {
                let filename = "gender-analysis.pdf";
                match self.app.gender_analysis_pdf() {
                    Ok(bytes) => {
                        let _ = trigger_download(filename, &bytes, "application/pdf");
                        self.app.status = format!("Exported {filename}");
                    }
                    Err(e) => self.app.error = Some(e),
                }
            }
            FileAction::BatchWatermark => {
                let texts = self
                    .app
                    .batch_watermark_presets
                    .iter()
                    .zip([
                        "CONFIDENTIAL",
                        "DRAFT",
                        "FOR REVIEW",
                        "NOT FOR DISTRIBUTION",
                    ])
                    .filter_map(|(selected, text)| (*selected).then_some(text.to_string()))
                    .chain(
                        self.app
                            .batch_watermark_custom_enabled
                            .then(|| self.app.batch_watermark_custom.trim().to_string()),
                    )
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>();
                let recipients = self
                    .app
                    .batch_watermark_recipients
                    .lines()
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                let mut generated = true;
                for text in texts {
                    let filename = format!(
                        "{}.pdf",
                        text.to_lowercase()
                            .chars()
                            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                            .take(80)
                            .collect::<String>()
                    );
                    let options = scrupulous_switcher::pdf::PdfExportOptions::default()
                        .with_watermark_options(
                            scrupulous_switcher::pdf::WatermarkOptions::new(text)
                                .with_random_noise(self.app.batch_watermark_random_noise),
                        );
                    match scrupulous_switcher::pdf::write_with_options(
                        &self.app.session.document,
                        &options,
                    ) {
                        Ok(bytes) => {
                            let _ = trigger_download(&filename, &bytes, "application/pdf");
                        }
                        Err(e) => {
                            self.app.error = Some(e.to_string());
                            generated = false;
                            break;
                        }
                    }
                }
                if generated && !recipients.is_empty() {
                    let recipient_refs = recipients.iter().map(String::as_str).collect::<Vec<_>>();
                    let options = PdfExportOptions::default().with_watermark_options(
                        scrupulous_switcher::pdf::WatermarkOptions::new(
                            "CONFIDENTIAL - {{Recipient}}",
                        )
                        .with_random_noise(self.app.batch_watermark_random_noise),
                    );
                    match scrupulous_switcher::pdf::write_distribution_copies(
                        &self.app.session.document,
                        &options,
                        &recipient_refs,
                    ) {
                        Ok(copies) => {
                            for (index, (name, bytes)) in copies.into_iter().enumerate() {
                                let stem = name
                                    .to_lowercase()
                                    .chars()
                                    .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                                    .take(80)
                                    .collect::<String>()
                                    .trim_matches('-')
                                    .to_string();
                                let stem = if stem.is_empty() { "recipient" } else { &stem };
                                let filename = format!("{stem}-{}.pdf", index + 1);
                                let _ = trigger_download(&filename, &bytes, "application/pdf");
                            }
                        }
                        Err(error) => {
                            self.app.error = Some(error.to_string());
                            generated = false;
                        }
                    }
                }
                if generated {
                    self.app.status = "Generated batch watermark PDFs".into();
                }
            }
            FileAction::PrintTitlePage => {
                let filename = "Title Page.pdf";
                match scrupulous_switcher::pdf::write_title_page(&self.app.session.document) {
                    Ok(bytes) => {
                        let _ = trigger_download(filename, &bytes, "application/pdf");
                        self.app.status = format!("Exported {filename}");
                    }
                    Err(e) => self.app.error = Some(e.to_string()),
                }
            }
            FileAction::InsertTitleImage => {
                let tx = self.tx.clone();
                let ctx = ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    let handle = rfd::AsyncFileDialog::new()
                        .set_title("Select Title Page Image")
                        .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
                        .pick_file()
                        .await;
                    if let Some(file) = handle {
                        let bytes = file.read().await;
                        let _ = tx.send(WebMsg::FileOpened {
                            name: "__TITLE_IMAGE__".into(),
                            bytes,
                        });
                        ctx.request_repaint();
                    }
                });
            }
            FileAction::Recover => {
                if let Some(json) = local_storage_get(STORAGE_DOC) {
                    if let Ok(doc) = serde_json::from_str::<Document>(&json) {
                        if let Ok(session) = Session::new(doc) {
                            if self.app.adopt_session(session) {
                                self.app.status = "Recovered previous session".into();
                            }
                        }
                    }
                }
            }
            FileAction::AddPdfDebugCorrection
            | FileAction::BackupVault
            | FileAction::ExportMp4Video => {
                self.app.error = Some("This tool is available in the desktop app.".into());
            }
            FileAction::Quit => {}
        }
    }

    fn advance_raster_pdf_export(&mut self, ctx: &egui::Context) {
        let Some(active) = self.raster_pdf_export.take() else {
            return;
        };
        // Yield to the browser between pages so it can paint and handle input.
        let next = match active.stage {
            RasterPdfExportStage::Preparing { document, options } => {
                RasterPdfExport::new(&document, &options, active.mode)
                    .map(|export| Some(RasterPdfExportStage::Rendering(Box::new(export))))
            }
            RasterPdfExportStage::Rendering(mut export) => match export.advance() {
                Ok(true) => Ok(Some(RasterPdfExportStage::Rendering(export))),
                Ok(false) => export.finish().map(|bytes| {
                    if let Err(error) =
                        trigger_download(&active.filename, &bytes, "application/pdf")
                    {
                        self.app.error = Some(format!(
                            "{} download failed: {error:?}",
                            active.mode.label()
                        ));
                    } else {
                        self.app.status =
                            format!("Exported {} as {}", active.mode.label(), active.filename);
                    }
                    None
                }),
                Err(error) => Err(error),
            },
        };
        match next {
            Ok(Some(stage)) => {
                self.raster_pdf_export = Some(ActiveRasterPdfExport { stage, ..active });
            }
            Ok(None) => {}
            Err(error) => self.app.error = Some(error.to_string()),
        }
        ctx.request_repaint();
    }

    fn resolve_close_choice(&mut self, choice: CloseDialogChoice, ctx: &egui::Context) {
        let Some(action) = self.pending else {
            return;
        };
        match choice {
            CloseDialogChoice::Cancel => {
                self.app.close_close_dialog();
                self.pending = None;
            }
            CloseDialogChoice::Delete => {
                if action == FileAction::CloseDocument {
                    let _ = self.app.close_document(true);
                }
                self.app.close_close_dialog();
                self.pending = None;
                self.perform(action, ctx);
            }
            CloseDialogChoice::Save => {
                let extension =
                    scrupulous_switcher::native_document_extension(&self.app.session.document);
                self.download_active_script(extension, false);
                self.app.close_close_dialog();
                self.pending = None;
                self.perform(action, ctx);
            }
        }
    }
}

async fn read_transcription_folder() -> Result<Option<(String, TranscriptionLibrary)>, JsValue> {
    use wasm_bindgen_futures::JsFuture;

    let document = web_sys::window()
        .and_then(|window| window.document())
        .ok_or_else(|| JsValue::from_str("No browser document"))?;
    let input = document
        .create_element("input")?
        .dyn_into::<web_sys::HtmlInputElement>()?;
    input.set_type("file");
    input.set_attribute("webkitdirectory", "")?;
    input.set_hidden(true);
    let body = document
        .body()
        .ok_or_else(|| JsValue::from_str("No document body"))?;
    body.append_child(&input)?;

    let picked = js_sys::Promise::new(&mut |resolve, _| {
        input.set_onchange(Some(&resolve));
        input.set_oncancel(Some(&resolve));
    });
    if let Err(error) = input.show_picker() {
        input.remove();
        return Err(error);
    }
    let outcome = JsFuture::from(picked).await;
    let files = input.files();
    input.set_onchange(None);
    input.set_oncancel(None);
    input.remove();
    outcome?;
    let Some(files) = files.filter(|files| files.length() > 0) else {
        return Ok(None);
    };

    let mut folder = None;
    let mut library = TranscriptionLibrary::default();
    for file in (0..files.length()).filter_map(|index| files.item(index)) {
        let relative_path =
            js_sys::Reflect::get(file.as_ref(), &JsValue::from_str("webkitRelativePath"))?
                .as_string()
                .unwrap_or_default();
        let path = if let Some((name, path)) = relative_path.split_once('/') {
            folder.get_or_insert_with(|| name.to_owned());
            PathBuf::from(path)
        } else {
            PathBuf::from(file.name())
        };
        if !Transcription::supports_path(&path) {
            continue;
        }
        let max_bytes = scrupulous_switcher::max_input_bytes(&path);
        let bytes = if file.size() > max_bytes as f64 {
            Err(scrupulous_studio_engine::Error::Invalid(format!(
                "File exceeds the {} MiB import limit",
                max_bytes / (1024 * 1024)
            )))
        } else {
            JsFuture::from(file.array_buffer())
                .await
                .map(|buffer| js_sys::Uint8Array::new(&buffer).to_vec())
                .map_err(|error| {
                    scrupulous_studio_engine::Error::Invalid(format!(
                        "Could not read file — {error:?}"
                    ))
                })
        };
        library.add(path, bytes);
    }
    library.sort();
    Ok(Some((
        folder.unwrap_or_else(|| "Selected folder".into()),
        library,
    )))
}

impl eframe::App for WebApp {
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if ctx.current_pass_index() == 0 {
            self.advance_raster_pdf_export(ctx);
        }
        if self.pdf_import.is_some() {
            ctx.request_repaint_after(web_time::Duration::from_millis(250));
        }
        if self.app.unsaved() && self.last_autosave.elapsed() >= web_time::Duration::from_secs(10) {
            self.last_autosave = web_time::Instant::now();
            if let Ok(json) = serde_json::to_string(&self.app.session.document) {
                local_storage_set(STORAGE_DOC, &json);
            }
        }

        let appearance = self.app.appearance();
        if appearance != self.saved_appearance
            && let Ok(json) = serde_json::to_string(&appearance)
        {
            local_storage_set(STORAGE_APPEARANCE, &json);
            self.saved_appearance = appearance;
        }
        if self.app.toolbar_icon_color != self.saved_toolbar_icon_color
            && let Ok(color) = serde_json::to_string(&self.app.toolbar_icon_color)
        {
            local_storage_set(STORAGE_TOOLBAR_ICON_COLOR, &color);
            self.saved_toolbar_icon_color = self.app.toolbar_icon_color;
        }

        if self.app.unsaved() {
            ctx.request_repaint_after(web_time::Duration::from_secs(5));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        while let Ok(msg) = self.rx.try_recv() {
            match msg {
                WebMsg::LibraryRestored(result) => self.app.restore_library_files(result),
                WebMsg::LibraryFinished { id, result } => {
                    self.app.finish_library_request(id, result)
                }
                WebMsg::TranscriptionFolderOpened(result) => {
                    self.app.finish_transcription_load(result)
                }
                WebMsg::AmbientAudioError(message) => {
                    self.ambient_audio = None;
                    self.ambient_audio_error = Some(message.clone());
                    self.app.soundscapes_audio_status = Some(message);
                    if (self.app.typewriter_active() && self.app.typewriter.sounds)
                        || self.app.typewriter_settings_open
                    {
                        self.app.typewriter_audio_status =
                            self.app.soundscapes_audio_status.clone();
                    }
                }
                WebMsg::TypewriterSoundsLoaded(result) => {
                    if let Some(audio) = self.ambient_audio.as_mut() {
                        audio.typewriter_loading = false;
                        match result {
                            Ok(buffers) => {
                                audio.typewriter_buffers = Some(buffers);
                                audio.typewriter_load_failed = false;
                                self.app.typewriter_audio_status = None;
                            }
                            Err(error) => {
                                audio.typewriter_load_failed = true;
                                audio.pending_typewriter_sounds.clear();
                                self.app.typewriter_audio_status =
                                    Some(format!("Typewriter sounds unavailable: {error}"));
                            }
                        }
                    }
                }
                WebMsg::MusicalInstrumentLoaded { instrument, result } => {
                    let mut load_error = None;
                    if let Some(audio) = self.ambient_audio.as_mut()
                        && audio.instrument_loading == Some(instrument)
                    {
                        audio.instrument_loading = None;
                        match result {
                            Ok(buffer) => audio.instrument_buffer = Some((instrument, buffer)),
                            Err(error) => load_error = Some(error),
                        }
                    }
                    if let Some(error) = load_error {
                        let message = format!("Audio unavailable: {error}");
                        self.ambient_audio = None;
                        self.ambient_audio_error = Some(message.clone());
                        self.app.soundscapes_audio_status = Some(message);
                    }
                }
                WebMsg::FileOpened { name, bytes } => {
                    if name == "__TITLE_IMAGE__" {
                        if let Err(e) = self.app.insert_title_image(bytes) {
                            self.app.error = Some(e);
                        } else {
                            self.app.status = "Title page image inserted".into();
                        }
                    } else {
                        let path = std::path::Path::new(&name);
                        // A project restores a workspace. Single-document adapters return
                        // only one document, so handle the project envelope before decoding.
                        if scrupulous_switcher::extension(path) == "scrupulous-project"
                            && scrupulous_studio_engine::library::is_workspace_bytes(&bytes)
                        {
                            match scrupulous_studio_engine::library::decode(&bytes) {
                                Ok(library) => match self.app.load_library(library, None) {
                                    Ok(()) => self.app.status = format!("Opened {name}"),
                                    Err(error) => self.app.error = Some(error),
                                },
                                Err(error) => {
                                    self.app.error = Some(format!("Cannot open {name}: {error}"));
                                }
                            }
                            continue;
                        }
                        match scrupulous_switcher::decode(path, &bytes) {
                            Ok(doc) => match Session::new(doc) {
                                Ok(mut session) => {
                                    let extension = scrupulous_switcher::extension(path);
                                    let adopted =
                                        if scrupulous_switcher::is_native_document_extension(
                                            &extension,
                                        ) {
                                            session.path = Some(path.to_path_buf());
                                            self.app.adopt_session(session)
                                        } else if matches!(
                                            extension.as_str(),
                                            "json" | "scrupulous-recovery"
                                        ) {
                                            self.app.adopt_session(session)
                                        } else {
                                            self.app.adopt_imported_session(session)
                                        };
                                    if adopted {
                                        self.app.document_name = name.clone();
                                        self.app.status = format!("Opened {name}");
                                    }
                                }
                                Err(e) => {
                                    self.app.error = Some(format!("Invalid screenplay: {e}"));
                                }
                            },
                            Err(e) => {
                                self.app.error = Some(format!("Cannot open {name}: {e}"));
                            }
                        }
                    }
                }
                WebMsg::PdfFileOpened { name, file } => {
                    self.start_pdf_import(&ctx, name, file);
                }
                WebMsg::PdfImportProgress {
                    mut snapshot,
                    image_pixels,
                } => {
                    if let Some(active) = self.pdf_import.as_mut() {
                        if snapshot.image_revision == active.preview.snapshot.image_revision {
                            snapshot.image = active.preview.snapshot.image.clone();
                        } else if let (Some(size), Some(pixels)) =
                            (snapshot.image_size, image_pixels)
                        {
                            snapshot.image = Some(Arc::new(PdfPreviewImage { size, pixels }));
                        }
                        active.preview.snapshot = snapshot;
                    }
                }
                WebMsg::PdfImportFinished(result) => {
                    let Some(active) = self.pdf_import.take() else {
                        continue;
                    };
                    match result {
                        Ok((document, pages)) => {
                            let review =
                                PdfImportReview::new(active.name.clone(), &document, &pages);
                            self.pdf_review = Some(WebPdfImportReview {
                                name: active.name.clone(),
                                document,
                                review,
                            });
                        }
                        Err(error) => {
                            self.app.error =
                                Some(format!("Could not import {}: {error}", active.name))
                        }
                    }
                }
                WebMsg::PdfImportFailed(error) => {
                    self.pdf_import.take();
                    self.app.error = Some(format!("PDF import failed: {error}"));
                }
                WebMsg::PitchDeckImageOpened {
                    document,
                    slide,
                    background,
                    bytes,
                } => {
                    if self.app.active_document != document {
                        self.app.status =
                            "Image import canceled because the active deck changed".into();
                        continue;
                    }
                    if bytes.len() > 8 * 1024 * 1024 {
                        self.app.error = Some("Pitch deck images must be 8 MiB or smaller".into());
                    } else if image::load_from_memory(&bytes).is_err() {
                        self.app.error = Some("Choose a valid PNG or JPEG image".into());
                    } else {
                        let image = scrupulous_studio_doc::PitchDeckImage::new(bytes);
                        let edit = if background {
                            PitchDeckEdit::SetBackgroundImage {
                                slide,
                                image: Some(image),
                            }
                        } else {
                            PitchDeckEdit::SetPhoto {
                                slide,
                                image: Some(image),
                            }
                        };
                        self.app.error = None;
                        self.app.command(Command::EditPitchDeck { edit });
                        if self.app.error.is_none() {
                            self.app.status = if background {
                                "Pitch deck background updated"
                            } else {
                                "Pitch deck photo added"
                            }
                            .into();
                        }
                    }
                }
                WebMsg::StoryboardSvgOpened {
                    document,
                    shot,
                    bytes,
                } => {
                    if self.app.active_document != document
                        || self.app.active_storyboard_shot() != Some(shot)
                    {
                        self.app.status =
                            "SVG import canceled because the active Shot Panel changed".into();
                        continue;
                    }
                    if bytes.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
                        self.app.error = Some("SVG file exceeds 16 MiB".into());
                        continue;
                    }
                    match self.app.import_storyboard_svg_for(shot, &bytes) {
                        Ok((count, warnings)) => {
                            self.app.status = format!(
                                "Imported {count} SVG object(s){}",
                                if warnings.is_empty() {
                                    String::new()
                                } else {
                                    format!(" · {}", warnings.join(" "))
                                }
                            );
                        }
                        Err(error) => self.app.error = Some(error),
                    }
                }
            }
        }

        self.app.ui(ui);
        if let Some(request) = self.app.take_library_request() {
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            wasm_bindgen_futures::spawn_local(async move {
                let id = request.id;
                let result = run_library_request(request).await;
                let _ = tx.send(WebMsg::LibraryFinished { id, result });
                ctx.request_repaint();
            });
        }
        let cancel_pdf_import = self
            .pdf_import
            .as_mut()
            .is_some_and(|active| self.app.show_pdf_import(&ctx, &mut active.preview));
        if cancel_pdf_import {
            self.cancel_pdf_import();
        }
        if let Some(mut pending) = self.pdf_review.take() {
            match pending.review.show(&ctx) {
                Some(PdfImportReviewAction::Cancel) => {
                    self.app.status = "PDF import review cancelled".into();
                }
                Some(PdfImportReviewAction::Import) => {
                    let mut document = pending.document.clone();
                    pending.review.apply_to(&mut document);
                    let page_goal = document.page_goal;
                    let prepared = Session::new(document)
                        .map_err(|error| error.to_string())
                        .map(|mut session| {
                            session.document.page_goal = page_goal;
                            session
                        })
                        .and_then(|session| {
                            ScriptApp::prepare_imported_session_for_adoption(
                                session,
                                self.app.writer_preferences.clone(),
                            )
                        });
                    match prepared {
                        Ok(session) => {
                            if self.app.adopt_prepared_session(session) {
                                self.app.document_name = pending.name.clone();
                                self.app.status = format!("Opened {}", pending.name);
                            } else {
                                self.pdf_review = Some(pending);
                            }
                        }
                        Err(error) => {
                            self.app.error =
                                Some(format!("Could not prepare the reviewed PDF: {error}"));
                            self.pdf_review = Some(pending);
                        }
                    }
                }
                None => self.pdf_review = Some(pending),
            }
        }
        let user_gesture = ctx.input(|input| {
            input.pointer.any_click()
                || input.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Key { pressed: true, .. }
                            | egui::Event::Text(_)
                            | egui::Event::Ime(egui::ImeEvent::Commit(_))
                    )
                })
        });
        self.sync_ambient_audio(&ctx, user_gesture);
        if let Some(json) = self.app.transcription_bookmarks_to_save() {
            let saved = web_sys::window()
                .and_then(|window| window.local_storage().ok().flatten())
                .is_some_and(|storage| {
                    storage
                        .set_item(STORAGE_TRANSCRIPTION_BOOKMARKS, &json)
                        .is_ok()
                });
            if saved {
                self.app.transcription_bookmarks_saved();
            } else {
                self.app
                    .transcription_feedback("Browser storage could not save bookmarks.".into());
            }
        }

        if let Some(action) = self.app.file_action.take() {
            self.request(action, &ctx);
        }

        if let Some(active) = &self.raster_pdf_export {
            let progress = match &active.stage {
                RasterPdfExportStage::Preparing { .. } => RasterPdfProgress::Preparing,
                RasterPdfExportStage::Rendering(export) => export.progress(),
            };
            progress.show(&ctx, active.mode);
        }

        if self.pending.is_some() {
            if self.app.close_dialog.is_none() {
                let title = if !self.app.has_document() {
                    "Workspace".into()
                } else if !self.app.session.document.title_page.title.trim().is_empty() {
                    self.app.session.document.title_page.title.clone()
                } else if !self.app.document_name.trim().is_empty() {
                    self.app.document_name.clone()
                } else {
                    "Untitled".into()
                };
                self.app
                    .open_close_dialog(&title, Some(std::path::Path::new("/")));
            }
            if let Some(choice) = self.app.close_dialog_choice.take() {
                self.resolve_close_choice(choice, &ctx);
            }
        }
    }
}

pub fn trigger_download(filename: &str, bytes: &[u8], mime_type: &str) -> Result<(), JsValue> {
    let window = web_sys::window().ok_or("No global window found")?;
    let document = window.document().ok_or("No document found on window")?;
    let uint8_array = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::new();
    parts.push(&uint8_array);

    let blob_props = web_sys::BlobPropertyBag::new();
    blob_props.set_type(mime_type);
    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &blob_props)?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)?;

    let anchor = document
        .create_element("a")?
        .dyn_into::<web_sys::HtmlAnchorElement>()?;
    anchor.set_href(&url);
    anchor.set_download(filename);
    // The click hands the Blob to the browser's download manager. A successful call here
    // means the download was requested. The browser controls completion and destination.
    anchor.click();

    let _ = web_sys::Url::revoke_object_url(&url);
    Ok(())
}

pub fn local_storage_get(key: &str) -> Option<String> {
    let window = web_sys::window()?;
    let storage = window.local_storage().ok()??;
    storage.get_item(key).ok()?
}

pub fn local_storage_set(key: &str, value: &str) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.set_item(key, value);
    }
}

pub fn local_storage_remove(key: &str) {
    if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = storage.remove_item(key);
    }
}

/// Web handle for JavaScript interaction.
#[derive(Clone)]
#[wasm_bindgen]
pub struct WebHandle {
    runner: WebRunner,
}

#[wasm_bindgen]
impl WebHandle {
    #[expect(clippy::new_without_default)]
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        eframe::WebLogger::init(log::LevelFilter::Debug).ok();
        Self {
            runner: WebRunner::new(),
        }
    }

    #[wasm_bindgen]
    pub async fn start(&self, canvas: web_sys::HtmlCanvasElement) -> Result<(), JsValue> {
        self.runner
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| Ok(Box::new(WebApp::new(cc)))),
            )
            .await
    }

    #[wasm_bindgen]
    pub fn destroy(&self) {
        self.runner.destroy();
    }
}

/// WebAssembly entry point.
pub async fn start_app() -> Result<(), JsValue> {
    eframe::WebLogger::init(log::LevelFilter::Debug).ok();

    let window = web_sys::window().ok_or("No global window found")?;
    let document = window.document().ok_or("No document found on window")?;

    let canvas = document
        .get_element_by_id(CANVAS_ID)
        .ok_or_else(|| format!("Canvas element #{CANVAS_ID} not found in DOM"))?
        .dyn_into::<web_sys::HtmlCanvasElement>()?;

    let runner = WebRunner::new();
    runner
        .start(
            canvas,
            eframe::WebOptions::default(),
            Box::new(|cc| Ok(Box::new(WebApp::new(cc)))),
        )
        .await
}
