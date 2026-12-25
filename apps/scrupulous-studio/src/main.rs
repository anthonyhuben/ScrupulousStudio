#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use scrupulous_automate::{
    AiWorkstation, QuickQueryModel, VideoReview, run_scene_writing_worker, run_video_action_worker,
};
use scrupulous_soundscapes::{Audio, TypewriterAudioSettings};
use scrupulous_studio_engine::{
    Command, PitchDeckEdit, Session, io, transcription_library::TranscriptionLibrary,
};
use scrupulous_studio_ui::snapshot::{RasterPdfExport, RasterPdfProgress};
use scrupulous_studio_ui::{
    Appearance, FileAction, LIBRARY_TREE_URL, LibraryFile, LibraryOperation, LibraryRequest,
    LibraryResponse, LibraryStoredFile, ScriptApp, ToolbarIconColor, library_blob_hash,
    library_files, parse_library_tree, validate_library_file,
};
use scrupulous_switcher::pdf::{PdfExportOptions, RasterPdfMode, WatermarkOptions};
mod clipboard;
mod mp4_export;
mod speech;
use std::{
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, TryRecvError},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
#[cfg(target_os = "macos")]
mod native_menu;

fn file_contains_within(path: &Path, signature: &[u8], limit: usize) -> bool {
    use std::io::Read;
    if signature.is_empty() {
        return true;
    }
    let mut prefix = Vec::with_capacity(limit);
    std::fs::File::open(path)
        .and_then(|file| file.take(limit as u64).read_to_end(&mut prefix))
        .is_ok()
        && prefix
            .windows(signature.len())
            .any(|window| window == signature)
}

fn file_is_adaptive_scan_image(path: &Path) -> bool {
    use std::io::Read;
    let mut header = [0u8; 12];
    let Ok(count) = std::fs::File::open(path).and_then(|file| file.take(12).read(&mut header))
    else {
        return false;
    };
    scrupulous_switcher::png_import::adaptive_image_format(&header[..count]).is_some()
}

#[derive(Clone)]
enum PdfLoadDestination {
    Open,
    Import,
    Debugging { output_path: PathBuf },
}

enum PdfLoadMessage {
    Finished(Result<PdfLoadResult, String>),
}

struct PdfLoadResult {
    session: Session,
    debug_save: Option<Result<PathBuf, String>>,
    page_elements: Vec<(scrupulous_studio_doc::Id, usize)>,
}

struct ActivePdfReview {
    path: PathBuf,
    destination: PdfLoadDestination,
    session: Session,
    review: scrupulous_studio_ui::PdfImportReview,
}

struct ActivePdfLoad {
    path: PathBuf,
    destination: PdfLoadDestination,
    receiver: Receiver<PdfLoadMessage>,
    updates: Arc<Mutex<Option<scrupulous_studio_ui::PdfImportSnapshot>>>,
    cancelled: Arc<AtomicBool>,
    show_progress: Arc<AtomicBool>,
    preview: scrupulous_studio_ui::PdfImportPreview,
}

#[derive(Clone, Copy)]
enum AdaptiveLoadDestination {
    Open,
    Import,
}

enum AdaptiveLoadMessage {
    Progress { phase: &'static str, fraction: f32 },
    Finished(Result<Session, String>),
}

struct ActiveAdaptiveLoad {
    path: PathBuf,
    destination: AdaptiveLoadDestination,
    receiver: Receiver<AdaptiveLoadMessage>,
    cancelled: Arc<AtomicBool>,
    phase: &'static str,
    fraction: f32,
}

impl Drop for ActiveAdaptiveLoad {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

struct PdfDebugCorrectionDialog {
    path: PathBuf,
    bundle: scrupulous_switcher::pdf_debug::PdfDebugBundle,
    page_number: String,
    category: scrupulous_switcher::pdf_debug::PdfDebugCorrectionCategory,
    incorrect_import: String,
    expected_result: String,
    details: String,
    error: Option<String>,
}

enum Mp4ExportMessage {
    Progress { phase: &'static str, fraction: f32 },
    Finished(Result<PathBuf, String>),
}

struct ActiveMp4Export {
    receiver: Receiver<Mp4ExportMessage>,
    phase: &'static str,
    fraction: f32,
}

enum RasterPdfExportMessage {
    Progress(RasterPdfProgress),
    Finished(Result<(), String>),
}

struct ActiveRasterPdfExport {
    receiver: Receiver<RasterPdfExportMessage>,
    progress: RasterPdfProgress,
    mode: RasterPdfMode,
    path: PathBuf,
}

impl Drop for ActivePdfLoad {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

struct Desktop {
    app: ScriptApp,
    clipboard: clipboard::Clipboard,
    finder_open_receiver: Receiver<PathBuf>,
    #[cfg(target_os = "macos")]
    _finder_open_handler: Option<scrupulous_macos_open_documents::OpenDocumentHandler>,
    pending: Option<FileAction>,
    pdf_load: Option<ActivePdfLoad>,
    adaptive_load: Option<ActiveAdaptiveLoad>,
    transcription_load: Option<Receiver<Result<(PathBuf, TranscriptionLibrary), String>>>,
    library_download: Option<(u64, Receiver<Result<LibraryResponse, String>>)>,
    transcription_folder: Option<PathBuf>,
    transcription_bookmarks_file: PathBuf,
    pdf_review: Option<ActivePdfReview>,
    pdf_debug_correction: Option<PdfDebugCorrectionDialog>,
    raster_pdf_export: Option<ActiveRasterPdfExport>,
    mp4_export_seconds: Option<u32>,
    mp4_export: Option<ActiveMp4Export>,
    video_review: VideoReview,
    ai_workstation: AiWorkstation,
    allow_close: bool,
    last_recovery: Instant,
    recovery_file: PathBuf,
    backup_vault_dir: PathBuf,
    last_vault_backup: Instant,
    custom_dict_file: PathBuf,
    appearance_file: PathBuf,
    saved_appearance: Appearance,
    saved_toolbar_icon_color: ToolbarIconColor,
    map_patterns_file: PathBuf,
    saved_map_patterns: Vec<scrupulous_studio_engine::appearances::Pattern>,
    typewriter_file: PathBuf,
    saved_typewriter: scrupulous_studio_ui::TypewriterSettings,
    soundscapes_file: PathBuf,
    saved_soundscapes: scrupulous_studio_ui::SoundscapeSettings,
    cursor_file: PathBuf,
    saved_cursor: scrupulous_studio_ui::CursorSettings,
    writer_preferences_file: PathBuf,
    saved_writer_preferences: scrupulous_studio_doc::WriterPreferences,
    writer_preferences_needs_save: bool,
    table_read_file: PathBuf,
    saved_table_read: scrupulous_studio_ui::TableReadSettings,
    audio: Audio,
    speech: speech::SpeechWorker,
    smoke_deadline: Option<Instant>,
    last_title: String,
    last_menu_sync: u64,
    #[cfg(target_os = "macos")]
    native_menus: Option<native_menu::NativeMenus>,
    #[cfg(target_os = "macos")]
    mac_ctrl_click_active: bool,
}

fn download_library_document(url: &str) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let timeout = Some(Duration::from_secs(30));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_resolve(timeout)
        .timeout_connect(timeout)
        .timeout_recv_response(timeout)
        .timeout_per_read(timeout)
        .build()
        .into();
    let mut response = agent
        .get(url)
        .call()
        .map_err(|error| format!("Download failed. {error}"))?;
    let mut bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(scrupulous_studio_doc::MAX_FILE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("Could not read download. {error}"))?;
    if bytes.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
        return Err("The downloaded document exceeds the file size limit.".into());
    }
    Ok(bytes)
}

fn read_library_folder(root: &Path) -> Result<Vec<LibraryStoredFile>, String> {
    use std::io::Read;
    let mut files = Vec::new();
    for file in library_files() {
        let relative = Path::new(&file.path);
        let candidates = [
            root.join(relative),
            root.join(relative.file_name().unwrap()),
        ];
        let Some(path) = candidates.iter().find(|path| path.is_file()) else {
            continue;
        };
        let mut bytes = Vec::new();
        std::fs::File::open(path)
            .and_then(|input| {
                input
                    .take(scrupulous_studio_doc::MAX_FILE_BYTES as u64 + 1)
                    .read_to_end(&mut bytes)
            })
            .map_err(|error| format!("Could not read {}. {error}", path.display()))?;
        if bytes.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
            return Err(format!("{} exceeds the file size limit.", path.display()));
        }
        files.push(LibraryStoredFile {
            path: file.path,
            bytes,
        });
    }
    Ok(files)
}

fn save_library_file(root: &Path, file: &LibraryStoredFile) -> Result<(), String> {
    // Paths come from the catalog, including when importing a folder.
    if !library_files().iter().any(|known| known.path == file.path) {
        return Err("Unknown Library path.".into());
    }
    let path = root.join(&file.path);
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|error| error.to_string())?;
    io::atomic_write(&path, &file.bytes).map_err(|error| error.to_string())
}

fn run_library_request(
    request: LibraryRequest,
    root: PathBuf,
    import: Option<PathBuf>,
) -> Result<LibraryResponse, String> {
    match request.operation {
        LibraryOperation::CheckUpdates => {
            let tree = parse_library_tree(&download_library_document(LIBRARY_TREE_URL)?)?;
            Ok(LibraryResponse::Checked(tree))
        }
        LibraryOperation::Download(files) => {
            let tree = parse_library_tree(&download_library_document(LIBRARY_TREE_URL)?)?;
            let mut saved = Vec::new();
            let mut errors = Vec::new();
            for LibraryFile { path, url } in files {
                let result: Result<LibraryStoredFile, String> = (|| {
                    let sha = tree.get(&path).ok_or("File is missing from GitHub.")?;
                    let bytes = download_library_document(&url)?;
                    if library_blob_hash(&bytes) != *sha {
                        return Err("GitHub changed during the download. Please retry.".into());
                    }
                    validate_library_file(&path, &bytes)?;
                    let file = LibraryStoredFile {
                        path: path.clone(),
                        bytes,
                    };
                    save_library_file(&root, &file)?;
                    Ok(file)
                })();
                match result {
                    Ok(file) => saved.push(file),
                    Err(error) => errors.push(format!("{path}: {error}")),
                }
            }
            Ok(LibraryResponse::Downloaded {
                files: saved,
                errors,
            })
        }
        LibraryOperation::ImportFolder => {
            let Some(folder) = import else {
                return Ok(LibraryResponse::Cancelled);
            };
            let mut saved = Vec::new();
            let mut errors = Vec::new();
            for file in read_library_folder(&folder)? {
                match validate_library_file(&file.path, &file.bytes)
                    .and_then(|()| save_library_file(&root, &file))
                {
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

impl Desktop {
    fn update_library_download(&mut self, ctx: &egui::Context) {
        if let Some((id, receiver)) = &self.library_download {
            let id = *id;
            match receiver.try_recv() {
                Ok(result) => {
                    self.library_download = None;
                    self.app.finish_library_request(id, result);
                }
                Err(TryRecvError::Disconnected) => {
                    self.library_download = None;
                    self.app.finish_library_request(
                        id,
                        Err("The Library operation was interrupted.".into()),
                    );
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        if let Some(request) = self.app.take_library_request() {
            let import = if matches!(request.operation, LibraryOperation::ImportFolder) {
                rfd::FileDialog::new()
                    .set_title("Import Library Folder")
                    .pick_folder()
            } else {
                None
            };
            let (tx, rx) = mpsc::channel();
            let ctx = ctx.clone();
            let id = request.id;
            thread::spawn(move || {
                let result = run_library_request(request, app_data_dir().join("library"), import);
                let _ = tx.send(result);
                ctx.request_repaint();
            });
            self.library_download = Some((id, rx));
        }
    }

    fn new(
        session: Option<Session>,
        ctx: &egui::Context,
        finder_open_receiver: Receiver<PathBuf>,
        finder_open_sender: mpsc::Sender<PathBuf>,
    ) -> Self {
        let dir = recovery_dir();
        let backup_vault_dir = dir.parent().unwrap_or(&dir).join("backup-vault");
        let appearance_file = dir.parent().unwrap_or(&dir).join("appearance.json");
        let saved_appearance = load_appearance(&appearance_file);
        let saved_toolbar_icon_color = load_toolbar_icon_color(&appearance_file);
        let map_patterns_file = dir
            .parent()
            .unwrap_or(&dir)
            .join("appearance-patterns.json");
        let saved_map_patterns = load_map_patterns(&map_patterns_file);
        let typewriter_file = dir.parent().unwrap_or(&dir).join("typewriter.json");
        let mut saved_typewriter = load_typewriter(&typewriter_file);
        // Typewriter is a session mode, not a startup preference. Keep its other
        // settings, but always begin a new app session with the mode turned off.
        saved_typewriter.enabled = false;
        let soundscapes_file = dir.parent().unwrap_or(&dir).join("soundscapes.json");
        let saved_soundscapes = load_soundscapes(&soundscapes_file);
        let cursor_file = dir.parent().unwrap_or(&dir).join("cursor.json");
        let saved_cursor = load_cursor(&cursor_file);
        let writer_preferences_file = writer_preferences_path();
        let first_writer_preferences = !writer_preferences_file.exists();
        let saved_writer_preferences = load_writer_preferences(&writer_preferences_file);
        let table_read_file = dir.parent().unwrap_or(&dir).join("table-read.json");
        let saved_table_read = load_table_read(&table_read_file);
        ScriptApp::configure_theme(ctx, saved_appearance.mode);
        let custom_dict_file = dir.join("custom-dictionary.txt");
        scrupulous_suggest::load_user_dictionary(&custom_dict_file);
        let recent = std::fs::read_dir(&dir)
            .ok()
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.extension().is_some_and(|e| {
                    e == "scrupulous-project-recovery" || e == "scrupulous-recovery"
                })
            })
            .max_by_key(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok());
        let mut app = session.map_or_else(ScriptApp::without_document, ScriptApp::new);
        app.restore_library_files(read_library_folder(&app_data_dir().join("library")));
        #[cfg(target_os = "macos")]
        app.set_window_minimize_handler(minimize_macos_window);
        app.mp4_export_available = true;
        app.ai_workstation_available = true;
        app.set_quick_query_provider(QuickQueryModel::new(app_data_dir()));
        app.set_backup_vault_root(backup_vault_dir.clone());
        app.writer_preferences = saved_writer_preferences.clone();
        app.check_spelling = saved_writer_preferences.spell_checking;
        app.check_grammar = saved_writer_preferences.grammar_checking;
        app.proof_options.ignore_uppercase = saved_writer_preferences.ignore_uppercase_words;
        app.proof_options.ignore_numbers = saved_writer_preferences.ignore_words_with_numbers;
        app.proof_options.check_repeated_words = saved_writer_preferences.flag_repeated_words;
        app.set_table_read_supported(true);
        app.session
            .set_writer_preferences(saved_writer_preferences.clone());
        if first_writer_preferences {
            app.open_writer_preferences();
        }
        app.set_appearance(ctx, saved_appearance.clone());
        app.toolbar_icon_color = saved_toolbar_icon_color;
        app.appearance_patterns = saved_map_patterns.clone();
        app.typewriter = saved_typewriter;
        app.soundscapes = saved_soundscapes;
        app.cursor_settings = saved_cursor;
        app.set_table_read_settings(saved_table_read.clone());
        let transcription_bookmarks_file = app_data_dir().join("transcription-bookmarks.json");
        if let Ok(json) = std::fs::read_to_string(&transcription_bookmarks_file) {
            app.restore_transcription_bookmarks(&json);
        }
        app.recovery_path = recent;
        if app.recovery_path.is_some() {
            app.status = "A recovery file is available in File > Recover last session".into();
        }
        #[cfg(target_os = "macos")]
        let finder_open_handler = {
            let wake_context = ctx.clone();
            match scrupulous_macos_open_documents::install(finder_open_sender, move || {
                wake_context.request_repaint();
            }) {
                Ok(handler) => Some(handler),
                Err(error) => {
                    eprintln!("Finder document opening unavailable: {error}");
                    None
                }
            }
        };
        #[cfg(not(target_os = "macos"))]
        drop(finder_open_sender);
        Self {
            app,
            clipboard: clipboard::Clipboard::default(),
            finder_open_receiver,
            #[cfg(target_os = "macos")]
            _finder_open_handler: finder_open_handler,
            pending: None,
            pdf_load: None,
            adaptive_load: None,
            transcription_load: None,
            library_download: None,
            transcription_folder: None,
            transcription_bookmarks_file,
            pdf_review: None,
            pdf_debug_correction: None,
            raster_pdf_export: None,
            mp4_export_seconds: None,
            mp4_export: None,
            video_review: VideoReview::new(app_data_dir().join("models/video-action")),
            ai_workstation: AiWorkstation::new(app_data_dir().join("models/scene-writing")),
            allow_close: false,
            last_recovery: Instant::now(),
            last_vault_backup: Instant::now(),
            recovery_file: dir.join(format!(
                "session-{}.scrupulous-project-recovery",
                std::process::id()
            )),
            backup_vault_dir,
            custom_dict_file,
            appearance_file,
            saved_appearance,
            saved_toolbar_icon_color,
            map_patterns_file,
            saved_map_patterns,
            typewriter_file,
            saved_typewriter,
            soundscapes_file,
            saved_soundscapes,
            cursor_file,
            saved_cursor,
            writer_preferences_file,
            saved_writer_preferences,
            writer_preferences_needs_save: first_writer_preferences,
            table_read_file,
            saved_table_read,
            audio: Audio::default(),
            speech: speech::SpeechWorker::new(),
            smoke_deadline: None,
            last_title: String::new(),
            last_menu_sync: 0,
            #[cfg(target_os = "macos")]
            native_menus: None,
            #[cfg(target_os = "macos")]
            mac_ctrl_click_active: false,
        }
    }
    fn save(&mut self, force_dialog: bool) -> bool {
        let default_save_format = self.app.writer_preferences.default_save_format;
        if self.app.active_document == 0
            || (!force_dialog
                && (matches!(
                    self.app.view,
                    scrupulous_studio_ui::View::Home | scrupulous_studio_ui::View::Projects
                ) || (default_save_format
                    == scrupulous_studio_doc::DefaultSaveFormat::ScrupulousStudioProject
                    && self.app.session.path.is_none())))
        {
            return self.save_project(false);
        }
        let path = if !force_dialog {
            self.app.session.path.clone()
        } else {
            None
        };
        let name: String = self
            .app
            .session
            .document
            .title_page
            .title
            .chars()
            .map(|c| {
                if matches!(c, '/' | '\\' | ':') {
                    '_'
                } else {
                    c
                }
            })
            .take(100)
            .collect();
        let document = &self.app.session.document;
        let native_extension = scrupulous_switcher::native_document_extension(document);
        let default_extension = if native_extension == "scrupulous" && document.kind.is_screenplay()
        {
            match default_save_format {
                scrupulous_studio_doc::DefaultSaveFormat::ScrupulousStudioProject => "scrupulous",
                scrupulous_studio_doc::DefaultSaveFormat::FinalDraft => "fdx",
                scrupulous_studio_doc::DefaultSaveFormat::OpenScreenplay => "xml",
            }
        } else {
            native_extension
        };
        let path = path.or_else(|| {
            let visual_kind = self.app.session.document.kind;
            let dialog_title = match default_extension {
                "scrupulous-subs" => "Save subtitle track",
                _ => match visual_kind {
                    scrupulous_studio_doc::DocumentKind::Storyboard => "Save storyboard",
                    scrupulous_studio_doc::DocumentKind::PitchDeck => "Save pitch deck",
                    scrupulous_studio_doc::DocumentKind::AcademicWriting => "Save academic paper",
                    _ => "Save screenplay",
                },
            };
            let dialog = rfd::FileDialog::new().set_title(dialog_title);
            let dialog = match default_extension {
                "fdx" => dialog
                    .add_filter("Final Draft Screenplay", &["fdx"])
                    .add_filter("Open Screenwriting Format", &["xml"])
                    .add_filter("Scrupulous Document", &["scrupulous"]),
                "xml" => dialog
                    .add_filter("Open Screenwriting Format", &["xml"])
                    .add_filter("Final Draft Screenplay", &["fdx"])
                    .add_filter("Scrupulous Document", &["scrupulous"]),
                "scrupulous-deck" => {
                    dialog.add_filter("Scrupulous Pitch Deck", &["scrupulous-deck"])
                }
                "scrupulous-board" => {
                    dialog.add_filter("Scrupulous Storyboard", &["scrupulous-board"])
                }
                "scrupulous-subs" => {
                    dialog.add_filter("Scrupulous Subtitle Track", &["scrupulous-subs"])
                }
                _ => dialog.add_filter("Scrupulous Document", &["scrupulous"]),
            };
            dialog
                .set_file_name(format!("{name}.{default_extension}"))
                .save_file()
        });
        let Some(mut path) = path else {
            return false;
        };
        if path.extension().is_none() {
            path.set_extension(default_extension);
        }
        match self
            .app
            .session
            .save_with_backup(&path, &self.backup_vault_dir)
        {
            Ok(()) => {
                self.last_vault_backup = Instant::now();
                if let Err(e) = self.app.sync_current() {
                    self.app.error = Some(e);
                    return false;
                }
                self.app.checkpoint_script();
                self.app.status = format!("Saved {}", path.display());
                if !self.app.unsaved() {
                    let _ = std::fs::remove_file(&self.recovery_file);
                }
                true
            }
            Err(e) => {
                self.app.error = Some(e.to_string());
                false
            }
        }
    }
    fn perform(&mut self, action: FileAction, ctx: &egui::Context) {
        if self.pdf_load.is_some() || self.adaptive_load.is_some() || self.pdf_review.is_some() {
            return;
        }
        if !self.app.has_document()
            && matches!(
                action,
                FileAction::Save
                    | FileAction::SaveAs
                    | FileAction::Export(_)
                    | FileAction::ExportRasterPdf(_)
                    | FileAction::ExportMp4Video
                    | FileAction::ExportRasterPdfWithOptions(_)
                    | FileAction::ExportPdfWithOptions
                    | FileAction::ExportFormat(_)
                    | FileAction::ImportStoryboardSvg
                    | FileAction::ExportStoryboardSvg
                    | FileAction::ExportSchedule
                    | FileAction::ExportAppearances(_, _)
                    | FileAction::ExportGenderAnalysis
                    | FileAction::BatchWatermark
                    | FileAction::InsertTitleImage
                    | FileAction::AddPitchDeckPhoto(_)
                    | FileAction::SetPitchDeckBackgroundImage(_)
                    | FileAction::PrintTitlePage
            )
        {
            return;
        }
        let show_export_options = self
            .app
            .writer_preferences
            .show_export_options_before_saving;
        let pdf_export_request = matches!(
            action,
            FileAction::Export("pdf")
                | FileAction::ExportFormat(scrupulous_switcher::ExportFormat::Pdf)
        );
        if pdf_export_request
            && !show_export_options
            && self.app.begin_direct_pdf_format_review(action)
        {
            return;
        }
        if pdf_export_request && show_export_options {
            if !scrupulous_switcher::ExportFormat::Pdf
                .supports_document_kind(self.app.session.document.kind)
            {
                self.app.error = Some(format!(
                    "{} export is not supported for {} documents.",
                    scrupulous_switcher::ExportFormat::Pdf.label(),
                    self.app.session.document.kind.label()
                ));
                return;
            }
            self.app.open_pdf_export_options();
            return;
        }
        match action {
            FileAction::CloseDocument => {
                if !self.app.has_document() && self.app.is_workspace_empty() {
                    self.perform(FileAction::Quit, ctx);
                    return;
                }
                if let Err(e) = self.app.close_document(false) {
                    self.app.error = Some(e);
                }
                if !self.app.unsaved() {
                    let _ = std::fs::remove_file(&self.recovery_file);
                }
            }
            FileAction::New => {
                if self.app.create_new_screenplay() {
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
            FileAction::NewMultiCamSitcom => {
                if self.app.adopt_session(Session::blank_multi_cam_sitcom()) {
                    self.app.status = "New Multi-Cam Sitcom".into();
                }
            }
            FileAction::NewStoryboard => {
                if self.app.adopt_session(Session::blank_storyboard()) {
                    self.video_review.leave();
                    self.app.status = "New Storyboard".into();
                }
            }
            FileAction::NewPitchDeck => {
                if self.app.adopt_session(Session::blank_pitch_deck()) {
                    self.video_review.leave();
                    self.app.status = "New Pitch Deck".into();
                }
            }
            FileAction::OpenTranscriptionFolder => self.pick_transcription_folder(ctx),
            FileAction::ReloadTranscriptionFolder => {
                if let Some(folder) = self.transcription_folder.clone() {
                    self.load_transcription_folder(folder, ctx);
                }
            }
            FileAction::ExportTranscriptionResults => {
                if let Some(csv) = self.app.transcription_results_csv()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("CSV", &["csv"])
                        .set_file_name("library-search.csv")
                        .save_file()
                {
                    let message = match io::atomic_write(&path, csv.as_bytes()) {
                        Ok(()) => format!("Saved {}", path.display()),
                        Err(error) => format!("Could not export search results — {error}"),
                    };
                    self.app.transcription_feedback(message);
                }
            }
            FileAction::NewSubtitles => {
                if self.app.adopt_session(Session::blank_subtitles()) {
                    self.app.status = "New Subtitle Track".into();
                }
            }
            FileAction::Sample => match Session::sample() {
                Ok(s) => {
                    if self.app.adopt_session(s) {
                        self.app.status = format!(
                            "{} · sample screenplay",
                            scrupulous_studio_engine::sample::TITLE
                        );
                    }
                }
                Err(e) => self.app.error = Some(e.to_string()),
            },
            FileAction::Open => {
                let mut dialog = rfd::FileDialog::new().set_title("Open Document or Workspace");
                if !self.app.writer_preferences.adaptive_document_extension {
                    dialog = dialog
                        .add_filter(
                            "All Supported Files",
                            scrupulous_switcher::ALL_SUPPORTED_EXTENSIONS,
                        )
                        .add_filter(
                            "Scrupulous Project Workspace (*.scrupulous-project)",
                            &["scrupulous-project"],
                        )
                        .add_filter("Scrupulous (*.scrupulous)", &["scrupulous"])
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
                        .add_filter("Fade In Pro (*.fadein)", &["fadein"])
                        .add_filter("FDX Screenplay (*.fdx, *.fdr)", &["fdx", "fdr"])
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
                        .add_filter("Microsoft Word (*.docx)", &["docx"])
                        .add_filter("AbiWord (*.abw)", &["abw"])
                        .add_filter("OpenDocument Text (*.odt)", &["odt"])
                        .add_filter("StudioBinder (*.sbx)", &["sbx"])
                        .add_filter("Rich Text Format (*.rtf)", &["rtf"])
                        .add_filter("HTML (*.html, *.htm)", &["html", "htm"])
                        .add_filter("Text (*.txt)", &["txt"])
                        .add_filter("Open Screenplay / Schedule XML (*.xml)", &["xml"])
                        .add_filter("Adobe Story (*.astx)", &["astx"])
                        .add_filter("Celtx (*.celtx, *.cxscript)", &["celtx", "cxscript"])
                        .add_filter("Highland (*.highland)", &["highland"])
                        .add_filter("WriterDuet (*.wdz)", &["wdz"])
                        .add_filter("Scrivener (*.scriv)", &["scriv"]);
                }

                if let Some(path) = dialog.pick_file() {
                    if scrupulous_studio_engine::library::is_workspace(&path) {
                        self.open_project(&path);
                    } else if matches!(
                        scrupulous_switcher::extension(&path).as_str(),
                        "pdf" | "png" | "cbz"
                    ) {
                        self.start_pdf_load(path, PdfLoadDestination::Open, ctx);
                    } else if self.app.writer_preferences.adaptive_document_extension {
                        if file_contains_within(&path, b"%PDF-", 1024)
                            || file_is_adaptive_scan_image(&path)
                        {
                            self.start_pdf_load(path, PdfLoadDestination::Open, ctx);
                        } else {
                            self.start_adaptive_document_load(
                                path,
                                AdaptiveLoadDestination::Open,
                                ctx,
                            );
                        }
                    } else {
                        self.open(&path);
                    }
                }
            }
            FileAction::Recover => {
                if let Some(path) = self.app.recovery_path.clone() {
                    let opened = if scrupulous_studio_engine::library::is_workspace(&path) {
                        let opened = self.open_project(&path);
                        if opened {
                            self.app.library_path = None;
                            self.app.saved_library = scrupulous_studio_doc::Library::from_document(
                                scrupulous_studio_doc::Document::default(),
                            );
                        }
                        opened
                    } else {
                        self.open(&path)
                    };
                    if opened {
                        self.app.session.path = None;
                        self.app.status = "Recovery opened. Save it to keep your work.".into();
                    }
                }
            }
            FileAction::BackupVault => self.app.open_backup_vault(),
            FileAction::Save => {
                self.save(false);
            }
            FileAction::SaveAs => {
                self.save(true);
            }
            FileAction::ImportStoryboardSvg => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Import SVG Drawing")
                    .add_filter("SVG image", &["svg"])
                    .pick_file()
                {
                    use std::io::Read;
                    let loaded = (|| -> Result<Vec<u8>, String> {
                        let mut bytes = Vec::new();
                        std::fs::File::open(&path)
                            .map_err(|error| error.to_string())?
                            .take(scrupulous_studio_doc::MAX_FILE_BYTES as u64 + 1)
                            .read_to_end(&mut bytes)
                            .map_err(|error| error.to_string())?;
                        if bytes.len() > scrupulous_studio_doc::MAX_FILE_BYTES {
                            return Err("SVG file exceeds 16 MiB".into());
                        }
                        Ok(bytes)
                    })();
                    match loaded.and_then(|bytes| self.app.import_storyboard_svg(&bytes)) {
                        Ok((count, warnings)) => {
                            self.app.status = format!(
                                "Imported {count} SVG object(s) from {}{}",
                                path.display(),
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
            FileAction::ExportStoryboardSvg => {
                if let Some(mut path) = rfd::FileDialog::new()
                    .set_title("Export SVG Drawing")
                    .add_filter("SVG image", &["svg"])
                    .set_file_name("storyboard-drawing.svg")
                    .save_file()
                {
                    if !path
                        .extension()
                        .and_then(|extension| extension.to_str())
                        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"))
                    {
                        path.set_extension("svg");
                    }
                    match self.app.export_storyboard_svg() {
                        Ok(svg) => match io::atomic_write(&path, svg.as_bytes()) {
                            Ok(()) => {
                                self.app.status = format!("Exported {}", path.display());
                            }
                            Err(error) => self.app.error = Some(error.to_string()),
                        },
                        Err(error) => self.app.error = Some(error),
                    }
                }
            }
            FileAction::Export(ext) => {
                if !(self.app.session.document.kind.is_screenplay()
                    || self.app.session.document.kind.is_long_form())
                {
                    self.app.error = Some("Export is only supported for writing documents.".into());
                    return;
                }
                let stem: String = self
                    .app
                    .session
                    .document
                    .title_page
                    .title
                    .chars()
                    .map(|c| {
                        if matches!(c, '/' | '\\' | ':') {
                            '_'
                        } else {
                            c
                        }
                    })
                    .take(100)
                    .collect();
                let stem = stem.trim();
                let default_name = if stem.is_empty() {
                    format!(
                        "{}.{ext}",
                        if self.app.session.document.kind.is_screenplay() {
                            "Screenplay"
                        } else {
                            self.app.session.document.kind.label()
                        }
                    )
                } else {
                    format!("{stem}.{ext}")
                };
                if let Some(mut path) = rfd::FileDialog::new()
                    .set_title(format!("Export {ext}"))
                    .add_filter(ext, &[ext])
                    .set_file_name(&default_name)
                    .save_file()
                {
                    if path.extension().is_none() {
                        path.set_extension(ext);
                    }
                    match io::write(&path, &self.app.session.document) {
                        Ok(()) => {
                            self.app.status = format!("Exported {}", path.display());
                        }
                        Err(e) => self.app.error = Some(e.to_string()),
                    }
                }
            }
            FileAction::ExportPdfWithOptions => {
                let Some(options) = self.app.take_pdf_export_options() else {
                    return;
                };
                if let Some(mut path) = rfd::FileDialog::new()
                    .set_title("Export PDF")
                    .add_filter("PDF", &["pdf"])
                    .set_file_name(self.app.pdf_export_filename())
                    .save_file()
                {
                    if path.extension().is_none() {
                        path.set_extension("pdf");
                    }
                    let result = scrupulous_switcher::pdf::write_with_options(
                        &self.app.session.document,
                        &options,
                    )
                    .map_err(|error| error.to_string())
                    .and_then(|bytes| {
                        io::atomic_write(&path, &bytes).map_err(|error| error.to_string())
                    });
                    match result {
                        Ok(()) => self.app.status = format!("Exported {}", path.display()),
                        Err(error) => self.app.error = Some(error),
                    }
                }
            }
            FileAction::ExportRasterPdf(mode) => self.app.open_raster_pdf_export_options(mode),
            FileAction::ExportMp4Video => {
                if !self.app.session.document.kind.is_screenplay() {
                    self.app.error =
                        Some("MP4 video export is only supported for Screenplay documents.".into());
                } else if self.mp4_export.is_some() {
                    self.app.status = "An MP4 export is already in progress".into();
                } else {
                    self.mp4_export_seconds = Some(50);
                }
            }
            FileAction::ExportRasterPdfWithOptions(mode) => {
                let Some(options) = self.app.take_pdf_export_options() else {
                    return;
                };
                self.start_raster_pdf_export(options, mode, ctx);
            }
            FileAction::ExportFormat(fmt) => {
                if !fmt.supports_document_kind(self.app.session.document.kind) {
                    self.app.error = Some(format!(
                        "{} export is not supported for {} documents.",
                        fmt.label(),
                        self.app.session.document.kind.label()
                    ));
                    return;
                }
                // Page-image formats require rendered pages. PNG can write a series of files,
                // and the archive workflows package rendered pages before saving one file.
                if fmt == scrupulous_switcher::ExportFormat::Png {
                    self.export_png_pages();
                    return;
                }
                if fmt == scrupulous_switcher::ExportFormat::Cbz {
                    self.export_cbz_pages();
                    return;
                }
                if fmt == scrupulous_switcher::ExportFormat::ZipSvg {
                    self.export_svg_pages_zip();
                    return;
                }
                if fmt.page_image_archive_format().is_some() {
                    self.export_page_images_zip(fmt);
                    return;
                }
                let export_options = if show_export_options {
                    match self.app.take_export_options(fmt) {
                        Some(options) => Some(options),
                        None => {
                            self.app.open_export_options(fmt);
                            return;
                        }
                    }
                } else {
                    self.app.take_export_options(fmt)
                };
                let stem: String = self
                    .app
                    .session
                    .document
                    .title_page
                    .title
                    .chars()
                    .map(|c| {
                        if matches!(c, '/' | '\\' | ':') {
                            '_'
                        } else {
                            c
                        }
                    })
                    .take(100)
                    .collect();
                let stem = stem.trim();
                let filename = if stem.is_empty() && self.app.session.document.kind.is_long_form() {
                    format!(
                        "{}.{}",
                        self.app.session.document.kind.label(),
                        fmt.extension()
                    )
                } else if stem.is_empty() {
                    fmt.default_filename().to_string()
                } else {
                    format!("{stem}.{}", fmt.extension())
                };

                let dialog = rfd::FileDialog::new()
                    .set_title(format!("Export {}", fmt.label()))
                    .set_file_name(&filename)
                    .add_filter(fmt.label(), &[fmt.extension()]);

                if let Some(mut path) = dialog.save_file() {
                    if path.extension().is_none() {
                        path.set_extension(fmt.extension());
                    }
                    // The menu selection controls the serializer. The dialog supplies the
                    // destination, even for formats that share the same suffix.
                    let with_cursor = fmt
                        .is_fdx()
                        .then(|| self.app.session.document_with_cursor_position());
                    let document = with_cursor.as_ref().unwrap_or(&self.app.session.document);
                    let encoded = if let Some(options) = &export_options {
                        scrupulous_switcher::encode_format_with_options(fmt, document, options)
                    } else {
                        scrupulous_switcher::encode_format(fmt, document)
                    };
                    match encoded {
                        Ok(bytes) => match io::atomic_write(&path, &bytes) {
                            Ok(()) => {
                                self.app.status = format!("Exported {}", path.display());
                            }
                            Err(e) => self.app.error = Some(e.to_string()),
                        },
                        Err(e) => self.app.error = Some(e.to_string()),
                    }
                }
            }
            FileAction::ImportFormat(fmt) => {
                if self.app.has_document()
                    && self.app.session.document.kind
                        != scrupulous_studio_doc::DocumentKind::Screenplay
                    && !matches!(
                        fmt,
                        scrupulous_switcher::ImportFormat::Epub
                            | scrupulous_switcher::ImportFormat::Fb2
                    )
                {
                    self.app.error =
                        Some("Importing formats is only supported for screenplays.".into());
                    return;
                }
                if fmt == scrupulous_switcher::ImportFormat::Debugging {
                    if let Some(source_path) = rfd::FileDialog::new()
                        .set_title("Select PDF for Import Debugging")
                        .add_filter("PDF", &["pdf"])
                        .pick_file()
                    {
                        let stem = source_path
                            .file_stem()
                            .map(|stem| stem.to_string_lossy().into_owned())
                            .filter(|stem| !stem.is_empty())
                            .unwrap_or_else(|| "import".into());
                        let default_name = format!("{stem}.pdf-import-debug.jsonl");
                        if let Some(mut output_path) = rfd::FileDialog::new()
                            .set_title("Save PDF Import Debug Bundle")
                            .add_filter("JSON Lines Debug Bundle", &["jsonl"])
                            .set_file_name(&default_name)
                            .save_file()
                        {
                            if !output_path
                                .extension()
                                .and_then(|extension| extension.to_str())
                                .is_some_and(|extension| extension.eq_ignore_ascii_case("jsonl"))
                            {
                                output_path.set_extension("jsonl");
                            }
                            self.start_pdf_load(
                                source_path,
                                PdfLoadDestination::Debugging { output_path },
                                ctx,
                            );
                        }
                    }
                    return;
                }
                let default_title = format!("Import {}", fmt.label());
                let adaptive_import = fmt == scrupulous_switcher::ImportFormat::AnySupported
                    && self.app.writer_preferences.adaptive_document_extension;
                let picked_path = if adaptive_import {
                    rfd::FileDialog::new().set_title(&default_title).pick_file()
                } else if fmt == scrupulous_switcher::ImportFormat::Scrivener {
                    rfd::FileDialog::new()
                        .set_title(&default_title)
                        .add_filter(fmt.label(), fmt.filter_extensions())
                        .pick_file()
                        .or_else(|| {
                            rfd::FileDialog::new()
                                .set_title("Select Scrivener Project (.scriv folder)")
                                .pick_folder()
                        })
                } else {
                    rfd::FileDialog::new()
                        .set_title(&default_title)
                        .add_filter(fmt.label(), fmt.filter_extensions())
                        .pick_file()
                };

                if let Some(path) = picked_path {
                    let path_extension = scrupulous_switcher::extension(&path);
                    if adaptive_import {
                        // Recognized scans use the PDF worker for OCR progress and review.
                        // Unknown non-scan files go through adaptive format probing.
                        if matches!(path_extension.as_str(), "pdf" | "png" | "cbz")
                            || file_contains_within(&path, b"%PDF-", 1024)
                            || file_is_adaptive_scan_image(&path)
                        {
                            self.start_pdf_load(path, PdfLoadDestination::Import, ctx);
                        } else {
                            self.start_adaptive_document_load(
                                path,
                                AdaptiveLoadDestination::Import,
                                ctx,
                            );
                        }
                        return;
                    }
                    if matches!(
                        scrupulous_switcher::extension(&path).as_str(),
                        "pdf" | "png" | "cbz"
                    ) && (matches!(
                        fmt,
                        scrupulous_switcher::ImportFormat::Pdf
                            | scrupulous_switcher::ImportFormat::Png
                            | scrupulous_switcher::ImportFormat::Cbz
                    ) || fmt == scrupulous_switcher::ImportFormat::AnySupported)
                    {
                        self.start_pdf_load(path, PdfLoadDestination::Import, ctx);
                        return;
                    }
                    let import_res: Result<scrupulous_studio_doc::Document, String> = if path
                        .is_dir()
                    {
                        // A Scrivener project directory needs its binder and component files.
                        // Archive imports go through the selected byte adapter below.
                        scrupulous_switcher::scrivener::read_path(&path).map_err(|e| e.to_string())
                    } else {
                        use std::io::Read;
                        let loaded = (|| -> Result<Vec<u8>, std::io::Error> {
                            let mut bytes = Vec::new();
                            let max_bytes = if fmt == scrupulous_switcher::ImportFormat::Pdf {
                                scrupulous_switcher::MAX_PDF_IMPORT_BYTES
                            } else if fmt == scrupulous_switcher::ImportFormat::PdfDebugBundle {
                                scrupulous_switcher::pdf_debug::MAX_PDF_DEBUG_BUNDLE_BYTES
                            } else {
                                scrupulous_switcher::max_input_bytes(&path)
                            };
                            std::fs::File::open(&path)?
                                .take(max_bytes as u64 + 1)
                                .read_to_end(&mut bytes)?;
                            Ok(bytes)
                        })();
                        loaded.map_err(|e| e.to_string()).and_then(|bytes| {
                            let decoded = if fmt == scrupulous_switcher::ImportFormat::AnySupported
                            {
                                scrupulous_switcher::decode_with_adaptive_document_extension(
                                    &path,
                                    &bytes,
                                    adaptive_import,
                                )
                                .or_else(|_| {
                                    scrupulous_switcher::decode_format_with_path(fmt, &path, &bytes)
                                })
                            } else {
                                scrupulous_switcher::decode_format_with_path(fmt, &path, &bytes)
                            };
                            decoded.map_err(|e| e.to_string())
                        })
                    };

                    match import_res {
                        Ok(document) => match Session::new(document) {
                            Ok(session) => {
                                if self.app.adopt_imported_session(session) {
                                    self.app.status = format!("Imported {}", path.display());
                                }
                            }
                            Err(error) => self.app.error = Some(error.to_string()),
                        },
                        Err(error) => self.app.error = Some(error),
                    }
                }
            }
            FileAction::ImportSubtitleVideo => {
                self.video_review.enter();
                self.app.error = None;
            }
            FileAction::AddPitchDeckPhoto(slide) => self.pick_pitch_deck_image(slide, false),
            FileAction::SetPitchDeckBackgroundImage(slide) => {
                self.pick_pitch_deck_image(slide, true)
            }
            FileAction::AddPdfDebugCorrection => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Open Completed PDF Import Debug Bundle")
                    .add_filter("PDF Import Debug Bundle", &["jsonl", "json"])
                    .pick_file()
                {
                    let loaded = (|| -> Result<Vec<u8>, String> {
                        use std::io::Read;
                        let mut bytes = Vec::new();
                        std::fs::File::open(&path)
                            .map_err(|error| error.to_string())?
                            .take(
                                scrupulous_switcher::pdf_debug::MAX_PDF_DEBUG_BUNDLE_BYTES as u64
                                    + 1,
                            )
                            .read_to_end(&mut bytes)
                            .map_err(|error| error.to_string())?;
                        if bytes.len() > scrupulous_switcher::pdf_debug::MAX_PDF_DEBUG_BUNDLE_BYTES
                        {
                            return Err("PDF import debug bundle is too large".into());
                        }
                        Ok(bytes)
                    })()
                    .and_then(|bytes| {
                        scrupulous_switcher::pdf_debug::read_bundle(&bytes)
                            .map_err(|error| error.to_string())
                    });
                    match loaded {
                        Ok(bundle) if bundle.import_completed => {
                            self.pdf_debug_correction = Some(PdfDebugCorrectionDialog {
                                path,
                                bundle,
                                page_number: String::new(),
                                category: scrupulous_switcher::pdf_debug::PdfDebugCorrectionCategory::TextRecognition,
                                incorrect_import: String::new(),
                                expected_result: String::new(),
                                details: String::new(),
                                error: None,
                            });
                        }
                        Ok(_) => {
                            self.app.error = Some(
                                "Corrections can only be added after PDF extraction has completed."
                                    .into(),
                            );
                        }
                        Err(error) => {
                            self.app.error = Some(format!(
                                "Could not open PDF import debug bundle {}: {error}",
                                path.display()
                            ));
                        }
                    }
                }
            }
            FileAction::SaveProject => {
                self.save_project(false);
            }
            FileAction::OpenProject => {
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("Scrupulous Project Workspace", &["scrupulous-project"])
                    .pick_file()
                {
                    self.open_project(&path);
                }
            }
            FileAction::ExportSchedule => {
                if self.app.session.document.kind != scrupulous_studio_doc::DocumentKind::Screenplay
                {
                    self.app.error =
                        Some("Exporting formats is only supported for screenplays.".into());
                    return;
                }
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("CSV", &["csv"])
                    .set_file_name("production.csv")
                    .save_file()
                {
                    let text = if self.app.view == scrupulous_studio_ui::View::Schedule {
                        scrupulous_studio_engine::production::schedule_csv(
                            &self.app.session.document,
                        )
                    } else {
                        scrupulous_studio_engine::production::breakdown_csv(
                            &self.app.session.document,
                        )
                    };
                    match io::atomic_write(&path, text.as_bytes()) {
                        Ok(()) => self.app.status = "Production report exported".into(),
                        Err(e) => self.app.error = Some(e.to_string()),
                    }
                }
            }
            FileAction::ExportAppearances(format, all) => {
                match self.app.appearance_export(format, all) {
                    Ok(bytes) => {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter(format.to_uppercase(), &[format])
                            .set_file_name(format!("appearances.{format}"))
                            .save_file()
                        {
                            match io::atomic_write(&path, &bytes) {
                                Ok(()) => self.app.status = "Appearance map exported".into(),
                                Err(e) => self.app.error = Some(e.to_string()),
                            }
                        }
                    }
                    Err(e) => self.app.error = Some(e),
                }
            }
            FileAction::ExportGenderAnalysis => match self.app.gender_analysis_pdf() {
                Ok(bytes) => {
                    if let Some(path) = rfd::FileDialog::new()
                        .set_title("Export Gender Analysis")
                        .add_filter("PDF report", &["pdf"])
                        .set_file_name("gender-analysis.pdf")
                        .save_file()
                    {
                        match io::atomic_write(&path, &bytes) {
                            Ok(()) => self.app.status = "Gender Analysis report exported".into(),
                            Err(e) => self.app.error = Some(e.to_string()),
                        }
                    }
                }
                Err(e) => self.app.error = Some(e),
            },
            FileAction::BatchWatermark => {
                let mut texts = self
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
                    .collect::<Vec<_>>();
                if self.app.batch_watermark_custom_enabled
                    && !self.app.batch_watermark_custom.trim().is_empty()
                {
                    texts.push(self.app.batch_watermark_custom.trim().to_string());
                }
                let recipients = self
                    .app
                    .batch_watermark_recipients
                    .lines()
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned)
                    .collect::<Vec<_>>();
                if let Some(folder) = rfd::FileDialog::new()
                    .set_title("Choose Batch Watermark Output Folder")
                    .pick_folder()
                {
                    let mut generated = true;
                    for text in texts {
                        let filename = format!(
                            "{}.pdf",
                            text.to_lowercase()
                                .chars()
                                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                                .collect::<String>()
                        );
                        let options = scrupulous_switcher::pdf::PdfExportOptions::default()
                            .with_watermark_options(
                                WatermarkOptions::new(text.clone())
                                    .with_random_noise(self.app.batch_watermark_random_noise),
                            );
                        match scrupulous_switcher::pdf::write_with_options(
                            &self.app.session.document,
                            &options,
                        ) {
                            Ok(bytes) => {
                                if let Err(e) = io::atomic_write(&folder.join(filename), &bytes) {
                                    self.app.error = Some(e.to_string());
                                    generated = false;
                                    break;
                                }
                            }
                            Err(e) => {
                                self.app.error = Some(e.to_string());
                                generated = false;
                                break;
                            }
                        }
                    }
                    if generated && !recipients.is_empty() {
                        let recipient_refs =
                            recipients.iter().map(String::as_str).collect::<Vec<_>>();
                        let options = PdfExportOptions::default().with_watermark_options(
                            WatermarkOptions::new("CONFIDENTIAL - {{Recipient}}")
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
                                    if let Err(error) =
                                        io::atomic_write(&folder.join(filename), &bytes)
                                    {
                                        self.app.error = Some(error.to_string());
                                        generated = false;
                                        break;
                                    }
                                }
                            }
                            Err(error) => {
                                self.app.error = Some(error.to_string());
                                generated = false;
                            }
                        }
                    }
                    if generated {
                        self.app.status =
                            format!("Generated batch watermarks in {}", folder.display());
                    }
                }
            }
            FileAction::InsertTitleImage => {
                if let Some(path) = rfd::FileDialog::new()
                    .set_title("Insert title-page image")
                    .add_filter("PNG image", &["png"])
                    .add_filter("SVG image", &["svg"])
                    .pick_file()
                {
                    use std::io::Read;
                    let loaded = (|| -> Result<Vec<u8>, std::io::Error> {
                        let mut bytes = Vec::new();
                        std::fs::File::open(path)?
                            .take(8 * 1024 * 1024 + 1)
                            .read_to_end(&mut bytes)?;
                        Ok(bytes)
                    })();
                    match loaded
                        .map_err(|e| e.to_string())
                        .and_then(|bytes| self.app.insert_title_image(bytes))
                    {
                        Ok(()) => self.app.status = "Title-page image inserted".into(),
                        Err(e) => self.app.error = Some(e),
                    }
                }
            }
            FileAction::PrintTitlePage => {
                if let Some(mut path) = rfd::FileDialog::new()
                    .set_title("Print title page to PDF")
                    .add_filter("PDF", &["pdf"])
                    .set_file_name("Title Page.pdf")
                    .save_file()
                {
                    if path.extension().is_none() {
                        path.set_extension("pdf");
                    }
                    match scrupulous_switcher::pdf::write_title_page(&self.app.session.document)
                        .map_err(|e| e.to_string())
                        .and_then(|bytes| {
                            io::atomic_write(&path, &bytes).map_err(|e| e.to_string())
                        }) {
                        Ok(()) => {
                            self.app.status = format!("Title page printed to {}", path.display())
                        }
                        Err(e) => self.app.error = Some(e),
                    }
                }
            }
            FileAction::Quit => {
                self.allow_close = true;
                let _ = scrupulous_suggest::save_user_dictionary(&self.custom_dict_file, &[]);
                let _ = std::fs::remove_file(&self.recovery_file);
                close_app(ctx);
            }
        }
    }
    fn save_project(&mut self, force_dialog: bool) -> bool {
        let default_filename = self
            .video_review
            .workspace_filename()
            .unwrap_or_else(|| "Workspace.scrupulous-project".into());
        let current_workspace_path = (!force_dialog)
            .then(|| self.app.library_path.clone())
            .flatten()
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "scrupulous-project")
            });
        let path = current_workspace_path.or_else(|| {
            rfd::FileDialog::new()
                .add_filter("Scrupulous Project Workspace", &["scrupulous-project"])
                .set_file_name(&default_filename)
                .save_file()
        });
        let Some(mut path) = path else {
            return false;
        };
        if !path
            .extension()
            .is_some_and(|extension| extension == "scrupulous-project")
        {
            path.set_extension("scrupulous-project");
        }
        let before_session = self.app.session.document.clone();
        if let Err(e) = self.app.sync_current() {
            self.app.session.document = before_session;
            self.app.error = Some(e);
            return false;
        }
        let mut library = self.app.library.clone();
        for project in &mut library.projects {
            project.documents.retain(|document| {
                !scrupulous_studio_ui::is_document_empty(
                    &document.document,
                    document.path.as_deref(),
                )
            });
        }
        let active_document_saved = library
            .projects
            .iter()
            .flat_map(|project| &project.documents)
            .any(|document| document.id == self.app.active_document);
        let saved_review_dir = match self.video_review.save_workspace_media(&path) {
            Ok(media_dir) => media_dir,
            Err(error) => {
                self.app.session.document = before_session;
                self.app.error = Some(error);
                return false;
            }
        };
        let includes_video_review = saved_review_dir.is_some();
        match scrupulous_studio_engine::library::save(&path, &library) {
            Ok(()) => {
                if active_document_saved {
                    self.app.library = library;
                    self.app.library_path = Some(path);
                    self.app.checkpoint_library();
                } else {
                    let saved_path = path.clone();
                    if let Err(error) = self.app.load_library(library, Some(saved_path)) {
                        self.app.error = Some(error);
                        return false;
                    }
                }
                if let Some(media_dir) = saved_review_dir {
                    self.video_review.workspace_media_saved(media_dir);
                }
                self.app.status = if includes_video_review {
                    "Project workspace and video review saved".into()
                } else {
                    "Project workspace saved".into()
                };
                let _ = std::fs::remove_file(&self.recovery_file);
                true
            }
            Err(e) => {
                self.app.session.document = before_session;
                let _ = self.app.sync_current();
                self.app.error = Some(e.to_string());
                false
            }
        }
    }
    fn open_project(&mut self, path: &Path) -> bool {
        match scrupulous_studio_engine::library::open(path) {
            Ok(library) => {
                if let Err(e) = self.app.load_library(library, Some(path.to_path_buf())) {
                    self.app.error = Some(e);
                    return false;
                }
                if let Err(error) = self.video_review.load_workspace_media(path) {
                    self.app.error = Some(error);
                }
                self.app.status = format!("Opened {}", path.display());
                true
            }
            Err(e) => {
                self.app.error = Some(e.to_string());
                false
            }
        }
    }
    fn open(&mut self, path: &Path) -> bool {
        match Session::open_with_adaptive_document_extension(
            path,
            self.app.writer_preferences.adaptive_document_extension,
        ) {
            Ok(session) => {
                let adopted = if io::is_external_document(path) {
                    self.app.adopt_imported_session(session)
                } else {
                    self.app.adopt_session(session)
                };
                if !adopted {
                    return false;
                }
                self.app.status = format!("Opened {}", path.display());
                true
            }
            Err(e) => {
                self.app.error = Some(e.to_string());
                false
            }
        }
    }
    fn poll_finder_open_document(&mut self, ctx: &egui::Context) {
        if self.pending.is_some()
            || self.pdf_load.is_some()
            || self.adaptive_load.is_some()
            || self.pdf_review.is_some()
        {
            return;
        }
        let Ok(path) = self.finder_open_receiver.try_recv() else {
            return;
        };
        if scrupulous_studio_engine::library::is_workspace(&path) {
            self.open_project(&path);
        } else {
            self.open(&path);
        }
        ctx.request_repaint();
    }
    fn start_raster_pdf_export(
        &mut self,
        options: PdfExportOptions,
        mode: RasterPdfMode,
        ctx: &egui::Context,
    ) {
        if self.raster_pdf_export.is_some() {
            self.app.status = "A PDF export is already in progress".into();
            return;
        }
        let document = &self.app.session.document;
        if !mode.supports_document_kind(document.kind) {
            return;
        }
        let filename = self.app.pdf_export_filename();
        let Some(mut path) = rfd::FileDialog::new()
            .set_title(mode.export_title())
            .add_filter(mode.label(), &["pdf"])
            .set_file_name(&filename)
            .save_file()
        else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension("pdf");
        }
        let document = document.clone();
        let worker_path = path.clone();
        let worker_ctx = ctx.clone();
        let (sender, receiver) = mpsc::channel();
        match thread::Builder::new()
            .name("scrupulous-studio-raster-pdf-export".into())
            .spawn(move || {
                let report = |progress| {
                    let _ = sender.send(RasterPdfExportMessage::Progress(progress));
                    worker_ctx.request_repaint();
                };
                let result = (|| -> Result<(), Box<dyn std::error::Error>> {
                    let mut export = RasterPdfExport::new(&document, &options, mode)?;
                    report(export.progress());
                    while export.advance()? {
                        report(export.progress());
                    }
                    io::atomic_write(&worker_path, &export.finish()?)?;
                    Ok(())
                })()
                .map_err(|error| error.to_string());
                let _ = sender.send(RasterPdfExportMessage::Finished(result));
                worker_ctx.request_repaint();
            }) {
            Ok(_) => {
                self.raster_pdf_export = Some(ActiveRasterPdfExport {
                    receiver,
                    progress: RasterPdfProgress::Preparing,
                    mode,
                    path,
                });
                ctx.request_repaint();
            }
            Err(error) => self.app.error = Some(format!("Could not start PDF export: {error}")),
        }
    }

    fn poll_raster_pdf_export(&mut self, ctx: &egui::Context) {
        let Some(active) = &mut self.raster_pdf_export else {
            return;
        };
        let result = loop {
            match active.receiver.try_recv() {
                Ok(RasterPdfExportMessage::Progress(progress)) => active.progress = progress,
                Ok(RasterPdfExportMessage::Finished(result)) => break result,
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(Duration::from_millis(100));
                    return;
                }
                Err(TryRecvError::Disconnected) => {
                    break Err("PDF export stopped unexpectedly.".into());
                }
            }
        };
        match result {
            Ok(()) => {
                self.app.status = format!(
                    "Exported {} to {}",
                    active.mode.label(),
                    active.path.display()
                )
            }
            Err(error) => self.app.error = Some(error),
        }
        self.raster_pdf_export = None;
        ctx.request_repaint();
    }
    fn show_mp4_export_options(&mut self, ctx: &egui::Context) {
        let Some(mut seconds_per_page) = self.mp4_export_seconds else {
            return;
        };
        let mut open = true;
        let mut export = false;
        let mut cancel = false;
        egui::Window::new("Export MP4 Video")
            .id(egui::Id::NULL.with("mp4-export-options"))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .show(ctx, |ui| {
                ui.add(
                    egui::Slider::new(&mut seconds_per_page, 1..=120)
                        .text("Seconds per page")
                        .suffix(" sec"),
                );
                ui.label("The exported video will have no audio.");
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Export MP4…").clicked() {
                        export = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });

        if export {
            self.mp4_export_seconds = None;
            self.export_mp4_video(seconds_per_page);
        } else if cancel || !open {
            self.mp4_export_seconds = None;
        } else {
            self.mp4_export_seconds = Some(seconds_per_page);
        }
    }
    fn export_mp4_video(&mut self, seconds_per_page: u32) {
        let document = &self.app.session.document;
        let stem: String = document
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
            .collect();
        let stem = stem.trim();
        let filename = if stem.is_empty() {
            "Screenplay.mp4".to_owned()
        } else {
            format!("{stem}.mp4")
        };
        let Some(mut path) = rfd::FileDialog::new()
            .set_title("Export MP4 Video")
            .add_filter("MP4 Video", &["mp4"])
            .set_file_name(&filename)
            .save_file()
        else {
            return;
        };
        if !path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("mp4"))
        {
            path.set_extension("mp4");
        }
        let document = self.app.session.document.clone();
        let (sender, receiver) = mpsc::channel();
        let worker_sender = sender.clone();
        let worker = thread::Builder::new()
            .name("scrupulous-studio-mp4-export".into())
            .spawn(move || {
                let _ = worker_sender.send(Mp4ExportMessage::Progress {
                    phase: "Rendering page images",
                    fraction: 0.0,
                });
                let pages =
                    match scrupulous_studio_ui::snapshot::render_document_png_pages_with_progress(
                        &document,
                        |completed, total| {
                            let fraction = if total == 0 {
                                0.7
                            } else {
                                completed as f32 / total as f32 * 0.7
                            };
                            let _ = worker_sender.send(Mp4ExportMessage::Progress {
                                phase: "Rendering page images",
                                fraction,
                            });
                        },
                    ) {
                        Ok(pages) => pages,
                        Err(error) => {
                            let _ = sender.send(Mp4ExportMessage::Finished(Err(format!(
                                "Could not render screenplay pages: {error}"
                            ))));
                            return;
                        }
                    };
                if pages.is_empty() {
                    let _ = sender.send(Mp4ExportMessage::Finished(Err(
                        "There are no pages to export as an MP4 video.".into(),
                    )));
                    return;
                }
                let _ = worker_sender.send(Mp4ExportMessage::Progress {
                    phase: "Encoding video",
                    fraction: 0.7,
                });
                let result = mp4_export::write_mp4_with_progress(
                    &pages,
                    seconds_per_page,
                    &path,
                    |completed, total| {
                        let fraction = if total == 0 {
                            1.0
                        } else {
                            0.7 + completed as f32 / total as f32 * 0.3
                        };
                        let _ = worker_sender.send(Mp4ExportMessage::Progress {
                            phase: "Encoding video",
                            fraction,
                        });
                    },
                )
                .map(|()| path.clone());
                let _ = sender.send(Mp4ExportMessage::Finished(result));
            });
        match worker {
            Ok(_) => {
                self.mp4_export = Some(ActiveMp4Export {
                    receiver,
                    phase: "Rendering page images",
                    fraction: 0.0,
                });
            }
            Err(error) => {
                self.app.error = Some(format!("Could not start MP4 export: {error}"));
            }
        }
    }
    fn poll_mp4_export(&mut self, ctx: &egui::Context) {
        let finished = {
            let Some(active) = &mut self.mp4_export else {
                return;
            };
            let mut finished = None;
            loop {
                match active.receiver.try_recv() {
                    Ok(Mp4ExportMessage::Progress { phase, fraction }) => {
                        active.phase = phase;
                        active.fraction = fraction.clamp(0.0, 1.0);
                    }
                    Ok(Mp4ExportMessage::Finished(result)) => {
                        finished = Some(result);
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        finished = Some(Err("MP4 export stopped unexpectedly.".into()));
                        break;
                    }
                }
            }
            finished
        };
        if let Some(result) = finished {
            self.mp4_export = None;
            match result {
                Ok(path) => {
                    self.app.status = format!("Exported silent MP4 video to {}", path.display())
                }
                Err(error) => self.app.error = Some(error),
            }
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }
    fn show_mp4_export_progress(&self, ctx: &egui::Context) {
        let Some(active) = &self.mp4_export else {
            return;
        };
        egui::Window::new("Exporting MP4 Video")
            .id(egui::Id::NULL.with("mp4-export-progress"))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(active.phase);
                ui.add(
                    egui::ProgressBar::new(active.fraction)
                        .show_percentage()
                        .animate(active.fraction < 1.0),
                );
                ui.label("You can keep working while the video is exported.");
            });
    }
    fn export_png_pages(&mut self) {
        let Some(folder) = rfd::FileDialog::new()
            .set_title("Choose folder for PNG page images")
            .pick_folder()
        else {
            return;
        };
        let document = &self.app.session.document;
        let pages = match scrupulous_studio_ui::snapshot::render_document_png_pages(document) {
            Ok(pages) => pages,
            Err(error) => {
                self.app.error = Some(format!("Could not render PNG pages: {error}"));
                return;
            }
        };
        if pages.is_empty() {
            self.app.error = Some("There are no pages to export as PNG images.".into());
            return;
        }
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
        let output_paths = pages
            .iter()
            .enumerate()
            .map(|(index, _)| {
                let page_name = if has_title_page && index == 0 {
                    format!("{stem} - Title Page.png")
                } else {
                    let page_number = if has_title_page { index } else { index + 1 };
                    format!("{stem} - Page {page_number:03}.png")
                };
                folder.join(page_name)
            })
            .collect::<Vec<_>>();
        if let Some(existing) = output_paths.iter().find(|path| path.exists()) {
            self.app.error = Some(format!(
                "PNG export would overwrite an existing file: {}",
                existing.display()
            ));
            return;
        }
        for (path, bytes) in output_paths.iter().zip(pages.iter()) {
            if let Err(error) = io::atomic_write(path, bytes) {
                self.app.error = Some(format!("Could not save {}: {error}", path.display()));
                return;
            }
        }
        self.app.status = format!(
            "Exported {} PNG page image(s) to {}",
            output_paths.len(),
            folder.display()
        );
    }
    fn export_cbz_pages(&mut self) {
        let mut stem = self
            .app
            .session
            .document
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
        let Some(mut path) = rfd::FileDialog::new()
            .set_title("Export Comic Book Archive")
            .add_filter("Comic Book Archive (.cbz, lossy WebP pages)", &["cbz"])
            .set_file_name(format!("{stem}.cbz"))
            .save_file()
        else {
            return;
        };
        if path.extension().is_none() {
            path.set_extension("cbz");
        }
        let pages = match scrupulous_studio_ui::snapshot::render_document_png_pages(
            &self.app.session.document,
        ) {
            Ok(pages) => pages,
            Err(error) => {
                self.app.error = Some(format!("Could not render CBZ pages: {error}"));
                return;
            }
        };
        let page_count = pages.len();
        let result = scrupulous_switcher::cbz::write_webp_pages(&pages)
            .map_err(|error| error.to_string())
            .and_then(|bytes| io::atomic_write(&path, &bytes).map_err(|error| error.to_string()));
        match result {
            Ok(()) => {
                self.app.status = format!(
                    "Exported {page_count} compressed WebP page image(s) as {}",
                    path.display()
                );
            }
            Err(error) => self.app.error = Some(format!("Could not export CBZ: {error}")),
        }
    }
    fn export_page_images_zip(&mut self, format: scrupulous_switcher::ExportFormat) {
        let Some(image_format) = format.page_image_archive_format() else {
            return;
        };
        let filename_stem = self
            .app
            .session
            .path
            .as_deref()
            .and_then(Path::file_stem)
            .map(|stem| stem.to_string_lossy().into_owned());
        let script_name = scrupulous_switcher::page_images_zip::script_name(
            filename_stem.as_deref(),
            &self.app.session.document.title_page.title,
        );
        let Some(mut path) = rfd::FileDialog::new()
            .set_title(format!("Export {}", format.label()))
            .add_filter(format.label(), &["zip"])
            .set_file_name(format!("{script_name}.zip"))
            .save_file()
        else {
            return;
        };
        path.set_extension("zip");
        let pages = match scrupulous_studio_ui::snapshot::render_document_png_pages(
            &self.app.session.document,
        ) {
            Ok(pages) => pages,
            Err(error) => {
                self.app.error = Some(format!("Could not render page images: {error}"));
                return;
            }
        };
        let page_count = pages.len();
        let result =
            scrupulous_switcher::page_images_zip::write_pages(&pages, &script_name, image_format)
                .map_err(|error| error.to_string())
                .and_then(|bytes| {
                    io::atomic_write(&path, &bytes).map_err(|error| error.to_string())
                });
        match result {
            Ok(()) => {
                self.app.status = format!(
                    "Exported {page_count} {} page image(s) as {}",
                    image_format.extension().to_ascii_uppercase(),
                    path.display()
                );
            }
            Err(error) => {
                self.app.error = Some(format!("Could not export page-image ZIP: {error}"));
            }
        }
    }
    fn export_svg_pages_zip(&mut self) {
        let filename_stem = self
            .app
            .session
            .path
            .as_deref()
            .and_then(Path::file_stem)
            .map(|stem| stem.to_string_lossy().into_owned());
        let script_name = scrupulous_switcher::page_images_zip::script_name(
            filename_stem.as_deref(),
            &self.app.session.document.title_page.title,
        );
        let Some(mut path) = rfd::FileDialog::new()
            .set_title("Export SVG page images")
            .add_filter("SVG page images (.zip)", &["zip"])
            .set_file_name(format!("{script_name}.zip"))
            .save_file()
        else {
            return;
        };
        path.set_extension("zip");
        let result = scrupulous_switcher::page_images_zip::write_svg_pages(
            &self.app.session.document,
            &script_name,
        )
        .map_err(|error| error.to_string())
        .and_then(|bytes| io::atomic_write(&path, &bytes).map_err(|error| error.to_string()));
        match result {
            Ok(()) => self.app.status = format!("Exported SVG page images as {}", path.display()),
            Err(error) => self.app.error = Some(format!("Could not export SVG page ZIP: {error}")),
        }
    }
    fn start_adaptive_document_load(
        &mut self,
        path: PathBuf,
        destination: AdaptiveLoadDestination,
        ctx: &egui::Context,
    ) {
        if self.adaptive_load.is_some() || self.pdf_load.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let worker_sender = sender.clone();
        let worker_path = path.clone();
        let worker_ctx = ctx.clone();
        let preferences = self.app.writer_preferences.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = cancelled.clone();
        self.adaptive_load = Some(ActiveAdaptiveLoad {
            path,
            destination,
            receiver,
            cancelled,
            phase: "Preparing document scan",
            fraction: 0.0,
        });

        let worker = move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                (|| -> Result<Session, String> {
                    use std::io::Read;
                    let file = std::fs::File::open(&worker_path)
                        .map_err(|error| error.to_string())?;
                    let max_bytes = scrupulous_switcher::max_input_bytes_with_adaptive_document_extension(
                        &worker_path,
                        true,
                    );
                    let total_bytes = file.metadata().ok().map(|metadata| metadata.len());
                    let _ = worker_sender.send(AdaptiveLoadMessage::Progress {
                        phase: "Reading file",
                        fraction: 0.02,
                    });
                    let mut reader = file.take(max_bytes as u64 + 1);
                    let mut bytes = Vec::new();
                    let mut chunk = [0u8; 64 * 1024];
                    loop {
                        if worker_cancelled.load(Ordering::Relaxed) {
                            return Err("Adaptive import cancelled".into());
                        }
                        let count = reader.read(&mut chunk).map_err(|error| error.to_string())?;
                        if count == 0 {
                            break;
                        }
                        bytes.extend_from_slice(&chunk[..count]);
                        if bytes.len() > max_bytes {
                            return Err(format!(
                                "File exceeds {} MiB limit",
                                max_bytes / (1024 * 1024)
                            ));
                        }
                        let fraction = total_bytes
                            .filter(|total| *total > 0)
                            .map(|total| 0.2 * bytes.len() as f32 / total as f32)
                            .unwrap_or(0.1)
                            .clamp(0.02, 0.2);
                        let _ = worker_sender.send(AdaptiveLoadMessage::Progress {
                            phase: "Reading file",
                            fraction,
                        });
                        worker_ctx.request_repaint();
                    }
                    if worker_cancelled.load(Ordering::Relaxed) {
                        return Err("Adaptive import cancelled".into());
                    }
                    let decoded = scrupulous_switcher::decode_with_adaptive_document_extension_and_progress(
                        &worker_path,
                        &bytes,
                        true,
                        |stage| {
                            let (phase, fraction) = match stage {
                                scrupulous_switcher::AdaptiveImportStage::CheckingSignatures => {
                                    ("Checking file signatures", 0.3)
                                }
                                scrupulous_switcher::AdaptiveImportStage::CheckingDocumentText => {
                                    ("Checking document structure", 0.55)
                                }
                                scrupulous_switcher::AdaptiveImportStage::CheckingMarkupText => {
                                    ("Checking markup structure", 0.64)
                                }
                                scrupulous_switcher::AdaptiveImportStage::CheckingScreenplayText => {
                                    ("Checking screenplay structure", 0.72)
                                }
                                scrupulous_switcher::AdaptiveImportStage::CheckingTimedText => {
                                    ("Checking timed text", 0.81)
                                }
                                scrupulous_switcher::AdaptiveImportStage::ImportingDetectedFormat => {
                                    ("Importing detected content", 0.9)
                                }
                                scrupulous_switcher::AdaptiveImportStage::ScanningImagePages => {
                                    ("Recognizing image archive pages", 0.9)
                                }
                            };
                            let _ = worker_sender.send(AdaptiveLoadMessage::Progress {
                                phase,
                                fraction,
                            });
                            worker_ctx.request_repaint();
                            !worker_cancelled.load(Ordering::Relaxed)
                        }
                    )
                    .map_err(|error| error.to_string())?;
                    if worker_cancelled.load(Ordering::Relaxed) {
                        return Err("Adaptive import cancelled".into());
                    }
                    let mut session = Session::new(decoded).map_err(|error| error.to_string())?;
                    if matches!(destination, AdaptiveLoadDestination::Open) {
                        session.set_import_page_goal();
                    }
                    let session = if matches!(destination, AdaptiveLoadDestination::Import)
                        || io::is_external_document(&worker_path)
                    {
                        ScriptApp::prepare_imported_session_for_adoption(session, preferences)?
                    } else {
                        ScriptApp::prepare_session_for_adoption(session, preferences)?
                    };
                    let _ = worker_sender.send(AdaptiveLoadMessage::Progress {
                        phase: "Preparing imported document",
                        fraction: 0.94,
                    });
                    Ok(session)
                })()
            }))
            .unwrap_or_else(|panic| {
                let detail = panic
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| panic.downcast_ref::<&str>().copied())
                    .unwrap_or("non-string panic payload");
                Err(format!("Adaptive import worker panicked: {detail}"))
            });
            let _ = sender.send(AdaptiveLoadMessage::Finished(result));
            worker_ctx.request_repaint();
        };

        if let Err(error) = thread::Builder::new()
            .name("scrupulous-studio-adaptive-document-scan".into())
            .spawn(worker)
        {
            self.adaptive_load = None;
            self.app.error = Some(format!("Could not start document scan: {error}"));
        }
        ctx.request_repaint();
    }

    fn poll_adaptive_document_load(&mut self, ctx: &egui::Context) {
        let mut finished = None;
        if let Some(active) = &mut self.adaptive_load {
            loop {
                match active.receiver.try_recv() {
                    Ok(AdaptiveLoadMessage::Progress { phase, fraction }) => {
                        active.phase = phase;
                        active.fraction = fraction.clamp(0.0, 1.0);
                    }
                    Ok(AdaptiveLoadMessage::Finished(result)) => {
                        finished = Some(result);
                        break;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        finished = Some(Err("Document scan stopped unexpectedly".into()));
                        break;
                    }
                }
            }
        }
        if let Some(result) = finished {
            if let Some(active) = self.adaptive_load.take() {
                let was_cancelled = active.cancelled.load(Ordering::Relaxed);
                match result {
                    Ok(session) => {
                        if self.app.adopt_prepared_session(session) {
                            self.app.status = match active.destination {
                                AdaptiveLoadDestination::Open => {
                                    format!("Opened {}", active.path.display())
                                }
                                AdaptiveLoadDestination::Import => {
                                    format!("Imported {}", active.path.display())
                                }
                            };
                        }
                    }
                    Err(error) if was_cancelled || error == "Adaptive import cancelled" => {
                        self.app.status = "Document scan cancelled".into();
                    }
                    Err(error) => self.app.error = Some(error),
                }
            }
        }
        if self.adaptive_load.is_some() {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }

    fn show_adaptive_document_load(&mut self, ctx: &egui::Context) {
        let Some(active) = &mut self.adaptive_load else {
            return;
        };
        let filename = active
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Unknown document".into());
        let cancelling = active.cancelled.load(Ordering::Relaxed);
        egui::Window::new("Scanning Document Formats")
            .id(egui::Id::unique("adaptive-document-scan-progress"))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_min_width(300.0);
                ui.label(filename);
                ui.label(if cancelling {
                    "Cancelling scan…"
                } else {
                    active.phase
                });
                ui.add(
                    egui::ProgressBar::new(active.fraction)
                        .desired_width(ui.available_width())
                        .animate(active.fraction < 1.0),
                );
                if ui
                    .add_enabled(!cancelling, egui::Button::new("Cancel Scan"))
                    .clicked()
                {
                    active.cancelled.store(true, Ordering::Relaxed);
                }
            });
    }

    fn start_pdf_load(
        &mut self,
        path: PathBuf,
        destination: PdfLoadDestination,
        ctx: &egui::Context,
    ) {
        if self.pdf_load.is_some() || self.adaptive_load.is_some() {
            return;
        }

        let (sender, receiver) = mpsc::channel();
        let worker_path = path.clone();
        let path_extension = scrupulous_switcher::extension(&path);
        let is_image = file_is_adaptive_scan_image(&path);
        let is_cbz = path_extension == "cbz";
        let source_label = if is_image {
            "Image scan import"
        } else if is_cbz {
            "CBZ import"
        } else {
            "PDF import"
        };
        let worker_destination = destination.clone();
        let worker_ctx = ctx.clone();
        let preferences = self.app.writer_preferences.clone();
        let updates = Arc::new(Mutex::new(None));
        let worker_updates = updates.clone();
        let cancelled = Arc::new(AtomicBool::new(false));
        let worker_cancelled = cancelled.clone();
        let show_progress = Arc::new(AtomicBool::new(false));
        let worker_show_progress = show_progress.clone();
        let filename = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| {
                if is_image {
                    "Image scan"
                } else if is_cbz {
                    "CBZ archive"
                } else {
                    "PDF document"
                }
                .into()
            });
        self.pdf_load = Some(ActivePdfLoad {
            path,
            destination,
            receiver,
            updates,
            cancelled,
            show_progress,
            preview: scrupulous_studio_ui::PdfImportPreview::new(filename),
        });

        let worker = move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                (|| -> Result<PdfLoadResult, String> {
                    use std::io::Read;
                    let mut bytes = Vec::new();
                    std::fs::File::open(&worker_path)
                        .map_err(|error| error.to_string())?
                        .take(scrupulous_switcher::MAX_CBZ_IMPORT_BYTES as u64 + 1)
                        .read_to_end(&mut bytes)
                        .map_err(|error| error.to_string())?;
                    let mut snapshot = scrupulous_studio_ui::PdfImportSnapshot::default();
                    let mut debug_capture =
                        scrupulous_switcher::pdf_debug::PdfDebugCapture::default();
                    let capture_debug =
                        matches!(&worker_destination, PdfLoadDestination::Debugging { .. });
                    let mut page_elements = Vec::new();
                    let filename = worker_path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_else(|| {
                            if is_image {
                                "source-image"
                            } else if is_cbz {
                                "source.cbz"
                            } else {
                                "source.pdf"
                            }
                            .into()
                        });
                    let mut observe =
                        |event: scrupulous_switcher::pdf_import::PdfImportEvent<'_>| {
                        if worker_cancelled.load(Ordering::Relaxed) {
                            return false;
                        }
                        let has_scan_image = matches!(
                            &event,
                            scrupulous_switcher::pdf_import::PdfImportEvent::PageImage { .. }
                        );
                        if capture_debug {
                            debug_capture.observe(&event);
                        }
                        if let scrupulous_switcher::pdf_import::PdfImportEvent::ScreenplayPage {
                            index,
                            elements,
                            ..
                        } = &event
                        {
                            page_elements.extend(
                                elements
                                    .iter()
                                    .map(|element| (element.id, *index + 1)),
                            );
                        }
                        if matches!(
                            &event,
                            scrupulous_switcher::pdf_import::PdfImportEvent::LayoutReady { .. }
                                | scrupulous_switcher::pdf_import::PdfImportEvent::ScanRecognition(
                                    _
                                )
                                | scrupulous_switcher::pdf_import::PdfImportEvent::OrientationAttempts(
                                    _
                                )
                                | scrupulous_switcher::pdf_import::PdfImportEvent::ScreenplayBodyStart {
                                    ..
                                }
                                | scrupulous_switcher::pdf_import::PdfImportEvent::ScreenplayPage {
                                    ..
                                }
                        ) {
                            return !worker_cancelled.load(Ordering::Relaxed);
                        }
                        snapshot.apply(event);
                        if let Ok(mut latest) = worker_updates.lock() {
                            *latest = Some(snapshot.clone());
                        }
                        if has_scan_image {
                            worker_show_progress.store(true, Ordering::Relaxed);
                        }
                        worker_ctx.request_repaint();
                        !worker_cancelled.load(Ordering::Relaxed)
                    };
                    let imported = if is_image {
                        scrupulous_switcher::png_import::read_adaptive_image_with_updates(
                            &bytes,
                            &mut observe,
                        )
                    } else if is_cbz {
                        scrupulous_switcher::cbz_import::read_with_updates(&bytes, &mut observe)
                    } else {
                        scrupulous_switcher::decode_pdf_with_updates(&bytes, &mut observe)
                    };
                    let document = match imported {
                        Ok(document) => document,
                        Err(import_error) => {
                            if let PdfLoadDestination::Debugging { output_path } =
                                &worker_destination
                            {
                                let saved =
                                    scrupulous_switcher::pdf_debug::write_failure_bundle(
                                        &filename,
                                        &bytes,
                                        &debug_capture.pages,
                                        &import_error.to_string(),
                                    )
                                    .map_err(|error| error.to_string())
                                    .and_then(|bundle| {
                                        io::atomic_write(output_path, &bundle)
                                            .map_err(|error| error.to_string())
                                    });
                                return Err(match saved {
                                    Ok(()) => format!(
                                        "PDF import failed: {import_error}. A partial debug bundle was saved to {}.",
                                        output_path.display()
                                    ),
                                    Err(save_error) => format!(
                                        "PDF import failed: {import_error}. The partial debug bundle could not be saved: {save_error}"
                                    ),
                                });
                            }
                            return Err(import_error.to_string());
                        }
                    };
                    if worker_cancelled.load(Ordering::Relaxed) {
                        return Err(format!("{source_label} cancelled"));
                    }
                    let mut document = document;
                    if (is_image || is_cbz || path_extension != "pdf")
                        && matches!(
                            document.title_page.title.trim(),
                            "" | "Untitled Screenplay" | "Untitled Subtitles"
                        )
                    {
                        if let Some(stem) = worker_path.file_stem().filter(|stem| !stem.is_empty()) {
                            document.title_page.title = stem.to_string_lossy().into_owned();
                        }
                    }
                    let mut session = Session::new(document).map_err(|error| error.to_string())?;
                    if matches!(&worker_destination, PdfLoadDestination::Open) {
                        session.set_import_page_goal();
                    }
                    let debug_save = if let PdfLoadDestination::Debugging { output_path } =
                        &worker_destination
                    {
                        session = ScriptApp::prepare_imported_session_for_adoption(
                            session,
                            preferences,
                        )?;
                        let saved = scrupulous_switcher::pdf_debug::write_bundle(
                            &filename,
                            &bytes,
                            &session.document,
                            &debug_capture.pages,
                        )
                        .map_err(|error| error.to_string())
                        .and_then(|bundle| {
                            io::atomic_write(output_path, &bundle)
                                .map(|()| output_path.clone())
                                .map_err(|error| error.to_string())
                        });
                        Some(saved)
                    } else {
                        None
                    };
                    Ok(PdfLoadResult {
                        session,
                        debug_save,
                        page_elements,
                    })
                })()
            }))
            .unwrap_or_else(|panic| {
                let progress = worker_updates.lock().ok().and_then(|latest| {
                    latest.as_ref().map(|snapshot| {
                        format!(
                            " on page {} of {} while {}",
                            snapshot.page_index + 1,
                            snapshot.total_pages,
                            snapshot.stage.label()
                        )
                    })
                });
                let detail = panic
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| panic.downcast_ref::<&str>().copied())
                    .unwrap_or("non-string panic payload");
                Err(format!(
                    "{source_label} worker panicked{}: {detail}",
                    progress.unwrap_or_default()
                ))
            });
            let _ = sender.send(PdfLoadMessage::Finished(result));
            worker_ctx.request_repaint();
        };

        if let Err(error) = std::thread::Builder::new()
            .name(if is_image {
                "scrupulous-studio-image-scan-import".into()
            } else if is_cbz {
                "scrupulous-studio-cbz-import".into()
            } else {
                "scrupulous-studio-pdf-import".into()
            })
            .spawn(worker)
        {
            self.pdf_load = None;
            self.app.error = Some(format!("Could not start {source_label}: {error}"));
        }
        ctx.request_repaint();
    }
    fn poll_pdf_load(&mut self, ctx: &egui::Context) {
        let mut finished = None;
        if let Some(active) = &mut self.pdf_load {
            if let Ok(mut latest) = active.updates.lock()
                && let Some(snapshot) = latest.take()
            {
                active.preview.snapshot = snapshot;
            }
            finished = match active.receiver.try_recv() {
                Ok(PdfLoadMessage::Finished(result)) => Some(result),
                Err(TryRecvError::Empty) => None,
                Err(TryRecvError::Disconnected) => {
                    let snapshot = &active.preview.snapshot;
                    let context = if snapshot.total_pages > 0 {
                        format!(
                            " on page {} of {} while {}",
                            snapshot.page_index + 1,
                            snapshot.total_pages,
                            snapshot.stage.label()
                        )
                    } else {
                        String::new()
                    };
                    Some(Err(format!("Import stopped unexpectedly{context}")))
                }
            };
        }

        if let Some(result) = finished {
            if let Some(active) = self.pdf_load.take() {
                match result {
                    Ok(result) => {
                        if matches!(&active.destination, PdfLoadDestination::Debugging { .. }) {
                            if self.app.adopt_prepared_session(result.session) {
                                match (&active.destination, result.debug_save) {
                                    (PdfLoadDestination::Debugging { .. }, Some(Ok(path))) => {
                                        self.app.status = format!(
                                            "Imported {} and saved PDF import debugging bundle to {}",
                                            active.path.display(),
                                            path.display()
                                        );
                                    }
                                    (
                                        PdfLoadDestination::Debugging { output_path },
                                        Some(Err(error)),
                                    ) => {
                                        self.app.status =
                                            format!("Imported {}", active.path.display());
                                        self.app.error = Some(format!(
                                            "The PDF was imported, but the debugging bundle could not be saved to {}: {error}",
                                            output_path.display()
                                        ));
                                    }
                                    (PdfLoadDestination::Debugging { output_path }, None) => {
                                        self.app.status =
                                            format!("Imported {}", active.path.display());
                                        self.app.error = Some(format!(
                                            "The PDF was imported, but no debugging bundle was produced for {}.",
                                            output_path.display()
                                        ));
                                    }
                                    _ => {}
                                }
                            }
                        } else {
                            let filename = active
                                .path
                                .file_name()
                                .map(|name| name.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "PDF document".into());
                            let review = scrupulous_studio_ui::PdfImportReview::new(
                                filename,
                                &result.session.document,
                                &result.page_elements,
                            );
                            self.pdf_review = Some(ActivePdfReview {
                                path: active.path.clone(),
                                destination: active.destination.clone(),
                                session: result.session,
                                review,
                            });
                        }
                    }
                    Err(error) => self.app.error = Some(error),
                }
            }
        }

        if self.pdf_load.is_some() {
            ctx.request_repaint_after(Duration::from_millis(80));
        }
    }

    fn show_pdf_load(&mut self, ctx: &egui::Context) {
        let cancel = self.pdf_load.as_mut().is_some_and(|active| {
            active.show_progress.load(Ordering::Relaxed)
                && self.app.show_pdf_import(ctx, &mut active.preview)
        });
        if cancel {
            self.cancel_pdf_load(ctx);
        }
    }

    fn show_pdf_import_review(&mut self, ctx: &egui::Context) {
        let Some(mut pending) = self.pdf_review.take() else {
            return;
        };
        match pending.review.show(ctx) {
            Some(scrupulous_studio_ui::PdfImportReviewAction::Cancel) => {
                self.app.status = "Import review cancelled".into();
            }
            Some(scrupulous_studio_ui::PdfImportReviewAction::Import) => {
                let mut document = pending.session.document.clone();
                pending.review.apply_to(&mut document);
                let page_goal = document.page_goal;
                let session = match Session::new(document) {
                    Ok(mut session) => {
                        session.document.page_goal = page_goal;
                        ScriptApp::prepare_imported_session_for_adoption(
                            session,
                            self.app.writer_preferences.clone(),
                        )
                    }
                    Err(error) => Err(error.to_string()),
                };
                match session {
                    Ok(session) => {
                        if self.app.adopt_prepared_session(session) {
                            self.app.status = match pending.destination {
                                PdfLoadDestination::Open => {
                                    format!("Opened {}", pending.path.display())
                                }
                                PdfLoadDestination::Import => {
                                    format!("Imported {}", pending.path.display())
                                }
                                PdfLoadDestination::Debugging { .. } => {
                                    format!("Imported {}", pending.path.display())
                                }
                            };
                        } else {
                            self.pdf_review = Some(pending);
                        }
                    }
                    Err(error) => {
                        self.app.error =
                            Some(format!("Could not prepare reviewed import: {error}"));
                        self.pdf_review = Some(pending);
                    }
                }
            }
            None => self.pdf_review = Some(pending),
        }
    }

    fn show_pdf_debug_correction(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.pdf_debug_correction.take() else {
            return;
        };
        let mut cancel = false;
        let mut save = false;
        egui::Window::new("Add PDF Import Correction")
            .id(egui::Id::NULL.with("pdf-import-debug-correction"))
            .collapsible(false)
            .resizable(true)
            .default_width(610.0)
            .show(ctx, |ui| {
                ui.label(format!("Bundle: {}", dialog.path.display()));
                ui.label(format!(
                    "{} extracted pages · {} existing corrections · {} logged changes",
                    dialog.bundle.pages.len(),
                    dialog.bundle.corrections.len(),
                    dialog.bundle.change_log.len()
                ));
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("PDF page (optional)");
                    ui.add(
                        egui::TextEdit::singleline(&mut dialog.page_number)
                            .hint_text("e.g. 12")
                            .desired_width(100.0),
                    );
                    ui.label("Correction area");
                    egui::ComboBox::from_id_salt("pdf-debug-correction-category")
                        .selected_text(dialog.category.label())
                        .show_ui(ui, |ui| {
                            for category in
                                scrupulous_switcher::pdf_debug::PdfDebugCorrectionCategory::ALL
                            {
                                ui.selectable_value(
                                    &mut dialog.category,
                                    category,
                                    category.label(),
                                );
                            }
                        });
                });
                ui.label("What the importer produced (optional)");
                ui.add(
                    egui::TextEdit::multiline(&mut dialog.incorrect_import)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
                ui.label("What the import should have produced");
                ui.add(
                    egui::TextEdit::multiline(&mut dialog.expected_result)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
                ui.label("Additional notes and evidence (optional)");
                ui.add(
                    egui::TextEdit::multiline(&mut dialog.details)
                        .desired_rows(4)
                        .desired_width(f32::INFINITY),
                );
                if let Some(error) = &dialog.error {
                    ui.colored_label(egui::Color32::from_rgb(210, 70, 70), error);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Save Correction to Debug File").clicked() {
                        save = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });

        if save {
            let page_number = if dialog.page_number.trim().is_empty() {
                Ok(None)
            } else {
                dialog
                    .page_number
                    .trim()
                    .parse::<usize>()
                    .ok()
                    .filter(|page| *page > 0)
                    .map(Some)
                    .ok_or_else(|| "Enter a positive page number or leave it blank".to_owned())
            };
            match page_number.and_then(|page_number| {
                let mut updated_bundle = dialog.bundle.clone();
                scrupulous_switcher::pdf_debug::add_correction(
                    &mut updated_bundle,
                    page_number,
                    dialog.category,
                    dialog.incorrect_import.clone(),
                    dialog.expected_result.clone(),
                    dialog.details.clone(),
                )
                .map_err(|error| error.to_string())?;
                let bytes = scrupulous_switcher::pdf_debug::encode_bundle_jsonl(&updated_bundle)
                    .map_err(|error| error.to_string())?;
                io::atomic_write(&dialog.path, &bytes).map_err(|error| error.to_string())?;
                Ok(updated_bundle)
            }) {
                Ok(_) => {
                    self.app.status =
                        format!("Added PDF import correction to {}", dialog.path.display());
                    return;
                }
                Err(error) => dialog.error = Some(error),
            }
        }
        if !cancel {
            self.pdf_debug_correction = Some(dialog);
        }
    }

    fn cancel_pdf_load(&mut self, ctx: &egui::Context) {
        if self.pdf_load.take().is_some() {
            self.app.status = "Import cancelled".into();
            ctx.request_repaint();
        }
    }
    fn request(&mut self, action: FileAction, ctx: &egui::Context) {
        let review_unsaved = self.video_review.unsaved();
        let needs_prompt = if action == FileAction::CloseDocument {
            self.app.has_document() && self.app.session.dirty() && !self.app.is_workspace_empty()
        } else {
            matches!(
                action,
                FileAction::OpenProject | FileAction::Recover | FileAction::Quit
            ) && self.app.unsaved()
        } || (review_unsaved
            && matches!(
                action,
                FileAction::OpenProject | FileAction::Recover | FileAction::Quit
            ));
        if needs_prompt {
            self.pending = Some(action);
        } else {
            self.perform(action, ctx);
        }
    }

    fn pick_transcription_folder(&mut self, ctx: &egui::Context) {
        if self.transcription_load.is_some() {
            return;
        }
        let mut dialog = rfd::FileDialog::new().set_title("Choose Library Folder");
        if let Some(folder) = &self.transcription_folder {
            dialog = dialog.set_directory(folder);
        }
        let Some(folder) = dialog.pick_folder() else {
            return;
        };
        self.load_transcription_folder(folder, ctx);
    }

    fn load_transcription_folder(&mut self, folder: PathBuf, ctx: &egui::Context) {
        if self.transcription_load.is_some() {
            return;
        }
        let (send, receive) = mpsc::channel();
        let ctx = ctx.clone();
        let worker = thread::Builder::new()
            .name("transcription-library".into())
            .spawn(move || {
                let folder = folder.canonicalize().unwrap_or(folder);
                let result = TranscriptionLibrary::open(&folder)
                    .map_err(|error| format!("Could not read {} — {error}", folder.display()))
                    .map(|library| (folder, library));
                let _ = send.send(result);
                ctx.request_repaint();
            });
        match worker {
            Ok(_) => {
                self.transcription_load = Some(receive);
                self.app.begin_transcription_load();
            }
            Err(error) => self.app.finish_transcription_load(Err(error.to_string())),
        }
    }

    fn poll_transcription_load(&mut self) {
        let Some(load) = &self.transcription_load else {
            return;
        };
        let result = match load.try_recv() {
            Ok(result) => result.map(|(folder, library)| {
                let name = folder.to_string_lossy().into_owned();
                self.transcription_folder = Some(folder);
                Some((name, library))
            }),
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => {
                Err("Could not finish reading the library folder".into())
            }
        };
        self.transcription_load = None;
        self.app.finish_transcription_load(result);
    }

    fn remember_transcription_bookmarks(&mut self) {
        let Some(json) = self.app.transcription_bookmarks_to_save() else {
            return;
        };
        let path = &self.transcription_bookmarks_file;
        let result = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .map_err(scrupulous_studio_engine::Error::from)
            .and_then(|()| io::atomic_write(path, json.as_bytes()));
        match result {
            Ok(()) => self.app.transcription_bookmarks_saved(),
            Err(error) => self
                .app
                .transcription_feedback(format!("Could not save bookmarks — {error}")),
        }
    }

    fn pick_pitch_deck_image(&mut self, slide: u64, background: bool) {
        let title = if background {
            "Choose Pitch Deck Background Image"
        } else {
            "Add Pitch Deck Photo"
        };
        let Some(path) = rfd::FileDialog::new()
            .set_title(title)
            .add_filter("PNG or JPEG image", &["png", "jpg", "jpeg"])
            .pick_file()
        else {
            return;
        };
        let loaded = (|| -> Result<Vec<u8>, String> {
            use std::io::Read;
            let mut bytes = Vec::new();
            std::fs::File::open(path)
                .map_err(|error| error.to_string())?
                .take(8 * 1024 * 1024 + 1)
                .read_to_end(&mut bytes)
                .map_err(|error| error.to_string())?;
            if bytes.len() > 8 * 1024 * 1024 {
                return Err("Pitch deck images must be 8 MiB or smaller".into());
            }
            image::load_from_memory(&bytes)
                .map_err(|_| "Choose a valid PNG or JPEG image".to_owned())?;
            Ok(bytes)
        })();
        match loaded {
            Ok(bytes) => {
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
            }
            Err(error) => self.app.error = Some(error),
        }
    }
    fn request_window_close(&mut self, ctx: &egui::Context) {
        self.app.finish_storyboard_drawing();
        if self.video_review.unsaved() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.request(FileAction::Quit, ctx);
            return;
        }
        if self.app.is_workspace_empty() {
            self.perform(FileAction::Quit, ctx);
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        if self.pending.is_none() {
            self.request(FileAction::CloseDocument, ctx);
        }
    }
    fn resolve_close_choice(
        &mut self,
        choice: scrupulous_studio_ui::CloseDialogChoice,
        ctx: &egui::Context,
    ) {
        let Some(action) = self.pending else {
            return;
        };
        match choice {
            scrupulous_studio_ui::CloseDialogChoice::Cancel => {
                self.app.close_close_dialog();
                self.pending = None;
            }
            scrupulous_studio_ui::CloseDialogChoice::Delete => {
                if action == FileAction::CloseDocument {
                    if let Err(error) = self.app.close_document(true) {
                        self.app.error = Some(error);
                        return;
                    }
                } else if action != FileAction::Quit
                    && let Err(error) = self.app.load_library(
                        self.app.saved_library.clone(),
                        self.app.library_path.clone(),
                    )
                {
                    self.app.error = Some(error);
                    return;
                }
                self.app.close_close_dialog();
                self.pending = None;
                if action != FileAction::CloseDocument || !self.app.unsaved() {
                    let _ = std::fs::remove_file(&self.recovery_file);
                }
                if action != FileAction::CloseDocument {
                    self.perform(action, ctx);
                }
            }
            scrupulous_studio_ui::CloseDialogChoice::Save => {
                if self.app.has_document() && self.app.session.dirty() {
                    let Some(dialog) = self.app.close_dialog.as_ref() else {
                        return;
                    };
                    let name = dialog.save_as.clone();
                    let extension =
                        scrupulous_switcher::native_document_extension(&self.app.session.document);
                    let path = dialog.where_dir.join(format!("{name}.{extension}"));
                    let old_title = self.app.session.document.title_page.title.clone();
                    self.app.session.document.title_page.title = name;
                    if let Err(error) = self
                        .app
                        .session
                        .save_with_backup(&path, &self.backup_vault_dir)
                    {
                        self.app.session.document.title_page.title = old_title;
                        self.app.error = Some(error.to_string());
                        return;
                    }
                    self.last_vault_backup = Instant::now();
                    if let Err(error) = self.app.sync_current() {
                        self.app.error = Some(error);
                        return;
                    }
                    self.app.checkpoint_script();
                    self.app.status = format!("Saved {}", path.display());
                }
                let review_unsaved = self.video_review.unsaved();
                if action != FileAction::CloseDocument
                    && (self.app.unsaved() || review_unsaved)
                    && !self.save_project(false)
                {
                    return;
                }
                self.app.close_close_dialog();
                self.pending = None;
                self.perform(action, ctx);
            }
        }
    }

    fn recovery_tick(&mut self) {
        if self.last_recovery.elapsed() < Duration::from_secs(15) {
            return;
        }
        self.last_recovery = Instant::now();
        if !self.app.unsaved() {
            return;
        }
        let result = (|| -> scrupulous_studio_engine::Result<()> {
            if let Some(dir) = self.recovery_file.parent() {
                std::fs::create_dir_all(dir)?;
            }
            self.app
                .sync_current()
                .map_err(scrupulous_studio_engine::Error::Invalid)?;
            scrupulous_studio_engine::library::save(&self.recovery_file, &self.app.library)
        })();
        match result {
            Ok(()) => {
                self.app.status = "Recovery saved · save the workspace to keep your work".into();
            }
            Err(e) => self.app.error = Some(format!("Recovery save failed: {e}")),
        }
    }
    fn backup_vault_tick(&mut self) {
        if self.last_vault_backup.elapsed() < Duration::from_secs(5 * 60) {
            return;
        }
        self.last_vault_backup = Instant::now();
        if !self.app.has_document()
            || self.app.session.document.kind != scrupulous_studio_doc::DocumentKind::Screenplay
            || !self.app.session.dirty()
        {
            return;
        }
        let Some(path) = self.app.session.path.clone() else {
            return;
        };
        let bytes = match scrupulous_switcher::encode(&path, &self.app.session.document) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.app.error = Some(format!("Could not create a Backup Vault autosave: {error}"));
                return;
            }
        };
        match scrupulous_studio_engine::backup::BackupVault::new(&self.backup_vault_dir)
            .capture_autosave(&path, &bytes)
        {
            Ok(_) => {}
            Err(error) => {
                self.app.error = Some(format!("Backup Vault autosave failed: {error}"));
            }
        }
    }
    fn restore_backup(&mut self, screenplay: &Path, backup: &Path) {
        if self.app.unsaved() {
            self.app.status = "Save or discard current changes before restoring a backup".into();
            return;
        }
        let Some(active_screenplay) = self.app.session.path.as_deref() else {
            self.app.error = Some("The current screenplay has no saved file path".into());
            return;
        };
        if active_screenplay != screenplay {
            self.app.error = Some(
                "Return to the screenplay that owns this Backup Vault before restoring".into(),
            );
            return;
        }
        let vault = scrupulous_studio_engine::backup::BackupVault::new(&self.backup_vault_dir);
        if let Err(error) = vault.restore(&screenplay, backup) {
            self.app.error = Some(format!("Could not restore the backup: {error}"));
            return;
        }
        match Session::open(screenplay) {
            Ok(session) => match self.app.replace_current_session(session) {
                Ok(()) => {
                    self.last_vault_backup = Instant::now();
                    self.app.status =
                        "Backup restored. The previous saved file is also in the vault.".into();
                }
                Err(error) => self.app.error = Some(error),
            },
            Err(error) => {
                self.app.error = Some(format!("Backup restored, but could not reload it: {error}"))
            }
        }
    }
    fn remember_appearance(&mut self) {
        let appearance = self.app.appearance();
        let toolbar_icon_color = self.app.toolbar_icon_color;
        if appearance == self.saved_appearance
            && toolbar_icon_color == self.saved_toolbar_icon_color
        {
            return;
        }
        self.saved_appearance = appearance.clone();
        self.saved_toolbar_icon_color = toolbar_icon_color;
        if let Err(error) = save_appearance(&self.appearance_file, appearance, toolbar_icon_color) {
            self.app.status = format!("Theme applied; could not remember it: {error}");
        }
    }
    fn remember_map_patterns(&mut self) {
        if self.app.appearance_patterns == self.saved_map_patterns {
            return;
        }
        self.saved_map_patterns = self.app.appearance_patterns.clone();
        if let Err(error) = save_map_patterns(&self.map_patterns_file, &self.saved_map_patterns) {
            self.app.status = format!("Custom types applied; could not save preferences: {error}");
        }
    }
    fn remember_typewriter(&mut self) {
        if self.app.typewriter != self.saved_typewriter {
            self.saved_typewriter = self.app.typewriter;
            if let Err(e) = save_typewriter(&self.typewriter_file, self.saved_typewriter) {
                self.app.status =
                    format!("Typewriter settings applied; could not remember them: {e}");
            }
        }
    }
    fn remember_soundscapes(&mut self) {
        if self.app.soundscapes != self.saved_soundscapes {
            self.saved_soundscapes = self.app.soundscapes;
            if let Err(e) = save_soundscapes(&self.soundscapes_file, self.saved_soundscapes) {
                self.app.status =
                    format!("Soundscapes settings applied; could not remember them: {e}");
            }
        }
    }
    fn remember_cursor(&mut self) {
        if self.app.cursor_settings != self.saved_cursor {
            self.saved_cursor = self.app.cursor_settings;
            if let Err(e) = save_cursor(&self.cursor_file, self.saved_cursor) {
                self.app.status = format!("Cursor settings applied; could not remember them: {e}");
            }
        }
    }
    fn remember_writer_preferences(&mut self) {
        let proofing_changed = self.app.writer_preferences.spell_checking
            != self.app.check_spelling
            || self.app.writer_preferences.grammar_checking != self.app.check_grammar
            || self.app.writer_preferences.ignore_uppercase_words
                != self.app.proof_options.ignore_uppercase
            || self.app.writer_preferences.ignore_words_with_numbers
                != self.app.proof_options.ignore_numbers
            || self.app.writer_preferences.flag_repeated_words
                != self.app.proof_options.check_repeated_words;
        if proofing_changed {
            self.app.writer_preferences.spell_checking = self.app.check_spelling;
            self.app.writer_preferences.grammar_checking = self.app.check_grammar;
            self.app.writer_preferences.ignore_uppercase_words =
                self.app.proof_options.ignore_uppercase;
            self.app.writer_preferences.ignore_words_with_numbers =
                self.app.proof_options.ignore_numbers;
            self.app.writer_preferences.flag_repeated_words =
                self.app.proof_options.check_repeated_words;
            self.app
                .session
                .set_writer_preferences(self.app.writer_preferences.clone());
        }
        if !self.writer_preferences_needs_save
            && self.app.writer_preferences == self.saved_writer_preferences
        {
            return;
        }
        let preferences = self.app.writer_preferences.clone();
        if let Err(error) = save_writer_preferences(&self.writer_preferences_file, &preferences) {
            self.app.status = format!("Writer’s Preferences applied; could not save them: {error}");
        } else {
            self.saved_writer_preferences = preferences;
            self.writer_preferences_needs_save = false;
        }
    }
    fn update_audio(&mut self) {
        let sounds = self.app.take_typewriter_sounds();
        let notes = self.app.take_musical_notes();
        let typing_occurred = self.app.typing_occurred;
        let typewriter = TypewriterAudioSettings {
            enabled: self.app.typewriter.enabled && self.app.typewriter.sounds,
            volume: self.app.typewriter.volume,
        };
        if let Some(message) = self.audio.update_with_musical_keys(
            typewriter,
            sounds,
            self.app.typewriter_settings_open,
            self.app.soundscapes,
            typing_occurred,
            notes,
        ) {
            self.app.typewriter_audio_status = Some(message.clone());
            self.app.soundscapes_audio_status = Some(message);
        }
    }
    fn remember_table_read(&mut self) {
        let settings = self.app.table_read_settings().clone();
        if settings == self.saved_table_read {
            return;
        }
        match save_table_read(&self.table_read_file, &settings) {
            Ok(()) => self.saved_table_read = settings,
            Err(error) => {
                self.app.status = format!("Table Read settings could not be saved: {error}")
            }
        }
    }
    fn update_table_read(&mut self, ctx: &egui::Context) {
        if self.app.take_speech_stop() {
            self.speech.stop();
        }
        if let Some(request) = self.app.take_speech_request() {
            self.speech.speak(request);
        }
        let events: Vec<_> = self.speech.poll().collect();
        for event in events {
            match event {
                speech::Event::Voices(voices, error) => self.app.set_speech_voices(voices, error),
                speech::Event::Finished(generation, error) => {
                    self.app.speech_finished(generation, error);
                    ctx.request_repaint();
                }
            }
        }
    }
}
impl eframe::App for Desktop {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if self.app.accepts_formatted_paste(ctx)
            && let Some(text) = raw_input.events.iter().find_map(|event| match event {
                egui::Event::Paste(text) => Some(text),
                _ => None,
            })
            && let Some(source) = self.clipboard.read(text)
        {
            self.app.queue_detected_paste(source);
        }
        #[cfg(target_os = "macos")]
        for event in &mut raw_input.events {
            match event {
                egui::Event::PointerButton {
                    button,
                    pressed,
                    modifiers,
                    ..
                } if *pressed && *button == egui::PointerButton::Primary && modifiers.ctrl => {
                    *button = egui::PointerButton::Secondary;
                    self.mac_ctrl_click_active = true;
                }
                egui::Event::PointerButton {
                    button, pressed, ..
                } if !*pressed && self.mac_ctrl_click_active => {
                    if *button == egui::PointerButton::Primary {
                        *button = egui::PointerButton::Secondary;
                    }
                    self.mac_ctrl_click_active = false;
                }
                egui::Event::PointerButton { pressed: true, .. } | egui::Event::PointerGone => {
                    self.mac_ctrl_click_active = false;
                }
                _ => {}
            }
        }
    }

    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.update_library_download(ctx);
        self.poll_pdf_load(ctx);
        self.poll_adaptive_document_load(ctx);
        self.poll_finder_open_document(ctx);
        self.poll_transcription_load();
        self.poll_raster_pdf_export(ctx);
        self.poll_mp4_export(ctx);
        self.video_review.poll_drafting(ctx);
        self.ai_workstation.poll(&self.app);
        if self
            .smoke_deadline
            .is_some_and(|deadline| Instant::now() >= deadline)
        {
            self.smoke_deadline = None;
            self.allow_close = true;
            close_app(ctx);
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            self.request_window_close(ctx);
        } else if ctx.input(|i| i.viewport().close_requested()) {
            close_app(ctx);
        }
        self.recovery_tick();
        self.backup_vault_tick();
        if self.app.unsaved() {
            let elapsed = self.last_recovery.elapsed();
            let delay = Duration::from_secs(15).saturating_sub(elapsed);
            ctx.request_repaint_after(delay.max(Duration::from_millis(500)));
        }
        if let Some(deadline) = self.smoke_deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            ctx.request_repaint_after(remaining);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        #[cfg(target_os = "macos")]
        if let Some(menus) = &mut self.native_menus {
            menus.poll(
                &mut self.app,
                ui.ctx(),
                self.pending.is_some()
                    || self.pdf_load.is_some()
                    || self.adaptive_load.is_some()
                    || self.mp4_export.is_some()
                    || self.video_review.has_open_project_or_import(),
            );
        }
        if !self.video_review.show_if_active(&mut self.app, ui) {
            self.app
                .ui_with_ai_workstation(ui, |app, ui| self.ai_workstation.show(app, ui));
            self.video_review.show_resume_button(ui.ctx());
        }
        if let Some((screenplay, backup)) = self.app.take_backup_restore_request() {
            self.restore_backup(&screenplay, &backup);
        }
        // Wait for the pointer to lift so dragging a color picker does not write every frame.
        if !ui.ctx().input(|i| i.pointer.any_down()) {
            self.remember_appearance();
        }
        self.remember_map_patterns();
        self.remember_typewriter();
        self.remember_soundscapes();
        self.remember_cursor();
        self.remember_writer_preferences();
        self.remember_table_read();
        self.remember_transcription_bookmarks();
        self.update_audio();
        self.update_table_read(ui.ctx());
        let ctx = ui.ctx().clone();
        self.update_library_download(&ctx);
        if let Some(action) = self.app.file_action.take() {
            self.request(action, &ctx);
        }
        self.show_pdf_load(&ctx);
        self.show_adaptive_document_load(&ctx);
        self.show_pdf_import_review(&ctx);
        self.show_pdf_debug_correction(&ctx);
        if let Some(active) = &self.raster_pdf_export {
            active.progress.show(&ctx, active.mode);
        }
        self.show_mp4_export_options(&ctx);
        self.show_mp4_export_progress(&ctx);
        self.video_review.show_dialogs(&mut self.app, &ctx);
        if self.pending.is_some() {
            if self.app.close_dialog.is_none() {
                let title = if !self.app.has_document() {
                    "Workspace".into()
                } else if !self.app.session.document.title_page.title.trim().is_empty() {
                    self.app.session.document.title_page.title.clone()
                } else if !self.app.document_name.trim().is_empty() {
                    self.app.document_name.clone()
                } else {
                    "Untitled Screenplay".to_string()
                };
                let path = self.app.session.path.clone();
                self.app.open_close_dialog(&title, path.as_deref());
            }

            if let Some(state) = &mut self.app.close_dialog
                && state.request_pick_folder
            {
                state.request_pick_folder = false;
                if let Some(folder) = rfd::FileDialog::new()
                    .set_title("Choose location")
                    .pick_folder()
                {
                    state.where_label = folder
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Folder")
                        .to_string();
                    state.where_dir = folder;
                }
            }

            if let Some(choice) = self.app.close_dialog_choice.take() {
                self.resolve_close_choice(choice, &ctx);
            }
        }

        let title = if let Some(title) = self.video_review.window_title() {
            title
        } else if self.app.view == scrupulous_studio_ui::View::TranscriptionLibrary {
            "Transcription Library — Scrupulous".into()
        } else if !self.app.has_document() {
            "Scrupulous".into()
        } else {
            format!(
                "{}{} — Scrupulous",
                self.app.session.document.title_page.title,
                if self.app.unsaved() { " *" } else { "" }
            )
        };
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
        if let Some(content) = self.app.take_formatted_clipboard() {
            let latest_copy_matches = ctx.output(|output| {
                output
                    .commands
                    .iter()
                    .rev()
                    .find_map(|command| match command {
                        egui::OutputCommand::CopyText(text) => Some(text == &content.text),
                        _ => None,
                    })
                    .unwrap_or(false)
            });
            if latest_copy_matches && self.clipboard.write(&content) {
                ctx.output_mut(|output| {
                    output
                        .commands
                        .retain(|command| !matches!(command, egui::OutputCommand::CopyText(_)))
                });
            }
        }
        #[cfg(target_os = "macos")]
        if let Some(menus) = &mut self.native_menus {
            let sync_hash = self.app.menu_sync_hash(
                &ctx,
                self.pending.is_some()
                    || self.pdf_load.is_some()
                    || self.adaptive_load.is_some()
                    || self.pdf_review.is_some()
                    || self.mp4_export.is_some(),
            );
            if sync_hash != self.last_menu_sync {
                menus.sync(
                    &self.app,
                    &ctx,
                    self.pending.is_some()
                        || self.pdf_load.is_some()
                        || self.adaptive_load.is_some()
                        || self.pdf_review.is_some()
                        || self.mp4_export.is_some(),
                );
                self.last_menu_sync = sync_hash;
            }
        }
    }
}
fn load_appearance(path: &Path) -> Appearance {
    std::fs::metadata(path)
        .ok()
        .filter(|meta| meta.len() <= 4096)
        .and_then(|_| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}
fn load_toolbar_icon_color(path: &Path) -> ToolbarIconColor {
    std::fs::metadata(path)
        .ok()
        .filter(|meta| meta.len() <= 4096)
        .and_then(|_| std::fs::read(path).ok())
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .and_then(|value| value.get("toolbar_icon_color").cloned())
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default()
}
fn load_typewriter(path: &Path) -> scrupulous_studio_ui::TypewriterSettings {
    std::fs::metadata(path)
        .ok()
        .filter(|m| m.len() <= 4096)
        .and_then(|_| std::fs::read(path).ok())
        .and_then(|bytes| {
            let mut settings: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
            // Keep existing Typewriter preferences when dropping the normal-mode option.
            settings.as_object_mut()?.remove("typing_animation");
            serde_json::from_value::<scrupulous_studio_ui::TypewriterSettings>(settings).ok()
        })
        .filter(|s| s.valid())
        .unwrap_or_default()
}
fn writer_preferences_path() -> PathBuf {
    let dir = recovery_dir();
    dir.parent().unwrap_or(&dir).join("writer-preferences.json")
}
fn load_writer_preferences(path: &Path) -> scrupulous_studio_doc::WriterPreferences {
    std::fs::metadata(path)
        .ok()
        .filter(|meta| meta.len() <= 64 * 1024)
        .and_then(|_| std::fs::read(path).ok())
        .and_then(|bytes| {
            serde_json::from_slice::<scrupulous_studio_doc::WriterPreferences>(&bytes).ok()
        })
        .filter(scrupulous_studio_doc::WriterPreferences::valid)
        .unwrap_or_default()
}
fn save_writer_preferences(
    path: &Path,
    preferences: &scrupulous_studio_doc::WriterPreferences,
) -> Result<(), String> {
    if !preferences.valid() {
        return Err("Invalid writer preference values".into());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let value = serde_json::to_value(preferences).map_err(|error| error.to_string())?;
    io::atomic_write(
        path,
        &serde_json::to_vec_pretty(&value).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())
}
fn save_typewriter(
    path: &Path,
    settings: scrupulous_studio_ui::TypewriterSettings,
) -> Result<(), String> {
    if !settings.valid() {
        return Err("Invalid typewriter volume".into());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    io::atomic_write(
        path,
        &serde_json::to_vec_pretty(&settings).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}
fn load_soundscapes(path: &Path) -> scrupulous_studio_ui::SoundscapeSettings {
    std::fs::metadata(path)
        .ok()
        .filter(|m| m.len() <= 4096)
        .and_then(|_| std::fs::read(path).ok())
        .and_then(|bytes| {
            serde_json::from_slice::<scrupulous_studio_ui::SoundscapeSettings>(&bytes).ok()
        })
        .filter(|s| s.valid())
        .unwrap_or_default()
}
fn save_soundscapes(
    path: &Path,
    settings: scrupulous_studio_ui::SoundscapeSettings,
) -> Result<(), String> {
    if !settings.valid() {
        return Err("Invalid soundscape settings".into());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    io::atomic_write(
        path,
        &serde_json::to_vec_pretty(&settings).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}
fn load_table_read(path: &Path) -> scrupulous_studio_ui::TableReadSettings {
    std::fs::metadata(path)
        .ok()
        .filter(|meta| meta.len() <= 512 * 1024)
        .and_then(|_| std::fs::read(path).ok())
        .and_then(|bytes| {
            serde_json::from_slice::<scrupulous_studio_ui::TableReadSettings>(&bytes).ok()
        })
        .filter(scrupulous_studio_ui::TableReadSettings::valid)
        .unwrap_or_default()
}
fn save_table_read(
    path: &Path,
    settings: &scrupulous_studio_ui::TableReadSettings,
) -> Result<(), String> {
    if !settings.valid() {
        return Err("Invalid Table Read settings".into());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let bytes = serde_json::to_vec_pretty(settings).map_err(|error| error.to_string())?;
    io::atomic_write(path, &bytes).map_err(|error| error.to_string())
}
fn load_cursor(path: &Path) -> scrupulous_studio_ui::CursorSettings {
    std::fs::metadata(path)
        .ok()
        .filter(|m| m.len() <= 4096)
        .and_then(|_| std::fs::read(path).ok())
        .and_then(|bytes| {
            serde_json::from_slice::<scrupulous_studio_ui::CursorSettings>(&bytes).ok()
        })
        .filter(|s| s.valid())
        .unwrap_or_default()
}
fn save_cursor(path: &Path, settings: scrupulous_studio_ui::CursorSettings) -> Result<(), String> {
    if !settings.valid() {
        return Err("Invalid cursor settings".into());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    io::atomic_write(
        path,
        &serde_json::to_vec_pretty(&settings).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())
}
fn load_map_patterns(path: &Path) -> Vec<scrupulous_studio_engine::appearances::Pattern> {
    std::fs::metadata(path)
        .ok()
        .filter(|m| m.len() <= 256 * 1024)
        .and_then(|_| std::fs::read(path).ok())
        .and_then(|b| {
            serde_json::from_slice::<Vec<scrupulous_studio_engine::appearances::Pattern>>(&b).ok()
        })
        .filter(|p| scrupulous_studio_engine::appearances::validate_patterns(p).is_ok())
        .unwrap_or_default()
}
fn save_map_patterns(
    path: &Path,
    patterns: &[scrupulous_studio_engine::appearances::Pattern],
) -> Result<(), String> {
    scrupulous_studio_engine::appearances::validate_patterns(patterns)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let bytes = serde_json::to_vec_pretty(patterns).map_err(|e| e.to_string())?;
    io::atomic_write(path, &bytes).map_err(|e| e.to_string())
}
fn save_appearance(
    path: &Path,
    appearance: Appearance,
    toolbar_icon_color: ToolbarIconColor,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut value = serde_json::to_value(appearance).map_err(|e| e.to_string())?;
    if let Some(object) = value.as_object_mut() {
        object.insert(
            "toolbar_icon_color".into(),
            serde_json::to_value(toolbar_icon_color).map_err(|e| e.to_string())?,
        );
    }
    let bytes = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
    io::atomic_write(path, &bytes).map_err(|e| e.to_string())
}
fn app_data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base =
        std::env::var_os("HOME").map(|p| PathBuf::from(p).join("Library/Application Support"));
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")));
    let base = base.unwrap_or_else(std::env::temp_dir);
    let branded = base.join("Scrupulous");
    if branded.exists() {
        return branded;
    }
    // Upgraded installations can still find their saved preferences, recovery files, and models.
    ["Scrupulous-Studio", "ScriptCraft"]
        .into_iter()
        .map(|name| base.join(name))
        .find(|path| path.is_dir())
        .unwrap_or(branded)
}

fn recovery_dir() -> PathBuf {
    app_data_dir().join("recovery")
}

/// Freedesktop app id: the `.desktop` file name and the hicolor icon name.
#[allow(dead_code)]
const APP_ID: &str = "ai.storyteller.scrupulous-studio";

/// The window, Dock, taskbar and app-switcher icon (`assets/app-icon/`, regenerated by
/// `packaging/icons.sh`). The shared artwork keeps the VideoStore reference's transparent margin
/// and adds a screenplay page transforming into film.
fn app_icon() -> egui::IconData {
    let png: &[u8] = include_bytes!(
        "../../../assets/app-icon/hicolor/128x128/apps/ai.storyteller.scrupulous-studio.png"
    );

    if let Ok(img) = image::load_from_memory(png) {
        let rgba = img.into_rgba8();
        let (width, height) = rgba.dimensions();
        egui::IconData {
            rgba: rgba.into_raw(),
            width,
            height,
        }
    } else {
        egui::IconData::default()
    }
}

fn main() -> eframe::Result {
    if run_video_action_worker() || run_scene_writing_worker() {
        return Ok(());
    }
    let mut args = std::env::args();
    let executable = args.next();
    let args: Vec<String> = args.collect();
    if args.iter().any(|s| s == "--help" || s == "-h") {
        let executable = executable
            .as_deref()
            .and_then(|path| Path::new(path).file_name())
            .and_then(|name| name.to_str())
            .unwrap_or("Scrupulous");
        println!(
            "Scrupulous 0.4\nUsage: {executable} [--sample | FILE.scrupulous | FILE.scrupulous-deck | FILE.scrupulous-board | FILE.scrupulous-subs | FILE.scrupulous-project | FILE.fdx | FILE.xml | FILE.fountain] [--dark | --dark-light-page]\nUse scrupulous-studio-cli for headless conversion and automation."
        );
        return Ok(());
    }
    let workspace_path = args.iter().find(|s| {
        !s.starts_with("--") && scrupulous_studio_engine::library::is_workspace(Path::new(s))
    });
    let initial_library = if let Some(path) = workspace_path {
        match scrupulous_studio_engine::library::open(Path::new(path)) {
            Ok(l) => Some((l, PathBuf::from(path))),
            Err(e) => {
                eprintln!("Cannot open workspace: {e}");
                std::process::exit(1);
            }
        }
    } else {
        None
    };
    let session = if initial_library.is_some() {
        None
    } else if args.iter().any(|s| s == "--sample") {
        match Session::sample() {
            Ok(s) => Some(s),
            Err(e) => {
                eprintln!("Cannot open sample: {e}");
                std::process::exit(1);
            }
        }
    } else if let Some(path) = args.iter().find(|s| !s.starts_with("--")) {
        let preferences = load_writer_preferences(&writer_preferences_path());
        let path = Path::new(path);
        let result = Session::open_with_adaptive_document_extension(
            path,
            preferences.adaptive_document_extension,
        )
        .map_err(|error| error.to_string())
        .and_then(|session| {
            if io::is_external_document(path) {
                ScriptApp::prepare_imported_session_for_adoption(session, preferences)
            } else {
                Ok(session)
            }
        });
        match result {
            Ok(s) => Some(s),
            Err(e) => {
                eprintln!("Cannot open screenplay: {e}");
                std::process::exit(1);
            }
        }
    } else {
        None
    };
    // AppKit adds Emoji & Symbols automatically. Studio provides its own emoji picker.
    #[cfg(target_os = "macos")]
    objc2_foundation::NSUserDefaults::standardUserDefaults().setBool_forKey(
        true,
        &objc2_foundation::NSString::from_str("NSDisabledCharacterPaletteMenuItem"),
    );
    let (finder_open_sender, finder_open_receiver) = mpsc::channel();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Scrupulous")
            .with_icon(app_icon())
            .with_decorations(false)
            .with_inner_size([1200.0, 750.0])
            .with_min_inner_size([1000.0, 600.0]),
        renderer: eframe::Renderer::Glow,
        ..eframe::NativeOptions::default()
    };
    eframe::run_native(
        "Scrupulous",
        options,
        Box::new(move |cc| {
            let mut desktop = Desktop::new(
                session,
                &cc.egui_ctx,
                finder_open_receiver,
                finder_open_sender,
            );
            let smoke_test = args.iter().any(|s| s == "--smoke-test");
            if let Some((library, path)) = initial_library {
                desktop
                    .app
                    .load_library(library, Some(path))
                    .map_err(std::io::Error::other)?;
            }
            if args.iter().any(|s| s == "--dark-light-page") {
                desktop.app.set_theme_mode(
                    &cc.egui_ctx,
                    scrupulous_studio_ui::ThemeMode::DarkWithLightPage,
                );
            } else if args.iter().any(|s| s == "--dark") {
                desktop
                    .app
                    .set_theme_mode(&cc.egui_ctx, scrupulous_studio_ui::ThemeMode::Dark);
            }
            if smoke_test {
                desktop.smoke_deadline = Some(Instant::now() + Duration::from_secs(2));
            }
            #[cfg(target_os = "macos")]
            match native_menu::NativeMenus::new(&cc.egui_ctx, &desktop.app) {
                Ok(menus) => {
                    desktop.native_menus = Some(menus);
                    desktop.app.native_menu = true;
                }
                Err(error) => eprintln!("Native menu unavailable; using in-window menus: {error}"),
            }
            Ok(Box::new(desktop))
        }),
    )
}

#[cfg(target_os = "macos")]
fn minimize_macos_window() {
    // egui-winit caches Minimized(true) from a viewport command on macOS, and a
    // Dock restore does not clear that flag. Let AppKit handle both transitions.
    // Defer until the current frame has finished presenting.
    dispatch2::DispatchQueue::main().exec_async(|| {
        if let Some(marker) = objc2::MainThreadMarker::new()
            && let Some(window) =
                objc2_app_kit::NSApplication::sharedApplication(marker).keyWindow()
        {
            window.miniaturize(None);
        }
    });
}

fn close_app(ctx: &egui::Context) {
    #[cfg(target_os = "macos")]
    {
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        dispatch2::DispatchQueue::main().exec_async(|| {
            if let Some(marker) = objc2::MainThreadMarker::new() {
                objc2_app_kit::NSApplication::sharedApplication(marker).terminate(None);
            }
        });
    }
    #[cfg(not(target_os = "macos"))]
    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use scrupulous_studio_engine::Command;
    use scrupulous_studio_ui::CloseDialogChoice;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);

    #[test]
    fn transcription_folder_reads_nested_files_and_preserves_other_entries() {
        use scrupulous_studio_engine::transcription_library::{SearchOptions, search};

        let folder = tempfile::tempdir().unwrap();
        let nested = folder.path().join("Season 1");
        std::fs::create_dir(&nested).unwrap();
        let srt = b"1\n00:00:00,000 --> 00:00:01,000\nA northbound train\n";
        std::fs::write(nested.join("Episode.SRT"), srt).unwrap();
        std::fs::write(folder.path().join("Notes.txt"), "Unrelated notes").unwrap();
        std::fs::write(folder.path().join("Broken.srt"), "Invalid cues").unwrap();
        let mut document = scrupulous_switcher::subtitle::read_bytes(srt, Some("srt")).unwrap();
        document.title_page.title = "Native Transcription".into();
        let native = folder.path().join("Native.scrupulous-subs");
        std::fs::write(
            &native,
            scrupulous_switcher::encode(&native, &document).unwrap(),
        )
        .unwrap();

        let library = TranscriptionLibrary::open(folder.path()).unwrap();
        assert_eq!(library.files.len(), 3);
        assert_eq!(library.files[0].path, Path::new("Native.scrupulous-subs"));
        assert_eq!(library.files[1].path, Path::new("Notes.txt"));
        assert_eq!(library.files[2].path, Path::new("Season 1/Episode.SRT"));
        assert_eq!(library.issues.len(), 1);
        assert!(library.issues[0].contains("Broken.srt"));
        assert_eq!(
            search(&library, "train", SearchOptions::default(), None)
                .unwrap()
                .len(),
            2
        );
        assert_eq!(std::fs::read(nested.join("Episode.SRT")).unwrap(), srt);
    }

    #[test]
    fn library_folder_round_trip_and_rejects_unknown_paths() {
        let folder = tempfile::tempdir().unwrap();
        let file = library_files().into_iter().next().unwrap();
        let source = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../library")
            .join(&file.path);
        let original = std::fs::read(source).unwrap();
        let stored = LibraryStoredFile {
            path: file.path.clone(),
            bytes: original.clone(),
        };
        save_library_file(folder.path(), &stored).unwrap();
        let restored = read_library_folder(folder.path()).unwrap();
        assert_eq!(restored.len(), 1);
        assert_eq!(restored[0].path, file.path);
        assert_eq!(restored[0].bytes, original);
        let outside = LibraryStoredFile {
            path: "../outside.scrupulous".into(),
            bytes: vec![1],
        };
        assert!(save_library_file(folder.path(), &outside).is_err());
        assert!(!folder.path().join("../outside.scrupulous").exists());
    }

    fn desktop(mut app: ScriptApp) -> Desktop {
        let dir = std::env::temp_dir().join(format!(
            "scrupulous-studio-lifecycle-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let backup_vault_dir = dir.join("backup-vault");
        app.set_backup_vault_root(backup_vault_dir.clone());
        let saved_appearance = app.appearance();
        let saved_toolbar_icon_color = app.toolbar_icon_color;
        Desktop {
            app,
            clipboard: clipboard::Clipboard::default(),
            finder_open_receiver: std::sync::mpsc::channel().1,
            #[cfg(target_os = "macos")]
            _finder_open_handler: None,
            pending: None,
            pdf_load: None,
            adaptive_load: None,
            transcription_load: None,
            library_download: None,
            transcription_folder: None,
            transcription_bookmarks_file: dir.join("transcription-bookmarks.json"),
            pdf_review: None,
            pdf_debug_correction: None,
            raster_pdf_export: None,
            mp4_export_seconds: None,
            mp4_export: None,
            video_review: VideoReview::new(dir.join("models/video-action")),
            ai_workstation: AiWorkstation::new(dir.join("models/scene-writing")),
            allow_close: false,
            last_recovery: Instant::now(),
            last_vault_backup: Instant::now(),
            recovery_file: dir.join("recovery.scrupulous-project-recovery"),
            backup_vault_dir,
            custom_dict_file: dir.join("dictionary.txt"),
            appearance_file: dir.join("appearance.json"),
            map_patterns_file: dir.join("appearance-patterns.json"),
            saved_map_patterns: Vec::new(),
            typewriter_file: dir.join("typewriter.json"),
            saved_typewriter: scrupulous_studio_ui::TypewriterSettings::default(),
            soundscapes_file: dir.join("soundscapes.json"),
            saved_soundscapes: scrupulous_studio_ui::SoundscapeSettings::default(),
            cursor_file: dir.join("cursor.json"),
            saved_cursor: scrupulous_studio_ui::CursorSettings::default(),
            writer_preferences_file: dir.join("writer-preferences.json"),
            saved_writer_preferences: scrupulous_studio_doc::WriterPreferences::default(),
            writer_preferences_needs_save: false,
            table_read_file: dir.join("table-read.json"),
            saved_table_read: scrupulous_studio_ui::TableReadSettings::default(),
            audio: Audio::default(),
            speech: speech::SpeechWorker::new(),
            saved_appearance,
            saved_toolbar_icon_color,
            smoke_deadline: None,
            last_title: String::new(),
            last_menu_sync: 0,
            #[cfg(target_os = "macos")]
            native_menus: None,
            #[cfg(target_os = "macos")]
            mac_ctrl_click_active: false,
        }
    }
    fn edit(desktop: &mut Desktop) {
        desktop.app.command(Command::SetText {
            id: desktop.app.session.selected,
            text: "A revised scene.".into(),
        });
    }

    #[test]
    fn native_menu_close_and_quit_use_the_unsaved_work_prompt() {
        let ctx = egui::Context::default();
        let mut desktop = desktop(ScriptApp::new(Session::blank()));
        edit(&mut desktop);
        for action in [FileAction::CloseDocument, FileAction::Quit] {
            desktop
                .app
                .run_menu_action(scrupulous_studio_ui::MenuAction::File(action), &ctx);
            let requested = desktop.app.file_action.take().unwrap();
            desktop.request(requested, &ctx);
            assert_eq!(desktop.pending, Some(action));
            assert!(!desktop.allow_close && desktop.app.has_document());
            desktop.resolve_close_choice(CloseDialogChoice::Cancel, &ctx);
            assert!(desktop.pending.is_none() && desktop.app.session.dirty());
        }
        std::fs::remove_dir_all(desktop.recovery_file.parent().unwrap()).unwrap();
    }
    #[test]
    fn appearance_preferences_round_trip_and_invalid_files_use_the_defaults() {
        let ctx = egui::Context::default();
        let mut desktop = desktop(ScriptApp::without_document());
        desktop
            .app
            .set_document_theme(&ctx, scrupulous_studio_ui::DocumentTheme::Sepia);
        desktop.remember_appearance();
        assert_eq!(
            load_appearance(&desktop.appearance_file),
            desktop.app.appearance()
        );
        let custom = scrupulous_studio_ui::CustomTheme {
            paper: [12, 40, 52],
            ink: [230, 245, 248],
            selection: [30, 80, 96],
        };
        desktop.app.set_custom_theme(&ctx, custom);
        desktop.remember_appearance();
        let loaded = load_appearance(&desktop.appearance_file);
        assert_eq!(loaded.custom, custom);
        assert_eq!(loaded.document, scrupulous_studio_ui::DocumentTheme::Custom);
        desktop
            .app
            .set_document_theme(&ctx, scrupulous_studio_ui::DocumentTheme::Sepia);
        desktop.remember_appearance();
        assert!(!desktop.app.has_document() && !desktop.app.unsaved());
        let mut reopened = ScriptApp::new(Session::blank());
        reopened.set_appearance(&ctx, load_appearance(&desktop.appearance_file));
        assert_eq!(
            reopened.document_theme,
            scrupulous_studio_ui::DocumentTheme::Sepia
        );
        assert_eq!(
            reopened.theme_mode,
            scrupulous_studio_ui::ThemeMode::DarkWithLightPage
        );
        std::fs::write(&desktop.appearance_file, b"broken JSON").unwrap();
        assert_eq!(
            load_appearance(&desktop.appearance_file),
            Appearance::default()
        );
        std::fs::write(&desktop.appearance_file, vec![b' '; 4097]).unwrap();
        assert_eq!(
            load_appearance(&desktop.appearance_file),
            Appearance::default()
        );
        std::fs::remove_dir_all(desktop.appearance_file.parent().unwrap()).unwrap();
    }
    #[test]
    fn appearance_map_patterns_persist_without_dirtying_the_screenplay() {
        let mut desktop = desktop(ScriptApp::new(Session::sample().unwrap()));
        let before = desktop.app.session.document.clone();
        desktop.app.appearance_patterns = vec![scrupulous_studio_engine::appearances::Pattern {
            name: "Props".into(),
            pattern: r"@(\w+)".into(),
            flags: "g".into(),
            description: "Props".into(),
        }];
        desktop.remember_map_patterns();
        assert_eq!(
            load_map_patterns(&desktop.map_patterns_file),
            desktop.app.appearance_patterns
        );
        assert_eq!(desktop.app.session.document, before);
        assert!(!desktop.app.unsaved());
        std::fs::write(&desktop.map_patterns_file, b"broken JSON").unwrap();
        assert!(load_map_patterns(&desktop.map_patterns_file).is_empty());
        let invalid = vec![scrupulous_studio_engine::appearances::Pattern {
            name: "Props".into(),
            pattern: "[".into(),
            ..Default::default()
        }];
        std::fs::write(
            &desktop.map_patterns_file,
            serde_json::to_vec(&invalid).unwrap(),
        )
        .unwrap();
        assert!(load_map_patterns(&desktop.map_patterns_file).is_empty());
        assert!(save_map_patterns(&desktop.map_patterns_file, &invalid).is_err());
        std::fs::remove_dir_all(desktop.recovery_file.parent().unwrap()).unwrap();
    }
    #[test]
    fn typewriter_preferences_round_trip_and_reject_invalid_data_without_script_edits() {
        let mut desktop = desktop(ScriptApp::new(Session::sample().unwrap()));
        let before = desktop.app.session.document.clone();
        desktop.app.typewriter = scrupulous_studio_ui::TypewriterSettings {
            enabled: true,
            volume: 0.27,
            hide_panels: false,
            ink_animation: false,
            ..Default::default()
        };
        desktop.remember_typewriter();
        assert_eq!(
            load_typewriter(&desktop.typewriter_file),
            desktop.app.typewriter
        );
        assert_eq!(desktop.app.session.document, before);
        assert!(!desktop.app.unsaved());
        std::fs::write(
            &desktop.typewriter_file,
            br#"{"enabled":true,"volume":0.27,"hide_panels":false,"ink_animation":false,"typing_animation":true}"#,
        )
        .unwrap();
        assert_eq!(
            load_typewriter(&desktop.typewriter_file),
            desktop.app.typewriter
        );
        for bytes in [
            b"broken JSON".as_slice(),
            br#"{"volume":1.5}"#.as_slice(),
            br#"{"volume":-0.1}"#.as_slice(),
        ] {
            std::fs::write(&desktop.typewriter_file, bytes).unwrap();
            assert_eq!(
                load_typewriter(&desktop.typewriter_file),
                scrupulous_studio_ui::TypewriterSettings::default()
            );
        }
        assert!(
            save_typewriter(
                &desktop.typewriter_file,
                scrupulous_studio_ui::TypewriterSettings {
                    volume: f32::NAN,
                    ..Default::default()
                }
            )
            .is_err()
        );
        std::fs::remove_dir_all(desktop.typewriter_file.parent().unwrap()).unwrap();
    }
    #[test]
    fn soundscapes_preferences_round_trip_and_reject_invalid_data_without_script_edits() {
        let mut desktop = desktop(ScriptApp::new(Session::sample().unwrap()));
        let before = desktop.app.session.document.clone();
        desktop.app.soundscapes = scrupulous_studio_ui::SoundscapeSettings {
            enabled: true,
            master_volume: 0.8,
            rain_enabled: true,
            rain_volume: 0.75,
            cafe_enabled: true,
            cafe_volume: 0.65,
            typing_only: true,
            musical_keys_enabled: true,
            musical_keys_instrument: scrupulous_studio_ui::MusicalInstrument::Xylophone,
            ..Default::default()
        };
        desktop.remember_soundscapes();
        assert_eq!(
            load_soundscapes(&desktop.soundscapes_file),
            desktop.app.soundscapes
        );
        assert_eq!(desktop.app.session.document, before);
        assert!(!desktop.app.unsaved());
        std::fs::write(
            &desktop.soundscapes_file,
            br#"{"enabled":true,"master_volume":0.8,"typing_only":true,"musical_keys_enabled":true}"#,
        )
        .unwrap();
        let legacy = load_soundscapes(&desktop.soundscapes_file);
        assert!(legacy.enabled && legacy.typing_only && legacy.musical_keys_enabled);
        assert_eq!(
            legacy.musical_keys_instrument,
            scrupulous_studio_ui::MusicalInstrument::Piano
        );
        assert_eq!(legacy.master_volume, 0.8);
        for bytes in [
            b"broken JSON".as_slice(),
            br#"{"master_volume":1.5}"#.as_slice(),
            br#"{"rain_volume":-0.1}"#.as_slice(),
        ] {
            std::fs::write(&desktop.soundscapes_file, bytes).unwrap();
            assert_eq!(
                load_soundscapes(&desktop.soundscapes_file),
                scrupulous_studio_ui::SoundscapeSettings::default()
            );
        }
        assert!(
            save_soundscapes(
                &desktop.soundscapes_file,
                scrupulous_studio_ui::SoundscapeSettings {
                    master_volume: f32::NAN,
                    ..Default::default()
                }
            )
            .is_err()
        );
        std::fs::remove_dir_all(desktop.soundscapes_file.parent().unwrap()).unwrap();
    }
    #[test]
    fn cursor_preferences_round_trip_and_reject_invalid_data_without_script_edits() {
        let mut desktop = desktop(ScriptApp::new(Session::sample().unwrap()));
        let before = desktop.app.session.document.clone();
        desktop.app.cursor_settings = scrupulous_studio_ui::CursorSettings {
            style: scrupulous_studio_ui::CursorStyle::Block,
            blink: scrupulous_studio_ui::CursorBlink::Solid,
            blink_speed: 0.75,
            color: scrupulous_studio_ui::CursorColor::TerminalGreen,
            width: 3.5,
        };
        desktop.remember_cursor();
        assert_eq!(
            load_cursor(&desktop.cursor_file),
            desktop.app.cursor_settings
        );
        assert_eq!(desktop.app.session.document, before);
        assert!(!desktop.app.unsaved());
        for bytes in [
            b"broken JSON".as_slice(),
            br#"{"width":15.0}"#.as_slice(),
            br#"{"width":0.1}"#.as_slice(),
            br#"{"blink_speed":10.0}"#.as_slice(),
            br#"{"blink_speed":0.05}"#.as_slice(),
        ] {
            std::fs::write(&desktop.cursor_file, bytes).unwrap();
            assert_eq!(
                load_cursor(&desktop.cursor_file),
                scrupulous_studio_ui::CursorSettings::default()
            );
        }
        assert!(
            save_cursor(
                &desktop.cursor_file,
                scrupulous_studio_ui::CursorSettings {
                    width: f32::NAN,
                    ..Default::default()
                }
            )
            .is_err()
        );
        assert!(
            save_cursor(
                &desktop.cursor_file,
                scrupulous_studio_ui::CursorSettings {
                    blink_speed: f32::NAN,
                    ..Default::default()
                }
            )
            .is_err()
        );
        std::fs::remove_dir_all(desktop.cursor_file.parent().unwrap()).unwrap();
    }
    fn dialog(desktop: &mut Desktop) {
        desktop.app.open_close_dialog("Saved Draft", None);
        desktop.app.close_dialog.as_mut().unwrap().where_dir =
            desktop.recovery_file.parent().unwrap().to_path_buf();
    }
    fn clean_up(desktop: &Desktop) {
        std::fs::remove_dir_all(desktop.recovery_file.parent().unwrap()).unwrap();
    }

    #[test]
    fn native_window_close_keeps_the_application_open_and_new_can_reopen_a_document() {
        let mut desktop = desktop(ScriptApp::new(Session::sample().unwrap()));
        let ctx = egui::Context::default();
        desktop.request_window_close(&ctx);
        assert!(!desktop.app.has_document());
        assert!(!desktop.allow_close);
        assert!(desktop.pending.is_none());
        desktop.request_window_close(&ctx);
        assert!(!desktop.allow_close);
        desktop.perform(FileAction::New, &ctx);
        assert!(desktop.app.has_document());
        clean_up(&desktop);
    }

    #[test]
    fn cancel_close_keeps_edits_and_discard_restores_only_the_current_document() {
        let mut desktop = desktop(ScriptApp::new(Session::sample().unwrap()));
        let ctx = egui::Context::default();
        let original = desktop.app.session.document.clone();
        desktop.app.create_project("Another project".into());
        edit(&mut desktop);
        desktop.request(FileAction::CloseDocument, &ctx);
        assert_eq!(desktop.pending, Some(FileAction::CloseDocument));
        dialog(&mut desktop);
        desktop.resolve_close_choice(CloseDialogChoice::Cancel, &ctx);
        assert!(desktop.app.has_document() && desktop.app.session.dirty());
        assert!(desktop.pending.is_none());
        desktop.request(FileAction::CloseDocument, &ctx);
        dialog(&mut desktop);
        desktop.resolve_close_choice(CloseDialogChoice::Delete, &ctx);
        assert!(!desktop.app.has_document() && !desktop.allow_close);
        assert_eq!(
            desktop.app.library.projects[0].documents[0]
                .document
                .as_ref(),
            &original
        );
        assert_eq!(desktop.app.library.projects[1].name, "Another project");
        assert!(desktop.app.unsaved());
        clean_up(&desktop);
    }

    #[test]
    fn save_then_close_writes_the_document_and_can_open_it_again() {
        let mut desktop = desktop(ScriptApp::new(Session::sample().unwrap()));
        let ctx = egui::Context::default();
        let paragraph = desktop.app.session.selected;
        edit(&mut desktop);
        desktop.request(FileAction::CloseDocument, &ctx);
        dialog(&mut desktop);
        let path = desktop
            .recovery_file
            .parent()
            .unwrap()
            .join("Saved Draft.scrupulous");
        desktop.resolve_close_choice(CloseDialogChoice::Save, &ctx);
        assert!(!desktop.app.has_document() && !desktop.allow_close);
        assert!(desktop.pending.is_none());
        assert!(path.exists());
        assert!(desktop.open(&path));
        assert_eq!(
            desktop
                .app
                .session
                .document
                .paragraph(paragraph)
                .unwrap()
                .text,
            "A revised scene."
        );
        clean_up(&desktop);
    }

    #[test]
    fn failed_save_keeps_the_document_and_close_prompt_open() {
        let mut desktop = desktop(ScriptApp::new(Session::sample().unwrap()));
        let ctx = egui::Context::default();
        edit(&mut desktop);
        let before = desktop.app.session.document.clone();
        desktop.request(FileAction::CloseDocument, &ctx);
        dialog(&mut desktop);
        desktop
            .app
            .close_dialog
            .as_mut()
            .unwrap()
            .where_dir
            .push("missing-folder");
        desktop.resolve_close_choice(CloseDialogChoice::Save, &ctx);
        assert!(desktop.app.has_document() && desktop.app.session.dirty());
        assert_eq!(desktop.app.session.document, before);
        assert!(desktop.app.close_dialog.is_some());
        assert_eq!(desktop.pending, Some(FileAction::CloseDocument));
        assert!(desktop.app.error.is_some());
        assert!(!desktop.allow_close);
        clean_up(&desktop);
    }

    #[test]
    fn closing_one_document_keeps_other_unsaved_scripts_and_their_recovery() {
        let mut desktop = desktop(ScriptApp::new(Session::sample().unwrap()));
        let ctx = egui::Context::default();
        edit(&mut desktop);
        let edited = desktop.app.session.document_with_cursor_position();
        desktop.app.create_script("Second script".into());
        desktop.last_recovery = Instant::now() - Duration::from_secs(16);
        desktop.recovery_tick();
        assert!(desktop.recovery_file.exists());
        desktop.request(FileAction::CloseDocument, &ctx);
        assert!(desktop.app.has_document());
        assert_eq!(
            desktop.app.library.projects[0].documents[0]
                .document
                .as_ref(),
            &edited
        );
        assert!(desktop.app.unsaved());
        assert!(desktop.recovery_file.exists());
        desktop.request(FileAction::Quit, &ctx);
        assert_eq!(desktop.pending, Some(FileAction::Quit));
        desktop.resolve_close_choice(CloseDialogChoice::Cancel, &ctx);
        assert!(!desktop.allow_close);
        clean_up(&desktop);
    }

    #[test]
    fn no_document_save_and_export_do_not_create_a_placeholder_script() {
        let mut desktop = desktop(ScriptApp::without_document());
        let ctx = egui::Context::default();
        for action in [
            FileAction::Save,
            FileAction::SaveAs,
            FileAction::Export("pdf"),
        ] {
            desktop.perform(action, &ctx);
        }
        assert!(!desktop.app.has_document() && !desktop.app.unsaved());
        assert!(desktop.app.library.projects[0].documents.is_empty());
        assert!(
            std::fs::read_dir(desktop.recovery_file.parent().unwrap())
                .unwrap()
                .next()
                .is_none()
        );
        clean_up(&desktop);
    }

    #[test]
    fn empty_workspace_closes_without_asking_to_save_unsaved_changes() {
        let ctx = egui::Context::default();
        let mut desktop = desktop(ScriptApp::without_document());
        assert!(desktop.app.is_workspace_empty());
        assert!(!desktop.app.unsaved());

        // Native window close directly closes the app on an empty workspace
        desktop.request_window_close(&ctx);
        assert!(desktop.allow_close);
        assert!(desktop.pending.is_none());
        clean_up(&desktop);
    }

    #[test]
    fn empty_workspace_quit_and_close_document_close_without_prompt() {
        let ctx = egui::Context::default();
        let mut desktop = desktop(ScriptApp::without_document());

        // Quit closes immediately without prompt
        desktop.request(FileAction::Quit, &ctx);
        assert!(desktop.allow_close);
        assert!(desktop.pending.is_none());

        // CloseDocument on empty workspace also closes without prompt
        desktop.allow_close = false;
        desktop.request(FileAction::CloseDocument, &ctx);
        assert!(desktop.allow_close);
        assert!(desktop.pending.is_none());
        clean_up(&desktop);
    }

    #[test]
    fn empty_workspace_with_empty_project_or_blank_script_closes_without_prompt() {
        let ctx = egui::Context::default();
        let mut desktop = desktop(ScriptApp::without_document());

        // Creating an empty project without scripts is still an empty workspace
        desktop.app.create_project("Empty Project".into());
        assert!(desktop.app.is_workspace_empty());
        assert!(!desktop.app.unsaved());

        desktop.request_window_close(&ctx);
        assert!(desktop.allow_close);
        assert!(desktop.pending.is_none());

        // Adopting an unedited blank session is still an empty workspace
        desktop.allow_close = false;
        desktop.app.adopt_session(Session::blank());
        assert!(desktop.app.is_workspace_empty());
        assert!(!desktop.app.unsaved());

        desktop.request_window_close(&ctx);
        assert!(desktop.allow_close);
        assert!(desktop.pending.is_none());

        // Once text is entered, it is no longer empty and will require prompt
        desktop.allow_close = false;
        edit(&mut desktop);
        assert!(!desktop.app.is_workspace_empty());
        assert!(desktop.app.unsaved());

        desktop.request(FileAction::Quit, &ctx);
        assert_eq!(desktop.pending, Some(FileAction::Quit));
        assert!(!desktop.allow_close);
        desktop.resolve_close_choice(CloseDialogChoice::Cancel, &ctx);

        clean_up(&desktop);
    }

    #[test]
    fn desktop_creates_a_storyboard_and_prompts_before_discarding_edits() {
        let ctx = egui::Context::default();
        let mut desktop = desktop(ScriptApp::without_document());
        desktop.perform(FileAction::NewStoryboard, &ctx);
        assert_eq!(
            desktop.app.session.document.kind,
            scrupulous_studio_doc::DocumentKind::Storyboard
        );
        assert_eq!(
            desktop
                .app
                .session
                .document
                .storyboard
                .as_ref()
                .unwrap()
                .shot_count(),
            1
        );
        desktop
            .app
            .command(scrupulous_studio_engine::Command::EditStoryboard {
                edit: scrupulous_studio_engine::StoryboardEdit::SetShotText {
                    shot: 2,
                    action: "A door opens.".into(),
                    dialogue: String::new(),
                },
            });
        desktop.request(FileAction::CloseDocument, &ctx);
        assert_eq!(desktop.pending, Some(FileAction::CloseDocument));
        desktop.resolve_close_choice(CloseDialogChoice::Cancel, &ctx);
        assert!(desktop.app.has_document());
        clean_up(&desktop);
    }

    #[test]
    fn desktop_creates_a_multi_cam_sitcom_as_a_screenplay() {
        let ctx = egui::Context::default();
        let mut desktop = desktop(ScriptApp::without_document());
        desktop.perform(FileAction::NewMultiCamSitcom, &ctx);
        let document = &desktop.app.session.document;
        assert_eq!(
            document.kind,
            scrupulous_studio_doc::DocumentKind::Screenplay
        );
        assert!(document.element_definition("Action").unwrap().uppercase);
        assert_eq!(
            document.element_definition("Dialogue").unwrap().spacing,
            2.0
        );
        assert_eq!(document.element_name(&document.paragraphs[0]), "New Act");
        clean_up(&desktop);
    }

    #[test]
    fn pdf_import_polling_uses_latest_preview_and_cancellation_preserves_the_document() {
        let ctx = egui::Context::default();
        let mut desktop = desktop(ScriptApp::new(Session::sample().unwrap()));
        let original = desktop.app.session.document.clone();
        let (sender, receiver) = mpsc::channel();
        let cancelled = Arc::new(AtomicBool::new(false));
        let updates = Arc::new(Mutex::new(Some(scrupulous_studio_ui::PdfImportSnapshot {
            page_index: 9,
            total_pages: 56,
            completed_pages: 9,
            ..Default::default()
        })));
        desktop.pdf_load = Some(ActivePdfLoad {
            path: "example.pdf".into(),
            destination: PdfLoadDestination::Import,
            receiver,
            updates: updates.clone(),
            cancelled: cancelled.clone(),
            show_progress: Arc::new(AtomicBool::new(false)),
            preview: scrupulous_studio_ui::PdfImportPreview::new("example.pdf".into()),
        });
        desktop.poll_pdf_load(&ctx);
        assert_eq!(
            desktop
                .pdf_load
                .as_ref()
                .unwrap()
                .preview
                .snapshot
                .page_index,
            9
        );
        assert!(updates.lock().unwrap().is_none());
        desktop.cancel_pdf_load(&ctx);
        assert!(cancelled.load(Ordering::Relaxed));
        assert!(desktop.pdf_load.is_none());
        assert!(
            sender
                .send(PdfLoadMessage::Finished(Ok(PdfLoadResult {
                    session: Session::blank(),
                    debug_save: None,
                    page_elements: Vec::new(),
                })))
                .is_err()
        );
        desktop.poll_pdf_load(&ctx);
        assert_eq!(desktop.app.session.document, original);
        assert!(desktop.app.error.is_none());
        clean_up(&desktop);
    }

    #[test]
    fn test_desktop_novel_mode_and_screenplay_export_guards() {
        let ctx = egui::Context::default();
        let mut desktop = desktop(ScriptApp::without_document());

        // Perform NewNovel
        desktop.perform(FileAction::NewNovel, &ctx);
        assert!(desktop.app.has_document());
        assert_eq!(
            desktop.app.session.document.kind,
            scrupulous_studio_doc::DocumentKind::Novel
        );
        assert_eq!(
            desktop
                .app
                .session
                .document
                .element_name(&desktop.app.session.document.paragraphs[0]),
            "Chapter Title"
        );

        // Generic document exports are available in Novel mode; screenplay interchange stays off.
        assert!(
            scrupulous_switcher::ExportFormat::Pdf
                .supports_document_kind(desktop.app.session.document.kind)
        );
        assert!(
            scrupulous_switcher::ExportFormat::Markdown
                .supports_document_kind(desktop.app.session.document.kind)
        );
        assert!(
            !scrupulous_switcher::ExportFormat::FinalDraft
                .supports_document_kind(desktop.app.session.document.kind)
        );

        // Attempting import format on novel should be rejected
        desktop.perform(
            FileAction::ImportFormat(scrupulous_switcher::ImportFormat::Fountain),
            &ctx,
        );
        assert_eq!(
            desktop.app.error.as_deref(),
            Some("Importing formats is only supported for screenplays.")
        );

        clean_up(&desktop);
    }
}
