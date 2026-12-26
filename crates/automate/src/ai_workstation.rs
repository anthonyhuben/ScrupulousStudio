//! A local screenplay drafting and chat panel for Scrupulous Studio desktop.
mod chat;
mod context;
mod continuity;
mod facts;
mod model;
mod outline;
mod worker;

pub use facts::QuickQueryModel;
pub use worker::run_if_requested;

use crate::model_download;
use chat::{ChatTarget, Conversation};
use context::{compose_prompt, scene_heading};
#[cfg(test)]
use context::{writing_prompt, writing_prompt_as};
use model::{GeneratedPasses, GeneratedText, WritingModel};
use scrupulous_studio_doc::{Document, Element, Id, Paragraph};
use scrupulous_studio_engine::{SceneDraftEdit, SceneDraftFormat, scene_draft};
use scrupulous_studio_ui::{
    AI_WORKSTATION_NAME, SceneSnapshot, ScriptApp, eligible_heading, scene_at_cursor,
};
use std::{
    collections::HashMap,
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
};

const MAX_NOTES_BYTES: usize = 24 * 1024;
const WORKSTATION_FORMAT: SceneDraftFormat = SceneDraftFormat::Scruple;

#[derive(Clone, Copy, PartialEq, Eq)]
enum NoteKind {
    GenreTone,
    Scene,
    Character,
}

impl NoteKind {
    const ALL: [Self; 3] = [Self::GenreTone, Self::Scene, Self::Character];

    fn label(self) -> &'static str {
        match self {
            Self::GenreTone => "Genre and tone notes",
            Self::Scene => "Scene description",
            Self::Character => "Character descriptions",
        }
    }
}

struct Note {
    kind: NoteKind,
    path: PathBuf,
    text: String,
}

impl Note {
    fn read(kind: NoteKind, path: PathBuf, remaining: usize) -> Result<Self, String> {
        let text = read_markdown(&path, remaining)?;
        Ok(Self { kind, path, text })
    }
}

fn read_markdown(path: &Path, remaining: usize) -> Result<String, String> {
    let name = file_name(path);
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take((remaining + 1) as u64).read_to_end(&mut bytes))
        .map_err(|error| format!("Could not read {name}. {error}"))?;
    if bytes.len() > remaining {
        return Err(format!(
            "Could not add {name}. Keep the attached Markdown under 24 KiB total."
        ));
    }
    let text = std::str::from_utf8(&bytes)
        .map_err(|_| format!("{name} must be UTF-8 Markdown."))?
        .trim_start_matches('\u{feff}')
        .trim();
    if text.is_empty() {
        return Err(format!("{name} contains no notes."));
    }
    Ok(text.to_owned())
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum SceneTarget {
    #[default]
    Cursor,
    End,
    Scene(Id),
}

impl SceneTarget {
    fn resolve(self, document: &Document, selected: Id) -> Option<Id> {
        match self {
            Self::Cursor => scene_at_cursor(document, selected),
            Self::End => None,
            Self::Scene(id) => scene_heading(document, id).map(|p| p.id),
        }
    }
}

#[derive(Default)]
struct Brief {
    target: SceneTarget,
    use_scene_plan: bool,
    selected_only: bool,
    skip_beats: bool,
    short_scene: bool,
    references: Vec<Id>,
    instructions: String,
    notes: Vec<Note>,
    brainstorm: Option<Brainstorm>,
    focus: BrainstormFocus,
    outline: Option<outline::OutlineReview>,
    direction: Option<(Id, String)>,
    draft: Option<Passes<Draft>>,
    error: Option<String>,
}

impl Brief {
    fn direction_for(&self, target: Option<Id>) -> Option<&str> {
        self.direction
            .as_ref()
            .filter(|(scene, _)| Some(*scene) == target)
            .map(|(_, idea)| idea.as_str())
    }

    fn use_idea(&mut self, index: usize) {
        if let Some(brainstorm) = &self.brainstorm
            && let Some(idea) = brainstorm.ideas.get(index)
        {
            self.target = SceneTarget::Scene(brainstorm.scene);
            self.direction = Some((brainstorm.scene, idea.clone()));
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum WritingTask {
    Draft,
    Revise,
    PolishAction,
    PolishDialogue,
    Brainstorm,
    Plan,
    FromPlan,
}

impl WritingTask {
    fn paragraph_kind(self) -> Option<Element> {
        match self {
            Self::PolishAction => Some(Element::Action),
            Self::PolishDialogue => Some(Element::Dialogue),
            _ => None,
        }
    }

    fn at_cursor(document: &Document, selected: Id, scene: Option<Id>) -> Option<Self> {
        if scene.is_none() || scene_at_cursor(document, selected) != scene {
            return None;
        }
        let p = document.paragraph(selected).filter(|p| !p.omitted)?;
        match p.kind {
            Element::Action => Some(Self::PolishAction),
            Element::Dialogue => Some(Self::PolishDialogue),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum BrainstormFocus {
    Intention,
    #[default]
    Obstacle,
    Reaction,
}

impl BrainstormFocus {
    fn label(self) -> &'static str {
        match self {
            Self::Intention => "Intention",
            Self::Obstacle => "Obstacle",
            Self::Reaction => "Reaction",
        }
    }
}

struct Brainstorm {
    scene: Id,
    focus: BrainstormFocus,
    ideas: [String; 3],
}

impl Brainstorm {
    fn from_result(scene: Id, result: GeneratedText) -> Result<Self, String> {
        let ideas: [String; 3] = serde_json::from_str(&result.text)
            .map_err(|_| "The model returned incomplete ideas. Try brainstorming again.")?;
        if ideas.iter().any(|idea| idea.trim().is_empty()) {
            return Err("The model returned a blank idea. Try brainstorming again.".into());
        }
        Ok(Self {
            scene,
            focus: BrainstormFocus::default(),
            ideas: ideas.map(|idea| idea.trim().to_owned()),
        })
    }
}

#[derive(Clone)]
struct DraftTarget {
    id: Id,
    heading: String,
    fingerprint: u64,
    paragraph: Option<Id>,
}

struct Passes<T> {
    first: T,
    second: Option<T>,
    show_second: bool,
}

impl<T> Passes<T> {
    fn selected(&self) -> &T {
        self.second
            .as_ref()
            .filter(|_| self.show_second)
            .unwrap_or(&self.first)
    }

    fn show_selector(&mut self, ui: &mut egui::Ui) {
        if self.second.is_some() {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.show_second, false, "First Pass");
                ui.selectable_value(&mut self.show_second, true, "Second Pass");
            });
        }
    }
}

impl GeneratedPasses {
    fn for_review(self, cancelled: bool) -> Option<(Passes<GeneratedText>, Option<String>)> {
        if cancelled && self.second.is_none() {
            return None;
        }
        let (second, error) = match self.second {
            Some(Ok(second)) if !cancelled && second.text.trim() == self.first.text.trim() => {
                (None, Some("Second Pass returned the same text.".into()))
            }
            Some(Ok(second)) if !cancelled => (Some(second), None),
            Some(Err(error)) if !cancelled => (None, Some(format!("Second Pass failed. {error}"))),
            _ => (None, None),
        };
        Some((
            Passes {
                first: self.first,
                second,
                show_second: false,
            },
            error,
        ))
    }
}

struct Draft {
    target: Option<DraftTarget>,
    revise: bool,
    format: SceneDraftFormat,
    result: GeneratedText,
    preview: Result<Vec<Paragraph>, String>,
    edit_source: bool,
}

impl Draft {
    #[cfg(test)]
    fn new(target: Option<DraftTarget>, revise: bool, result: GeneratedText) -> Self {
        Self::new_as(
            &Document::default(),
            target,
            revise,
            WORKSTATION_FORMAT,
            result,
        )
    }

    fn new_as(
        document: &Document,
        target: Option<DraftTarget>,
        revise: bool,
        format: SceneDraftFormat,
        mut result: GeneratedText,
    ) -> Self {
        let single_paragraph = target
            .as_ref()
            .is_some_and(|target| target.paragraph.is_some());
        if !single_paragraph
            && revise
            && let Some(target) = &target
            && let Some((line, body)) = result.text.split_once('\n')
        {
            // Models sometimes repeat the fixed heading before the revised body.
            let heading = line.trim();
            let heading = heading.strip_prefix('.').unwrap_or(heading);
            if heading.eq_ignore_ascii_case(target.heading.trim()) && !body.trim().is_empty() {
                result.text = body.trim().to_owned();
            }
        }
        let formatted = match (&target, revise) {
            // Scene cleanup can split long action or reinterpret isolated dialogue.
            _ if single_paragraph => None,
            (Some(target), true) => scene_draft::format_generated_revision(
                document,
                &result.text,
                format,
                &target.heading,
            ),
            _ => scene_draft::format_generated_scene(document, &result.text, !revise, Some(format)),
        };
        if let Some(formatted) = formatted {
            result.text = formatted;
        }
        let preview =
            scene_draft::parse_as(&result.text, !revise, format).map_err(|error| error.to_string());
        Self {
            target,
            revise,
            format,
            result,
            edit_source: preview.is_err(),
            preview,
        }
    }

    fn validate_source(&mut self) {
        self.preview = scene_draft::parse_as(&self.result.text, !self.revise, self.format)
            .map_err(|error| error.to_string());
    }

    fn complete(&self) -> bool {
        self.preview.is_ok() && !self.result.reached_limit
    }

    fn edit(&self, document: &Document) -> Result<SceneDraftEdit, &'static str> {
        if let Some(target) = &self.target {
            let current = SceneSnapshot::capture(document, target.id);
            if current.is_none_or(|scene| scene.fingerprint != target.fingerprint) {
                return Err("The target scene changed. Generate a new draft or copy this result.");
            }
            if let Some(id) = target.paragraph {
                let original = document
                    .paragraph(id)
                    .ok_or("The paragraph is unavailable.")?;
                if !matches!(self.preview.as_deref(), Ok([p]) if p.kind == original.kind) {
                    return Err("Keep one paragraph of the original type.");
                }
                return Ok(SceneDraftEdit::ReplaceParagraph {
                    scene: target.id,
                    paragraph: id,
                });
            }
            return Ok(if self.revise {
                SceneDraftEdit::ReplaceBody(target.id)
            } else {
                SceneDraftEdit::InsertAfter(Some(target.id))
            });
        }
        if self.revise {
            return Err("Choose a scene to revise.");
        }
        Ok(SceneDraftEdit::InsertAfter(None))
    }
}

enum JobKind {
    Download {
        received: Arc<AtomicU64>,
        total: u64,
    },
    Generate {
        document: Id,
        task: WritingTask,
        second_pass: bool,
    },
    Chat {
        target: ChatTarget,
        second_pass: bool,
    },
}

enum JobOutput {
    Downloaded,
    Drafted {
        target: Option<DraftTarget>,
        revise: bool,
        format: SceneDraftFormat,
        passes: GeneratedPasses,
    },
    Brainstormed(Brainstorm),
    Planned(Box<Planned>),
    Chatted(GeneratedPasses),
}

#[derive(Clone, Default)]
struct LiveWriting {
    planning: bool,
    text: String,
    second: bool,
}

struct Planned {
    target: DraftTarget,
    original: Option<scrupulous_studio_doc::SceneMapping>,
    passes: Passes<outline::Outline>,
    error: Option<String>,
}

struct Job {
    kind: JobKind,
    cancelled: Arc<AtomicBool>,
    discard_result: bool,
    live: Arc<Mutex<LiveWriting>>,
    result: Receiver<Result<JobOutput, String>>,
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

impl Job {
    fn live(&self) -> LiveWriting {
        self.live
            .lock()
            .map(|live| live.clone())
            .unwrap_or_default()
    }

    fn start(
        ctx: &egui::Context,
        kind: JobKind,
        run: impl FnOnce(
            &AtomicBool,
            &egui::Context,
            &mut dyn FnMut(LiveWriting),
        ) -> Result<JobOutput, String>
        + Send
        + 'static,
    ) -> Result<Self, String> {
        let (sender, result) = mpsc::sync_channel(1);
        let cancelled = Arc::new(AtomicBool::new(false));
        let stop = cancelled.clone();
        let live = Arc::new(Mutex::new(LiveWriting::default()));
        let progress = live.clone();
        let ctx = ctx.clone();
        thread::Builder::new()
            .name("scrupulous-ai-workstation".into())
            .spawn(move || {
                let mut publish = |update| {
                    if let Ok(mut live) = progress.lock() {
                        *live = update;
                    }
                    ctx.request_repaint();
                };
                let output = run(&stop, &ctx, &mut publish);
                let _ = sender.send(output);
                ctx.request_repaint();
            })
            .map_err(|error| format!("Could not start the writing workstation. {error}"))?;
        Ok(Self {
            kind,
            cancelled,
            discard_result: false,
            live,
            result,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Compose,
    Chat,
}

pub struct AiWorkstation {
    cache_dir: PathBuf,
    total_ram: Option<u64>,
    model: Option<WritingModel>,
    workspace_epoch: u64,
    mode: Mode,
    second_pass: bool,
    chat_about_screenplay: bool,
    briefs: HashMap<Id, Brief>,
    conversations: HashMap<ChatTarget, Conversation>,
    job: Option<Job>,
    download_error: Option<String>,
}

impl AiWorkstation {
    pub fn new(cache_dir: PathBuf) -> Self {
        Self::with_total_ram(cache_dir, model::total_system_ram())
    }

    fn with_total_ram(cache_dir: PathBuf, total_ram: Option<u64>) -> Self {
        let models = || WritingModel::fitting_ram(total_ram);
        let model = models()
            .find(|model| model.file().is_cached(&cache_dir))
            .or_else(|| models().min_by_key(|model| model.file().bytes));
        Self {
            cache_dir,
            total_ram,
            model,
            workspace_epoch: 0,
            mode: Mode::Compose,
            second_pass: false,
            chat_about_screenplay: true,
            briefs: HashMap::new(),
            conversations: HashMap::new(),
            job: None,
            download_error: None,
        }
    }

    pub fn poll(&mut self, app: &ScriptApp) {
        let new_workspace = self.workspace_epoch != app.writing_workspace_epoch();
        if new_workspace {
            self.briefs.clear();
            self.conversations.clear();
            self.workspace_epoch = app.writing_workspace_epoch();
        }
        let open = app.open_document_ids();
        self.briefs.retain(|id, _| open.contains(id));
        self.conversations.retain(|target, _| target.is_open(open));

        let Some(job) = &mut self.job else { return };
        let close_job = match job.kind {
            JobKind::Download { .. } => false,
            JobKind::Generate { document, .. } => new_workspace || !open.contains(&document),
            JobKind::Chat { target, .. } => new_workspace || !target.is_open(open),
        };
        if close_job {
            job.discard_result = true;
            job.cancelled.store(true, Ordering::Relaxed);
        }
        let result = match job.result.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("The writing job stopped unexpectedly.".into()),
        };
        let cancelled = job.cancelled.load(Ordering::Relaxed);
        let document_for = |id| {
            if id == app.active_document {
                &app.session.document
            } else {
                app.library
                    .projects
                    .iter()
                    .flat_map(|project| &project.documents)
                    .find(|entry| entry.id == id)
                    .map_or(&app.session.document, |entry| entry.document.as_ref())
            }
        };
        match job.kind {
            JobKind::Download { .. } if !cancelled => self.download_error = result.err(),
            JobKind::Generate { document, .. } if !job.discard_result => {
                let layout = document_for(document);
                if let Some(brief) = self.briefs.get_mut(&document) {
                    match result {
                        Ok(JobOutput::Drafted {
                            target,
                            revise,
                            format,
                            passes,
                        }) => {
                            if let Some((passes, error)) = passes.for_review(cancelled) {
                                let first = Draft::new_as(
                                    layout,
                                    target.clone(),
                                    revise,
                                    format,
                                    passes.first,
                                );
                                let second = passes.second.map(|text| {
                                    Draft::new_as(layout, target, revise, format, text)
                                });
                                brief.draft = Some(Passes {
                                    show_second: !first.complete()
                                        && second.as_ref().is_some_and(Draft::complete),
                                    first,
                                    second,
                                });
                                brief.error = error;
                            }
                        }
                        Ok(JobOutput::Brainstormed(brainstorm)) if !cancelled => {
                            brief.brainstorm = Some(brainstorm)
                        }
                        Ok(JobOutput::Planned(plan)) => {
                            let Planned {
                                target,
                                original,
                                passes,
                                error,
                            } = *plan;
                            brief.outline =
                                Some(outline::OutlineReview::new(target, original, passes));
                            brief.error = if cancelled { None } else { error };
                        }
                        Err(error) if !cancelled => brief.error = Some(error),
                        _ => {}
                    }
                }
            }
            JobKind::Chat { target, .. } if !job.discard_result => {
                if let Some(conversation) = self.conversations.get_mut(&target) {
                    let layout = match target {
                        ChatTarget::Screenplay(id) => document_for(id),
                        ChatTarget::General => &app.session.document,
                    };
                    conversation.finish(result, cancelled, layout);
                }
            }
            _ => {}
        }
        self.job = None;
    }

    pub fn show(&mut self, app: &mut ScriptApp, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading(AI_WORKSTATION_NAME);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("×")
                    .on_hover_text("Close workstation")
                    .clicked()
                {
                    app.show_ai_workstation = false;
                }
            });
        });
        ui.separator();
        egui::CollapsingHeader::new("Local writing model")
            .id_salt("ai-workstation-model-section")
            .default_open(true)
            .show(ui, |ui| {
                self.show_model(ui);
                if ui
                    .button("Open Models Folder...")
                    .on_hover_text(self.cache_dir.display().to_string())
                    .clicked()
                    && let Err(error) = fs::create_dir_all(&self.cache_dir)
                        .map_err(|error| format!("Could not create the model folder. {error}"))
                        .and_then(|()| model_download::open_model_folder(&self.cache_dir))
                {
                    app.error = Some(error);
                    ui.request_repaint();
                }
            });
        self.show_job_status(ui);
        if let Some(error) = &self.download_error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.mode, Mode::Compose, "Compose");
            ui.selectable_value(&mut self.mode, Mode::Chat, "Chat");
            ui.weak("Scruple");
            ui.checkbox(&mut self.second_pass, "Second Pass")
                .on_hover_text(
                    "Generate a refined version of the first outline, scene draft, revision, or chat reply.",
                );
        });
        ui.separator();

        match self.mode {
            Mode::Compose => self.show_compose(app, ui),
            Mode::Chat => self.show_chat(app, ui),
        }
    }

    fn ready_model(&self) -> Option<WritingModel> {
        self.model
            .filter(|model| self.job.is_none() && model.file().is_cached(&self.cache_dir))
    }

    fn show_chat(&mut self, app: &mut ScriptApp, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.chat_about_screenplay, true, "This screenplay");
            ui.selectable_value(
                &mut self.chat_about_screenplay,
                false,
                "General storytelling",
            );
        });
        let target = if self.chat_about_screenplay {
            ChatTarget::Screenplay(app.active_document)
        } else {
            ChatTarget::General
        };
        let settings = self.ready_model().map(|model| GenerationSettings {
            cache_dir: &self.cache_dir,
            model,
            second_pass: self.second_pass,
            format: WORKSTATION_FORMAT,
        });
        let live = self
            .job
            .as_ref()
            .filter(|job| {
                !job.discard_result
                    && matches!(job.kind, JobKind::Chat { target: active, .. } if active == target)
            })
            .map(Job::live);
        let conversation = self.conversations.entry(target).or_default();
        let job = ui
            .push_id((self.workspace_epoch, target), |ui| {
                conversation.show(ui, app, target, settings, live.as_ref())
            })
            .inner;
        if let Some(job) = job {
            self.job = Some(job);
        }
    }

    fn show_compose(&mut self, app: &mut ScriptApp, ui: &mut egui::Ui) {
        let ready_model = self.ready_model();
        egui::ScrollArea::vertical()
            .id_salt("ai-workstation-compose")
            .show(ui, |ui| {
                let current = app.active_document;
                let brief = self.briefs.entry(current).or_default();
                ui.push_id(current, |ui| show_brief(ui, brief, app));

                let ready = ready_model.is_some();
                let document = &app.session.document;
                let target = brief.target.resolve(document, app.session.selected);
                let insertion_available =
                    target.is_some() || !matches!(brief.target, SceneTarget::Scene(_));
                ui.horizontal_wrapped(|ui| {
                    ui.label("Brainstorm focus");
                    for focus in [
                        BrainstormFocus::Intention,
                        BrainstormFocus::Obstacle,
                        BrainstormFocus::Reaction,
                    ] {
                        ui.selectable_value(&mut brief.focus, focus, focus.label());
                    }
                });
                let paragraph = WritingTask::at_cursor(document, app.session.selected, target);
                let mut task = None;
                let mut started = false;
                ui.horizontal_wrapped(|ui| {
                    for (action, label, enabled, hint) in [
                        (
                            WritingTask::Draft,
                            "Draft new scene",
                            insertion_available,
                            "Choose an insertion point.",
                        ),
                        (
                            WritingTask::Revise,
                            "Revise scene",
                            target.is_some(),
                            "Choose a scene to revise.",
                        ),
                        (
                            paragraph.unwrap_or(WritingTask::PolishAction),
                            "Revise paragraph",
                            paragraph.is_some(),
                            "Place the cursor in Action or Dialogue in the target scene.",
                        ),
                        (
                            WritingTask::Brainstorm,
                            "Brainstorm",
                            target.is_some(),
                            "Choose a scene to brainstorm.",
                        ),
                        (
                            WritingTask::Plan,
                            "Outline scene",
                            target.is_some(),
                            "Choose a scene to outline.",
                        ),
                        (
                            WritingTask::FromPlan,
                            "Write scene from outline",
                            target.is_some_and(|id| {
                                document.scene_mappings.get(&id).is_some_and(|m| {
                                    !m.intention.trim().is_empty()
                                        && !m.obstacle.trim().is_empty()
                                        && !m.reaction.trim().is_empty()
                                })
                            }),
                            "Add an intention, obstacle, and reaction to the selected scene first.",
                        ),
                    ] {
                        if ui
                            .add_enabled(ready && enabled, egui::Button::new(label))
                            .on_disabled_hover_text(if ready {
                                hint
                            } else {
                                "A downloaded model must be ready."
                            })
                            .clicked()
                        {
                            task = Some(action);
                        }
                    }
                });
                if let (Some(task), Some(model)) = (task, ready_model) {
                    brief.error = None;
                    let settings = GenerationSettings {
                        cache_dir: &self.cache_dir,
                        model,
                        second_pass: self.second_pass,
                        format: WORKSTATION_FORMAT,
                    };
                    match start_generation(ui.ctx(), settings, app, brief, target, task) {
                        Ok(job) => {
                            self.job = Some(job);
                            started = true;
                        }
                        Err(error) => brief.error = Some(error),
                    }
                }

                if let Some(error) = &brief.error {
                    ui.colored_label(ui.visuals().error_fg_color, error);
                }
                show_brainstorm(ui, app, brief);
                if let Some(review) = &mut brief.outline
                    && let Some(scene) = review.show(ui, app)
                {
                    brief.outline = None;
                    brief.use_scene_plan = true;
                    brief.target = SceneTarget::Scene(scene);
                }
                let generation = self.job.as_ref().filter(|job| {
                    matches!(job.kind, JobKind::Generate { document, .. } if document == current)
                        && !job.discard_result
                });
                if let Some(job) = generation
                    && let JobKind::Generate {
                        task, second_pass, ..
                    } = job.kind
                    && task != WritingTask::Brainstorm
                    && task != WritingTask::Plan
                {
                    ui.separator();
                    let live = job.live();
                    let heading = ui.strong(if live.second {
                        "Second Pass"
                    } else if second_pass {
                        "First Pass"
                    } else if task == WritingTask::FromPlan {
                        "Writing scene from outline"
                    } else if task.paragraph_kind().is_some() {
                        "Revising paragraph"
                    } else if task == WritingTask::Revise {
                        "Revising scene body"
                    } else {
                        "Drafting new scene"
                    });
                    if started {
                        heading.scroll_to_me(Some(egui::Align::Min));
                    }
                    if !live.text.is_empty() {
                        egui::ScrollArea::vertical()
                            .id_salt((current, "live-script-draft", live.second))
                            .max_height(260.0)
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                ui.add(
                                    egui::Label::new(egui::RichText::new(live.text).monospace())
                                        .wrap()
                                        .selectable(true),
                                );
                            });
                    }
                } else if brief.draft.is_some() {
                    ui.separator();
                    let applied = show_result(ui, app, brief, generation.is_some());
                    if applied {
                        brief.draft = None;
                    }
                }
            });
    }

    fn show_model(&mut self, ui: &mut egui::Ui) {
        let Some(mut selected) = self.model else {
            ui.small(if self.total_ram.is_some() {
                "No writing models fit this system’s RAM."
            } else {
                "Couldn’t determine total system RAM."
            });
            return;
        };
        let size_label = |model: WritingModel| {
            format!(
                "{} · {:.2} GB",
                model.name(),
                model.file().bytes as f64 / 1e9
            )
        };
        ui.add_enabled_ui(self.job.is_none(), |ui| {
            egui::ComboBox::from_id_salt("ai-writing-model")
                .width((ui.available_width() - 12.0).max(0.0))
                .height(320.0)
                .selected_text(size_label(selected))
                .show_ui(ui, |ui| {
                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                    ui.strong("General creative writing");
                    for model in WritingModel::fitting_ram(self.total_ram) {
                        let label = format!("{}\n{}", size_label(model), model.description());
                        if ui.selectable_value(&mut selected, model, label).changed() {
                            self.download_error = None;
                        }
                    }
                });
        });
        self.model = Some(selected);
        ui.small(selected.description());
        if self.job.is_some() {
            return;
        }
        let file = selected.file();
        if file.is_cached(&self.cache_dir) {
            ui.small("Downloaded · Ready offline");
        } else if ui.button("Download model").clicked() {
            self.download_error = None;
            let cache_dir = self.cache_dir.clone();
            let received = Arc::new(AtomicU64::new(0));
            match Job::start(
                ui.ctx(),
                JobKind::Download {
                    received: received.clone(),
                    total: file.bytes,
                },
                move |cancelled, ctx, _| {
                    fs::create_dir_all(&cache_dir)
                        .map_err(|error| format!("Could not create the model cache. {error}"))?;
                    if !file.is_cached(&cache_dir) {
                        file.download(&cache_dir, &model_download::agent(), cancelled, &|bytes| {
                            received.store(bytes, Ordering::Relaxed);
                            ctx.request_repaint();
                        })
                        .map_err(|error| {
                            format!("Could not download the writing model. {error}")
                        })?;
                    }
                    Ok(JobOutput::Downloaded)
                },
            ) {
                Ok(job) => self.job = Some(job),
                Err(error) => self.download_error = Some(error),
            }
        }
    }

    fn show_job_status(&self, ui: &mut egui::Ui) {
        let Some(job) = &self.job else { return };
        if job.cancelled.load(Ordering::Relaxed) {
            ui.label("Stopping…");
            return;
        }
        match &job.kind {
            JobKind::Download { received, total } => {
                let fraction = received.load(Ordering::Relaxed) as f32 / *total as f32;
                ui.add(
                    egui::ProgressBar::new(fraction)
                        .text(format!("Downloading · {:.0}%", fraction * 100.0)),
                );
            }
            JobKind::Generate { second_pass, .. } | JobKind::Chat { second_pass, .. } => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    let (planning, second) = job
                        .live
                        .lock()
                        .map(|live| (live.planning, live.second))
                        .unwrap_or_default();
                    ui.label(if planning {
                        "Planning scene beats on this device…"
                    } else if second {
                        "Refining on this device…"
                    } else if *second_pass {
                        "Generating First Pass on this device…"
                    } else {
                        match job.kind {
                            JobKind::Generate {
                                task: WritingTask::Brainstorm,
                                ..
                            } => "Brainstorming on this device…",
                            JobKind::Generate {
                                task: WritingTask::Plan,
                                ..
                            } => "Outlining on this device…",
                            JobKind::Chat { .. } => "Replying on this device…",
                            _ => "Generating on this device…",
                        }
                    });
                });
            }
        }
        if ui.button("Cancel").clicked() {
            job.cancelled.store(true, Ordering::Relaxed);
        }
    }
}

fn show_brief(ui: &mut egui::Ui, brief: &mut Brief, app: &mut ScriptApp) {
    ui.label("Scene");
    let document = &app.session.document;
    let heading = |id| scene_heading(document, id).map(|p| p.text.trim());
    let target = brief.target.resolve(document, app.session.selected);
    let target_label = match (brief.target, target.and_then(heading)) {
        (SceneTarget::Cursor, Some(heading)) => format!("At cursor · {heading}"),
        (SceneTarget::Cursor, None) => "At cursor · End of screenplay".into(),
        (SceneTarget::End, _) => "End of screenplay".into(),
        (SceneTarget::Scene(_), Some(heading)) => heading.into(),
        (SceneTarget::Scene(_), None) => "Scene unavailable".into(),
    };
    egui::ComboBox::from_id_salt("scene")
        .width((ui.available_width() - 12.0).max(0.0))
        .selected_text(target_label)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut brief.target, SceneTarget::Cursor, "Scene at cursor");
            ui.selectable_value(&mut brief.target, SceneTarget::End, "End of screenplay");
            let numbers = document.scene_numbers();
            for p in document.paragraphs.iter().filter(|p| eligible_heading(p)) {
                let number = numbers.get(&p.id).map(String::as_str).unwrap_or_default();
                ui.selectable_value(
                    &mut brief.target,
                    SceneTarget::Scene(p.id),
                    format!("{number}  {}", p.text.trim()),
                );
            }
        });
    show_scene_context(ui, app, brief);
    let target = brief
        .target
        .resolve(&app.session.document, app.session.selected);
    if brief.direction_for(target).is_some() {
        ui.horizontal_wrapped(|ui| {
            ui.strong("Brainstorm direction");
            if ui.small_button("Clear").clicked() {
                brief.direction = None;
            }
        });
        if let Some(direction) = brief.direction_for(target) {
            ui.label(direction);
        }
    }
    ui.label("Writing instructions (optional)");
    ui.add(
        egui::TextEdit::multiline(&mut brief.instructions)
            .id(app.ai_workstation_instructions_id())
            .desired_width(f32::INFINITY)
            .desired_rows(3)
            .hint_text("What should happen or change? Add any details to keep."),
    );

    ui.add_space(6.0);
    ui.strong("Markdown context");
    for kind in NoteKind::ALL {
        ui.horizontal_wrapped(|ui| {
            ui.label(kind.label());
            if ui
                .small_button("Add files…")
                .on_hover_text(format!("Add {}", kind.label().to_lowercase()))
                .clicked()
                && let Some(paths) = rfd::FileDialog::new()
                    .set_title(kind.label())
                    .add_filter("Markdown", &["md", "markdown", "mdown", "mkd"])
                    .pick_files()
            {
                brief.error = None;
                let mut remaining = MAX_NOTES_BYTES
                    .saturating_sub(brief.notes.iter().map(|note| note.text.len()).sum());
                let mut errors = Vec::new();
                for path in paths {
                    if brief
                        .notes
                        .iter()
                        .any(|note| note.kind == kind && note.path == path)
                    {
                        continue;
                    }
                    match Note::read(kind, path, remaining) {
                        Ok(note) => {
                            remaining -= note.text.len();
                            brief.notes.push(note);
                        }
                        Err(error) => errors.push(error),
                    }
                }
                if !errors.is_empty() {
                    brief.error = Some(errors.join("\n"));
                }
            }
        });
        let mut remove = None;
        for (index, note) in brief
            .notes
            .iter()
            .enumerate()
            .filter(|(_, note)| note.kind == kind)
        {
            ui.horizontal(|ui| {
                if ui
                    .small_button("×")
                    .on_hover_text(format!("Remove {}", file_name(&note.path)))
                    .clicked()
                {
                    remove = Some(index);
                }
                ui.add(egui::Label::new(file_name(&note.path)).truncate())
                    .on_hover_text(note.path.display().to_string());
            });
        }
        if let Some(index) = remove {
            brief.notes.remove(index);
            brief.error = None;
        }
    }
}

fn show_scene_context(ui: &mut egui::Ui, app: &mut ScriptApp, brief: &mut Brief) {
    let document = &app.session.document;
    let target = brief.target.resolve(document, app.session.selected);
    let mut plan_beats = !brief.skip_beats;
    if ui.checkbox(&mut plan_beats, "Plan beats before drafting")
        .on_hover_text("For Draft new scene, sketch an opening move, reversal and ending first when space allows. Uses extra generation time. Leaves Scene Mapping unchanged.")
        .changed()
    {
        brief.skip_beats = !plan_beats;
    }
    ui.checkbox(&mut brief.short_scene, "Limit new scene to 8 beats")
        .on_hover_text("For Draft new scene, allow up to eight visual beats or speeches. Check the ending before inserting.");
    let mut continuity = !brief.selected_only;
    if ui.checkbox(&mut continuity, "Use screenplay continuity")
        .on_hover_text("Add nearby scenes and speech patterns from earlier dialogue when space allows. Turn off to use just your selection, references and brief.")
        .changed()
    {
        brief.selected_only = !continuity;
    }
    ui.checkbox(&mut brief.use_scene_plan, "Use scene plan")
        .on_hover_text("Include the target scene’s Index Card summary, Scene Mapping, and linked Beat Board notes when drafting or revising.");

    egui::ComboBox::from_id_salt("scene-references")
        .selected_text("Add scene reference…")
        .show_ui(ui, |ui| {
            let numbers = document.scene_numbers();
            let mut found = false;
            for scene in document.paragraphs.iter().filter(|p| {
                eligible_heading(p) && Some(p.id) != target && !brief.references.contains(&p.id)
            }) {
                found = true;
                let number = numbers
                    .get(&scene.id)
                    .map(String::as_str)
                    .unwrap_or_default();
                if ui
                    .selectable_label(false, format!("{number}  {}", scene.text.trim()))
                    .clicked()
                {
                    brief.references.push(scene.id);
                    ui.close();
                    break;
                }
            }
            if !found {
                ui.weak("No more scenes to add");
            }
        })
        .response
        .on_hover_text("Include a scene summary and a short Scruple excerpt.");

    if brief.references.is_empty() {
        return;
    }
    let numbers = document.scene_numbers();
    let mut jump = None;
    let mut remove = None;
    for &id in &brief.references {
        ui.push_id(id, |ui| {
            ui.horizontal_wrapped(|ui| {
                if ui
                    .small_button("×")
                    .on_hover_text("Remove reference")
                    .clicked()
                {
                    remove = Some(id);
                }
                if let Some(scene) = scene_heading(document, id) {
                    let number = numbers.get(&id).map(String::as_str).unwrap_or_default();
                    if ui
                        .link(format!("{number}  {}", scene.text.trim()))
                        .clicked()
                    {
                        jump = Some(id);
                    }
                    if target == Some(id) {
                        ui.weak("Target scene");
                    }
                } else {
                    ui.weak("Scene unavailable");
                }
            });
        });
    }
    if let Some(id) = remove {
        brief.references.retain(|reference| *reference != id);
    }
    if let Some(id) = jump {
        jump_to_reference(app, brief, id);
    }
}

fn jump_to_reference(app: &mut ScriptApp, brief: &mut Brief, id: Id) {
    if scene_heading(&app.session.document, id).is_some() {
        // Navigation moves the editor cursor. Keep the original writing target.
        if brief.target == SceneTarget::Cursor {
            brief.target = scene_at_cursor(&app.session.document, app.session.selected)
                .map_or(SceneTarget::End, SceneTarget::Scene);
        }
        app.select_nav(id);
    }
}

fn show_brainstorm(ui: &mut egui::Ui, app: &ScriptApp, brief: &mut Brief) {
    let Some(brainstorm) = &brief.brainstorm else {
        return;
    };
    ui.separator();
    ui.strong(format!("{} ideas", brainstorm.focus.label()));
    let scene = scene_heading(&app.session.document, brainstorm.scene);
    if let Some(heading) = scene {
        ui.small(heading.text.trim());
    } else {
        ui.weak("The scene for these ideas is unavailable.");
    }
    let mut choice = None;
    for (index, idea) in brainstorm.ideas.iter().enumerate() {
        ui.push_id(index, |ui| {
            ui.label(idea);
            let chosen = brief.direction_for(Some(brainstorm.scene)) == Some(idea.as_str());
            if ui
                .add_enabled(
                    scene.is_some() && !chosen,
                    egui::Button::new(if chosen { "Idea selected" } else { "Use idea" }).small(),
                )
                .on_hover_text(
                    "Use this direction the next time you draft or revise from this scene.",
                )
                .clicked()
            {
                choice = Some(index);
            }
        });
    }
    if let Some(index) = choice {
        brief.use_idea(index);
    }
}

struct GenerationSettings<'a> {
    cache_dir: &'a Path,
    model: WritingModel,
    second_pass: bool,
    format: SceneDraftFormat,
}

fn start_generation(
    ctx: &egui::Context,
    settings: GenerationSettings<'_>,
    app: &ScriptApp,
    brief: &Brief,
    id: Option<Id>,
    task: WritingTask,
) -> Result<Job, String> {
    let document = &app.session.document;
    let snapshot = id
        .map(|id| {
            SceneSnapshot::capture(document, id)
                .ok_or("The target scene is unavailable.")
                .map(|snapshot| (id, snapshot))
        })
        .transpose()?;
    if task != WritingTask::Draft && snapshot.is_none() {
        return Err("Choose a target scene.".into());
    }
    if task == WritingTask::FromPlan
        && id.is_none_or(|id| {
            document.scene_mappings.get(&id).is_none_or(|m| {
                m.intention.trim().is_empty()
                    || m.obstacle.trim().is_empty()
                    || m.reaction.trim().is_empty()
            })
        })
    {
        return Err("Add an intention, obstacle, and reaction to the selected scene first.".into());
    }
    let paragraph = task.paragraph_kind().map(|_| app.session.selected);
    if paragraph.is_some()
        && WritingTask::at_cursor(document, app.session.selected, id) != Some(task)
    {
        return Err("Select Action or Dialogue in the target scene.".into());
    }
    let format = settings.format;
    let prompt = compose_prompt(
        document,
        brief,
        snapshot.as_ref().map(|(id, scene)| (*id, scene)),
        task,
        format,
        paragraph,
    );
    if prompt.required.len() > worker::MAX_PROMPT_BYTES {
        return Err(
            "The writing prompt is too large. Remove references or shorten the notes, instructions, or target scene."
                .into(),
        );
    }
    let target = snapshot.map(|(id, scene)| DraftTarget {
        id,
        heading: scene.heading,
        fingerprint: scene.fingerprint,
        paragraph,
    });
    let cache_dir = settings.cache_dir.to_path_buf();
    let model = settings.model;
    let original = id.and_then(|id| document.scene_mappings.get(&id).cloned());
    let focus = brief.focus;
    let second_pass = settings.second_pass && task != WritingTask::Brainstorm;
    Job::start(
        ctx,
        JobKind::Generate {
            document: app.active_document,
            task,
            second_pass,
        },
        move |cancelled, _, publish| {
            let passes = worker::generate(
                &cache_dir,
                model,
                worker::Request::Compose {
                    prompt,
                    task,
                    format,
                },
                second_pass,
                cancelled,
                publish,
            )?;
            if task == WritingTask::Plan {
                let target = target.ok_or("Choose a scene to outline.")?;
                let first = outline::Outline::parse(passes.first)?;
                let (second, error) = match passes.second {
                    Some(Ok(result)) => match outline::Outline::parse(result) {
                        Ok(outline) => (Some(outline), None),
                        Err(error) => (None, Some(format!("Second Pass failed. {error}"))),
                    },
                    Some(Err(error)) => (None, Some(format!("Second Pass failed. {error}"))),
                    None => (None, None),
                };
                return Ok(JobOutput::Planned(Box::new(Planned {
                    target,
                    original,
                    passes: Passes {
                        first,
                        second,
                        show_second: false,
                    },
                    error,
                })));
            }
            if task == WritingTask::Brainstorm {
                let scene = target.as_ref().ok_or("Choose a scene to brainstorm.")?.id;
                let mut brainstorm = Brainstorm::from_result(scene, passes.first)?;
                brainstorm.focus = focus;
                return Ok(JobOutput::Brainstormed(brainstorm));
            }
            Ok(JobOutput::Drafted {
                target,
                revise: paragraph.is_some()
                    || matches!(task, WritingTask::Revise | WritingTask::FromPlan),
                format,
                passes,
            })
        },
    )
}

// Use relative indents in the narrow workstation panel. Reading the draft
// never round-trips it through a different screenplay format.
fn show_screenplay(ui: &mut egui::Ui, paragraphs: &[Paragraph]) {
    let width = ui.available_width();
    ui.spacing_mut().item_spacing.y = 1.0;
    for (index, paragraph) in paragraphs.iter().enumerate() {
        let kind = paragraph.kind;
        if index > 0 && !matches!(kind, Element::Dialogue | Element::Parenthetical) {
            ui.add_space(9.0);
        }
        let (inset, measure) = match kind {
            Element::Character => (0.31, 0.69),
            Element::Parenthetical => (0.22, 0.6),
            Element::Dialogue => (0.12, 0.76),
            Element::Transition => (0.55, 0.45),
            _ => (0.0, 1.0),
        };
        let mut text = egui::RichText::new(&paragraph.text).monospace();
        if matches!(
            kind,
            Element::SceneHeading | Element::Character | Element::Shot
        ) {
            text = text.strong();
        }
        if kind == Element::Parenthetical {
            text = text.italics();
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space(width * inset);
            ui.allocate_ui_with_layout(
                egui::vec2(width * measure, 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| ui.add(egui::Label::new(text).wrap().selectable(true)),
            );
        });
    }
}

fn show_result(
    ui: &mut egui::Ui,
    app: &mut ScriptApp,
    brief: &mut Brief,
    generating: bool,
) -> bool {
    let Some(passes) = &mut brief.draft else {
        return false;
    };
    passes.show_selector(ui);
    let second = passes.show_second;
    let draft = passes
        .second
        .as_mut()
        .filter(|_| second)
        .unwrap_or(&mut passes.first);
    let paragraph = draft.target.as_ref().and_then(|target| target.paragraph);
    ui.strong(if paragraph.is_some() {
        "Review revised paragraph"
    } else if draft.revise {
        "Review revised scene body"
    } else {
        "Review new scene"
    });
    if let Some(target) = &draft.target {
        ui.small(format!(
            "{} {}",
            if draft.revise { "For" } else { "After" },
            target.heading
        ));
    } else {
        ui.small("At the end of the screenplay");
    }
    if let Some(original) = paragraph.and_then(|id| app.session.document.paragraph(id)) {
        ui.weak(format!("Original {}", original.kind.label()));
        ui.add(egui::Label::new(&original.text).wrap().selectable(true));
        ui.weak("Revision");
    }
    if draft.result.reached_limit {
        ui.label("The model reached its output limit. Check the ending before applying.");
    }
    ui.horizontal_wrapped(|ui| {
        ui.add_enabled_ui(draft.preview.is_ok(), |ui| {
            ui.selectable_value(&mut draft.edit_source, false, "Screenplay");
        });
        ui.selectable_value(&mut draft.edit_source, true, "Edit Scruple");
        if let Ok(paragraphs) = &draft.preview {
            let count: usize = paragraphs
                .iter()
                .map(|p| p.text.split_whitespace().count())
                .sum();
            ui.weak(format!("{count} words"));
        }
    });
    egui::ScrollArea::vertical()
        .id_salt((
            app.active_document,
            "script-draft",
            second,
            draft.edit_source,
        ))
        .max_height(300.0)
        .show(ui, |ui| {
            if !draft.edit_source
                && let Ok(paragraphs) = &draft.preview
            {
                show_screenplay(ui, paragraphs);
                return;
            }
            let response = ui.add(
                egui::TextEdit::multiline(&mut draft.result.text)
                    .id(if second {
                        app.ai_workstation_second_result_id()
                    } else {
                        app.ai_workstation_result_id()
                    })
                    .font(egui::TextStyle::Monospace)
                    .desired_width(ui.available_width())
                    .desired_rows(8),
            );
            if response.changed() {
                draft.validate_source();
            }
        });
    if let Err(error) = &draft.preview {
        ui.label(error);
    }
    let edit = draft.edit(&app.session.document);
    if let Err(error) = &edit {
        ui.label(*error);
    }
    ui.horizontal_wrapped(|ui| {
        let apply = ui.add_enabled(
            !generating && edit.is_ok() && draft.preview.is_ok(),
            egui::Button::new(if paragraph.is_some() {
                "Replace paragraph"
            } else if draft.revise {
                "Replace scene body"
            } else {
                "Insert scene"
            }),
        );
        if ui.button("Copy Scruple").clicked() {
            ui.ctx().copy_text(draft.result.text.clone());
        }
        if apply.clicked()
            && let Ok(edit) = edit
        {
            match app.apply_scene_draft(edit, draft.result.text.clone()) {
                Ok(()) => {
                    brief.error = None;
                    return true;
                }
                Err(error) => {
                    brief.error = Some(error);
                    ui.ctx().request_repaint();
                }
            }
        }
        false
    })
    .inner
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use scrupulous_studio_doc::{Beat, Color, Element, SceneMapping};
    use scrupulous_studio_engine::{Command, Session};
    use scrupulous_studio_ui::{MenuAction, MenuToggle, View};

    pub(super) fn scruple_source(records: &[(&str, &str)]) -> String {
        let records = records
            .iter()
            .map(|(kind, text)| serde_json::json!({ "kind": kind, "text": text }).to_string())
            .collect::<Vec<_>>()
            .join("\n");
        format!("{}\n{records}", scrupulous_switcher::scruple::HEADER)
    }

    fn screenplay() -> ScriptApp {
        let document = scrupulous_switcher::fountain::read(
            "INT. STATION - NIGHT\n\nMara reads the empty timetable.\n\nEXT. PLATFORM - NIGHT\n\nA light goes out.",
        )
        .unwrap();
        let mut app = ScriptApp::new(Session::new(document).unwrap());
        app.ai_workstation_available = true;
        app.view = View::Writing;
        app
    }

    #[test]
    fn chat_inserts_editable_text_and_formatted_scenes_as_undoable_edits() {
        let mut app = screenplay();
        let original = app.session.document.paragraphs.clone();
        app.select(original[0].id);
        let message = "## Character notes\n\nKeep the **café** open.";
        app.insert_ai_chat_message(message).unwrap();
        let paragraphs = &app.session.document.paragraphs;
        assert_eq!(paragraphs[1].kind, Element::General);
        assert_eq!(paragraphs[1].text, message);
        assert_eq!(paragraphs[2..], original[1..]);
        assert!(app.session.undo());

        let scene = "```fountain\nINT. TICKET OFFICE - NIGHT\n\nMara locks the window.\n\nMARA\nLast train.\n```";
        app.insert_ai_chat_message(scene).unwrap();
        let paragraphs = &app.session.document.paragraphs;
        assert_eq!(paragraphs[0..2], original[0..2]);
        assert_eq!(paragraphs[2].kind, Element::SceneHeading);
        assert_eq!(paragraphs[2].text, "INT. TICKET OFFICE - NIGHT");
        assert_eq!(paragraphs[4].kind, Element::Character);
        assert_eq!(paragraphs[5].kind, Element::Dialogue);
        assert_eq!(paragraphs[6..], original[2..]);
        assert!(app.session.undo());
        assert_eq!(app.session.document.paragraphs, original);

        app.select(original[0].id);
        let scene = format!(
            "```scruple\n{}\n```",
            scruple_source(&[
                ("SceneHeading", "INT. TICKET OFFICE - NIGHT"),
                ("Character", "MARA"),
                ("Dialogue", "Last train: now.  "),
            ])
        );
        app.insert_ai_chat_message(&scene).unwrap();
        let paragraphs = &app.session.document.paragraphs;
        assert_eq!(paragraphs[2].kind, Element::SceneHeading);
        assert_eq!(paragraphs[4].kind, Element::Dialogue);
        assert_eq!(paragraphs[4].text, "Last train: now.  ");
        assert!(app.session.undo());
        assert_eq!(app.session.document.paragraphs, original);
    }

    #[test]
    fn chat_recovers_headerless_speech_as_an_undoable_scene() {
        let mut app = screenplay();
        let original = app.session.document.paragraphs.clone();
        app.select(original[0].id);
        let message = r#"[{"slugline":"int. booth - night"},
            {"speaker":"Mara","dialogue":"(quietly) Last train."}]"#;
        app.insert_ai_chat_message(message).unwrap();
        let inserted = &app.session.document.paragraphs[2..6];
        assert_eq!(inserted[0].text, "INT. BOOTH - NIGHT");
        assert_eq!(inserted[1].kind, Element::Character);
        assert_eq!(inserted[1].text, "MARA");
        assert_eq!(inserted[2].kind, Element::Parenthetical);
        assert_eq!(inserted[3].kind, Element::Dialogue);
        assert_eq!(inserted[3].text, "Last train.");
        assert!(app.session.undo());
        assert_eq!(app.session.document.paragraphs, original);
    }

    #[test]
    fn compose_can_review_and_insert_scruple_with_repeated_continuous_headings() {
        let mut app = screenplay();
        let original = app.session.document.paragraphs.clone();
        let source = scruple_source(&[
            ("SceneHeading", "INT. APARTMENT - NIGHT"),
            ("Action", "MARA, 24, sets down a matchbox."),
            ("Character", "MARA"),
            ("Parenthetical", "(without looking up)"),
            ("Dialogue", "Put it down."),
            ("SceneHeading", "INT. APARTMENT - CONTINUOUS"),
            ("Action", "The box lands on the bills."),
            ("Character", "LEON, 32"),
            ("Parenthetical", "(from the doorway)"),
            ("Dialogue", "We’ve got three hours."),
            ("SceneHeading", "INT. APARTMENT - CONTINUOUS"),
            ("Action", "Mara takes the box."),
            ("Character", "MARA"),
            ("Parenthetical", "(quietly)"),
            ("Dialogue", "I know."),
            ("SceneHeading", "INT. APARTMENT - CONTINUOUS"),
            ("Action", "Leon closes the door."),
            ("Character", "LEON"),
            ("Dialogue", "Show me."),
        ]);
        let draft = Draft::new_as(
            &app.session.document,
            None,
            false,
            SceneDraftFormat::Scruple,
            GeneratedText {
                text: source,
                reached_limit: false,
            },
        );
        assert!(draft.preview.is_ok());
        let edit = draft.edit(&app.session.document).unwrap();
        app.apply_scene_draft(edit, draft.result.text).unwrap();
        let added = &app.session.document.paragraphs[original.len()..];
        let headings: Vec<_> = added
            .iter()
            .filter(|p| p.kind == Element::SceneHeading)
            .collect();
        assert_eq!(headings.len(), 1);
        assert_eq!(headings[0].text, "INT. APARTMENT - NIGHT");
        let lines: Vec<_> = added
            .iter()
            .filter(|p| p.kind == Element::Dialogue)
            .map(|p| p.text.as_str())
            .collect();
        assert_eq!(
            lines,
            [
                "Put it down.",
                "We’ve got three hours.",
                "I know.",
                "Show me."
            ]
        );
        assert!(
            added
                .iter()
                .any(|p| p.kind == Element::Action && p.text == "LEON, 32.")
        );
        assert!(
            added
                .iter()
                .any(|p| p.kind == Element::Action && p.text == "from the doorway")
        );
        assert!(app.session.undo());
        assert_eq!(app.session.document.paragraphs, original);
    }

    #[test]
    fn workstation_renders_in_desktop_writing_view() {
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        let mut app = screenplay();
        let action = MenuAction::Toggle(MenuToggle::AiWorkstation);
        let temp = tempfile::tempdir().unwrap();
        let mut workstation = AiWorkstation::new(temp.path().into());

        app.run_menu_action(action, &ctx);
        let mut shown = false;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.ui_with_ai_workstation(ui, |app, ui| {
                shown = true;
                workstation.show(app, ui);
            });
        });
        output.textures_delta.clear();
        assert!(shown);
        assert!(app.menu_action_state(action, &ctx).checked);

        workstation.mode = Mode::Chat;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.ui_with_ai_workstation(ui, |app, ui| workstation.show(app, ui));
        });
        output.textures_delta.clear();
        assert!(
            workstation
                .conversations
                .contains_key(&ChatTarget::Screenplay(app.active_document))
        );
        assert!(workstation.briefs.contains_key(&app.active_document));

        app.view = View::Home;
        shown = false;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            app.ui_with_ai_workstation(ui, |_, _| shown = true);
        });
        output.textures_delta.clear();
        assert!(!shown);
        assert!(!app.menu_action_state(action, &ctx).enabled);
    }

    #[test]
    fn compose_shows_live_revision_and_then_offers_both_passes() {
        let ctx = egui::Context::default();
        let mut app = screenplay();
        let cache = tempfile::tempdir().unwrap();
        let mut workstation = AiWorkstation::with_total_ram(cache.path().into(), Some(16 << 30));
        workstation.poll(&app);
        let document = app.active_document;
        let (sender, result) = mpsc::sync_channel(1);
        workstation.job = Some(Job {
            kind: JobKind::Generate {
                document,
                task: WritingTask::Revise,
                second_pass: true,
            },
            cancelled: Arc::new(AtomicBool::new(false)),
            discard_result: false,
            live: Arc::new(Mutex::new(LiveWriting {
                planning: false,
                text: "Mara puts her ear to the".into(),
                second: true,
            })),
            result,
        });

        let frame = |workstation: &mut AiWorkstation, app: &mut ScriptApp| {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| workstation.show(app, ui));
            output.textures_delta.clear();
            output
        };
        let has_text = |output: &egui::FullOutput, label: &str| {
            output.shapes.iter().any(|shape| {
                matches!(&shape.shape, egui::Shape::Text(text) if text.galley.text() == label)
            })
        };
        let live = frame(&mut workstation, &mut app);
        assert!(has_text(&live, "Mara puts her ear to the"));

        let id = app.session.document.paragraphs[0].id;
        let scene = SceneSnapshot::capture(&app.session.document, id).unwrap();
        sender
            .send(Ok(JobOutput::Drafted {
                target: Some(DraftTarget {
                    id,
                    heading: scene.heading,
                    fingerprint: scene.fingerprint,
                    paragraph: None,
                }),
                revise: true,
                format: WORKSTATION_FORMAT,
                passes: GeneratedPasses {
                    first: GeneratedText {
                        text: "Mara hears a train.".into(),
                        reached_limit: false,
                    },
                    second: Some(Ok(GeneratedText {
                        text: "Mara puts her ear to the rail.".into(),
                        reached_limit: false,
                    })),
                },
            }))
            .unwrap();
        workstation.poll(&app);
        let reviewed = frame(&mut workstation, &mut app);
        assert!(has_text(&reviewed, "First Pass"));
        assert!(has_text(&reviewed, "Mara hears a train."));

        let passes = workstation
            .briefs
            .get_mut(&document)
            .unwrap()
            .draft
            .as_mut()
            .unwrap();
        passes.show_second = true;
        let reviewed = frame(&mut workstation, &mut app);
        assert!(has_text(&reviewed, "Mara puts her ear to the rail."));
        assert!(!has_text(&reviewed, "Mara hears a train."));
    }

    #[test]
    fn collapsing_the_model_section_keeps_tabs_and_cancel_available() {
        let ctx = egui::Context::default();
        let mut app = screenplay();
        let cache = tempfile::tempdir().unwrap();
        let mut workstation = AiWorkstation::with_total_ram(cache.path().into(), Some(16 << 30));
        let cancelled = Arc::new(AtomicBool::new(false));
        let (_sender, result) = mpsc::sync_channel(1);
        workstation.job = Some(Job {
            kind: JobKind::Chat {
                target: ChatTarget::General,
                second_pass: false,
            },
            cancelled: cancelled.clone(),
            discard_result: false,
            live: Arc::new(Mutex::new(LiveWriting::default())),
            result,
        });

        let mut time = 0.0;
        let mut frame = |events| {
            time += 0.25;
            let mut output = ctx.run_ui(
                egui::RawInput {
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    workstation.show(&mut app, ui);
                },
            );
            output.textures_delta.clear();
            output
        };
        let locate = |output: &egui::FullOutput, label: &str| {
            output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::Shape::Text(text) if text.galley.text() == label => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
        };
        let click = |pos, pressed| {
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ]
        };

        let expanded = frame(vec![]);
        assert!(locate(&expanded, "Open Models Folder...").is_some());
        let header = locate(&expanded, "Local writing model").unwrap();
        frame(click(header, true));
        frame(click(header, false));
        let collapsed = frame(vec![]);
        assert!(locate(&collapsed, "Open Models Folder...").is_none());
        assert!(locate(&collapsed, "Compose").is_some());
        assert!(locate(&collapsed, "Chat").is_some());
        let cancel = locate(&collapsed, "Cancel").unwrap();
        frame(click(cancel, true));
        frame(click(cancel, false));
        assert!(cancelled.load(Ordering::Relaxed));
    }

    #[test]
    fn workstation_filters_models_and_selects_one_that_fits_total_ram() {
        const GIB: u64 = 1024 * 1024 * 1024;
        let cache = tempfile::tempdir().unwrap();
        for (ram, expected) in [
            (None, None),
            (Some(2 * GIB), None),
            (Some(4 * GIB), None),
            (Some(5 * GIB), None),
            (Some(8 * GIB), Some(WritingModel::HuihuiQwenOpus)),
        ] {
            let workstation = AiWorkstation::with_total_ram(cache.path().into(), ram);
            assert_eq!(workstation.model, expected);
        }
        assert!(WritingModel::fitting_ram(Some(5 * GIB)).eq([]));
        assert!(WritingModel::fitting_ram(Some(8 * GIB)).eq([WritingModel::HuihuiQwenOpus]));
        assert!(WritingModel::fitting_ram(Some(16 * GIB)).eq([WritingModel::HuihuiQwenOpus]));
        assert!(WritingModel::fitting_ram(Some(24 * GIB)).eq(WritingModel::ALL));
    }

    #[test]
    fn draft_prompt_handles_an_empty_brief_and_a_one_line_premise() {
        let document = Document::default();
        let mut brief = Brief::default();
        let empty = writing_prompt(&document, &brief, None, WritingTask::Draft);
        let role = context::writing_role(WritingTask::Draft);
        assert!(role.contains("If no premise is provided, invent one"));
        assert!(role.contains("Invent missing names, a setting"));
        assert!(role.contains("without asking for more information"));
        assert!(role.contains("The writer's brief comes first."));
        assert!(role.contains("Direct speech or silence can work too."));
        assert!(!empty.contains("Untitled Screenplay"));
        assert!(!empty.contains("WRITING INSTRUCTIONS"));

        brief.instructions = "a girl eating an apple with her friend".into();
        let sparse = writing_prompt(&document, &brief, None, WritingTask::Draft);
        assert!(sparse.contains("WRITING INSTRUCTIONS\na girl eating an apple with her friend"));
        for prompt in [empty, sparse] {
            assert!(
                prompt.contains("After the JSON header, write exactly one SceneHeading record")
            );
            assert!(!prompt.contains("PRECEDING SCENE PLAN"));
        }
    }

    #[test]
    fn automatic_continuity_uses_prior_voices_and_respects_both_scene_boundaries() {
        let mut doc = scrupulous_switcher::scruple::read(&scruple_source(&[
            ("SceneHeading", "EXT. GARAGE - MORNING"),
            ("Character", "INEZ (V.O.)"),
            ("Dialogue", "There's a fee for that. Payable in pie."),
            ("Character", "CAL"),
            ("Parenthetical", "(counting)"),
            ("Dialogue", "Two slices. That's my ceiling."),
            ("Character", "ANN"),
            ("Dialogue", "Nobody asked for a witness."),
            ("SceneHeading", "INT. HALL - DAY"),
            ("Character", "CAL"),
            ("Dialogue", "Omitted scene dialogue."),
            ("SceneHeading", "INT. BREAK ROOM - NIGHT"),
            (
                "Action",
                "Inez folds a pink slip into a paper crane. Cal catches her at it.",
            ),
            ("SceneHeading", "EXT. BUS STOP - NIGHT"),
            ("Action", "Cal slips the paper crane into his coat pocket."),
            ("Character", "INEZ"),
            ("Dialogue", "The last bus is always early."),
        ]))
        .unwrap();
        doc.paragraphs[8].omitted = true;
        let id = doc.paragraphs[11].id;
        let scene = SceneSnapshot::capture(&doc, id).unwrap();
        let mut brief = Brief {
            instructions: "Inez tries to get Cal to cover her last shift. Dry humor, under half a page. Joanna never appears.".into(),
            ..Default::default()
        };
        let draft = writing_prompt(&doc, &brief, Some((id, &scene)), WritingTask::Draft);
        assert!(draft.contains("INEZ — short conversational lines, ends on a shorter phrase"));
        assert!(draft.contains("CAL — clipped replies, starts short and elaborates"));
        assert!(!draft.contains("ANN —"));
        assert!(!draft.contains("Payable in pie"));
        assert!(!draft.contains("Two slices"));
        assert!(!draft.contains("The last bus"));
        assert!(!draft.contains("Nobody asked"));
        assert!(!draft.contains("Omitted scene"));
        assert!(draft.contains("Cal slips the paper crane"));
        assert!(draft.contains("Inez folds"));
        assert!(draft.find("EARLIER DIALOGUE").unwrap() < draft.find(&brief.instructions).unwrap());
        let revision = writing_prompt(&doc, &brief, Some((id, &scene)), WritingTask::Revise);
        assert!(!revision.contains("The last bus"));
        brief.selected_only = true;
        let focused = writing_prompt(&doc, &brief, Some((id, &scene)), WritingTask::Draft);
        assert!(focused.contains("Inez folds"));
        assert!(focused.contains(&brief.instructions));
        assert!(!focused.contains("EARLIER DIALOGUE"));
        assert!(!focused.contains("Cal slips the paper crane"));
    }

    #[test]
    fn appending_uses_the_last_visible_ending_without_retargeting_the_edit() {
        let mut app = screenplay();
        let doc = &mut app.session.document;
        doc.paragraphs[2].omitted = true;
        let mut brief = Brief {
            target: SceneTarget::End,
            ..Default::default()
        };
        assert_eq!(brief.target.resolve(doc, doc.paragraphs[0].id), None);
        let prompt = writing_prompt(doc, &brief, None, WritingTask::Draft);
        assert!(prompt.contains("Mara reads the empty timetable."));
        assert!(!prompt.contains("A light goes out."));
        brief.selected_only = true;
        assert!(!writing_prompt(doc, &brief, None, WritingTask::Draft).contains("Mara reads"));
    }

    #[test]
    fn excerpt_cuts_keep_spoken_lines_attributed() {
        let doc = scrupulous_switcher::scruple::read(&scruple_source(&[
            ("SceneHeading", "EXT. STATION - DAY"),
            ("Action", "A bell rings."),
            ("Character", "MARA"),
            ("Parenthetical", "(under her breath)"),
            ("Dialogue", "There goes my train."),
        ]))
        .unwrap();
        let scene = SceneSnapshot::capture(&doc, 1).unwrap();
        let (start, _) =
            context::format_scene_body(&scene, WORKSTATION_FORMAT, context::Excerpt::Start(20));
        let (tail, _) =
            context::format_scene_body(&scene, WORKSTATION_FORMAT, context::Excerpt::Tail(22));
        assert_eq!(start.trim(), scruple_source(&[("Action", "A bell rings.")]));
        assert_eq!(
            tail.trim(),
            scruple_source(&[("Character", "MARA"), ("Dialogue", "There goes my train.")])
        );
    }

    #[test]
    fn screenplay_preview_tracks_source_edits_and_indents_speech() {
        let source = scruple_source(&[
            ("SceneHeading", "EXT. STATION - DAY"),
            ("Action", "A bell rings."),
            ("Character", "MARA"),
            ("Dialogue", "My train."),
        ]);
        let mut draft = Draft::new(
            None,
            false,
            GeneratedText {
                text: source.clone(),
                reached_limit: false,
            },
        );
        assert!(!draft.edit_source && draft.complete());
        let ctx = egui::Context::default();
        let mut frame = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_max_width(270.0);
            show_screenplay(ui, draft.preview.as_ref().unwrap());
        });
        frame.textures_delta.clear();
        let x = |line: &str| {
            frame
                .shapes
                .iter()
                .find_map(|shape| match &shape.shape {
                    egui::Shape::Text(text) if text.galley.text() == line => Some(text.pos.x),
                    _ => None,
                })
                .unwrap()
        };
        assert!(x("A bell rings.") < x("My train."));
        assert!(x("My train.") < x("MARA"));
        assert_eq!(draft.result.text, source);
        draft.result.text = "broken".into();
        draft.validate_source();
        assert!(draft.preview.is_err());
        draft.result.text = source.replace("My train.", "Our train.");
        draft.validate_source();
        assert_eq!(draft.preview.unwrap()[3].text, "Our train.");
    }

    #[test]
    fn draft_uses_a_short_excerpt_from_the_end_of_the_preceding_scene() {
        let long_action = "雪".repeat(800);
        let document = scrupulous_switcher::scruple::read(&scruple_source(&[
            ("SceneHeading", "EXT. STATION - NIGHT"),
            ("Action", "Mara waits."),
            ("Action", &long_action),
            ("Action", "A train horn sounds."),
        ]))
        .unwrap();
        let scene = SceneSnapshot::capture(&document, 1).unwrap();
        let prompt = writing_prompt(
            &document,
            &Brief::default(),
            Some((1, &scene)),
            WritingTask::Draft,
        );
        let train_record = serde_json::json!({
            "kind": "Action",
            "text": "A train horn sounds."
        });
        assert!(prompt.contains(&format!(
            "END OF PRECEDING SCENE (SCRUPLE)\n{}\n{train_record}",
            scrupulous_switcher::scruple::HEADER
        )));
        assert!(!prompt.contains("Mara waits."));
        assert!(!prompt.contains('雪'));
    }

    #[test]
    fn scruple_prompts_use_native_paragraph_types() {
        let document = scrupulous_switcher::scruple::read(concat!(
            "{\"format\":\"Scruple\",\"version\":1}\n",
            "{\"kind\":\"SceneHeading\",\"text\":\"INT. STATION - NIGHT\",\"scene_number\":\"41\"}\n",
            "{\"kind\":\"General\",\"text\":\"A sign reads \\\"CLOSED.\\\"\"}\n",
            "{\"kind\":\"Character\",\"text\":\"MARA\"}\n",
            "{\"kind\":\"Dialogue\",\"text\":\"Still here?\"}"
        ))
        .unwrap();
        let scene = SceneSnapshot::capture(&document, 1).unwrap();
        let prompt = writing_prompt_as(
            &document,
            &Brief::default(),
            Some((1, &scene)),
            WritingTask::Revise,
            SceneDraftFormat::Scruple,
        );
        assert!(prompt.contains(
            "FIXED SCENE HEADING\n{\"kind\":\"SceneHeading\",\"text\":\"INT. STATION - NIGHT\",\"scene_number\":\"41\"}"
        ));
        assert!(prompt.contains(
            "ORIGINAL SCENE BODY (SCRUPLE)\n{\"format\":\"Scruple\",\"version\":1}\n{\"kind\":\"General\",\"text\":\"A sign reads \\\"CLOSED.\\\"\"}"
        ));
    }

    #[test]
    fn screenplay_examples_validate_for_the_requested_edit() {
        for (role, complete) in [
            (context::writing_role(WritingTask::Draft), true),
            (context::writing_role(WritingTask::Revise), false),
            (context::writing_role(WritingTask::FromPlan), false),
            (chat::chat_role(WORKSTATION_FORMAT), true),
        ] {
            assert_eq!(role.matches("<example>").count(), 1);
            let (_, example) = role.split_once("<example>\n").unwrap();
            let (example, _) = example.split_once("\n</example>").unwrap();
            assert_eq!(
                example.lines().next(),
                Some(scrupulous_switcher::scruple::HEADER)
            );
            scene_draft::validate_as(example, complete, WORKSTATION_FORMAT).unwrap();
            let document = scrupulous_switcher::scruple::read(example).unwrap();
            let body = &document.paragraphs[usize::from(complete)..];
            let exchange = [Element::Action, Element::Character, Element::Dialogue];
            assert!(
                body.iter()
                    .map(|p| p.kind)
                    .eq(exchange.into_iter().chain(exchange))
            );
            assert_ne!(body[1].text, body[4].text);
            for invalid in ["Section", "PageBreak", "Synopsis", "omitted"] {
                assert!(!role.contains(invalid));
            }
        }
    }

    #[test]
    fn outline_template_parses_and_planning_omits_screenplay_examples() {
        let plan = context::writing_role(WritingTask::Plan);
        let template = &plan[plan.find('{').unwrap()..];
        outline::Outline::parse(GeneratedText {
            text: template.into(),
            reached_limit: false,
        })
        .unwrap();
        for role in [plan, context::writing_role(WritingTask::Brainstorm)] {
            assert!(!role.contains("<example>"));
            assert!(!role.contains(scrupulous_switcher::scruple::HEADER));
        }
    }

    #[test]
    fn second_pass_repeats_the_task_output_contract() {
        let app = screenplay();
        let doc = &app.session.document;
        let id = doc.paragraphs[0].id;
        let scene = SceneSnapshot::capture(doc, id).unwrap();
        for (task, scope) in [
            (WritingTask::Draft, "exactly one SceneHeading"),
            (WritingTask::Revise, "Omit all scene headings"),
            (WritingTask::FromPlan, "Omit all scene headings"),
            (WritingTask::Plan, "outline JSON object"),
        ] {
            let first = writing_prompt(doc, &Brief::default(), Some((id, &scene)), task);
            let last = first.lines().last().unwrap();
            assert!(last.contains(scope));
            let second = context::refinement_prompt(task, WORKSTATION_FORMAT);
            assert!(second.ends_with(last));
        }
    }

    #[test]
    fn planning_keeps_the_target_close_to_the_request_and_skips_duplicate_excerpts() {
        let app = screenplay();
        let doc = &app.session.document;
        for (target, neighbor) in [(0, 2), (2, 0)] {
            let id = doc.paragraphs[target].id;
            let scene = SceneSnapshot::capture(doc, id).unwrap();
            let brief = Brief {
                references: vec![doc.paragraphs[neighbor].id],
                instructions: "Keep the ending.".into(),
                ..Default::default()
            };
            let text = &doc.paragraphs[neighbor + 1].text;
            for task in [WritingTask::Plan, WritingTask::FromPlan] {
                let prompt = writing_prompt(doc, &brief, Some((id, &scene)), task);
                assert_eq!(prompt.matches(text).count(), 1);
                let target_at = prompt.find(&doc.paragraphs[target + 1].text).unwrap();
                assert!(prompt.find(text).unwrap() < target_at);
                assert!(target_at < prompt.find(&brief.instructions).unwrap());
            }
        }
    }

    #[test]
    fn planning_includes_the_previous_ending_only_when_missing_from_the_reference() {
        for length in [800, 1500] {
            let doc = scrupulous_switcher::scruple::read(&scruple_source(&[
                ("SceneHeading", "INT. STATION - NIGHT"),
                ("Action", &"x".repeat(length)),
                ("Action", "Mara pockets the key."),
                ("SceneHeading", "EXT. PLATFORM - NIGHT"),
            ]))
            .unwrap();
            let id = doc.paragraphs[3].id;
            let scene = SceneSnapshot::capture(&doc, id).unwrap();
            let brief = Brief {
                references: vec![doc.paragraphs[0].id],
                ..Default::default()
            };
            let prompt = writing_prompt(&doc, &brief, Some((id, &scene)), WritingTask::Plan);
            assert_eq!(prompt.matches("Mara pockets the key.").count(), 1);
            assert_eq!(prompt.contains("[Excerpt shortened]"), length == 1500);
        }
    }

    #[test]
    fn markdown_and_target_scene_are_included_in_the_revision_prompt() {
        let role = context::writing_role(WritingTask::Revise);
        assert!(role.contains("Copy unaffected passages verbatim."));
        assert!(role.contains("Output only Scruple v1 JSON Lines."));
        let dir = tempfile::tempdir().unwrap();
        let mut brief = Brief::default();
        for (kind, name, body) in [
            (NoteKind::GenreTone, "tone.md", "Restrained mystery"),
            (NoteKind::Scene, "scene.markdown", "The last train has left"),
            (NoteKind::Character, "mara.md", "Mara keeps a matchbook"),
        ] {
            let path = dir.path().join(name);
            fs::write(&path, body).unwrap();
            brief
                .notes
                .push(Note::read(kind, path, MAX_NOTES_BYTES).unwrap());
        }
        brief.instructions = "Tighten the action".into();
        let app = screenplay();
        let document = &app.session.document;
        let selected = document.paragraphs[1].id;
        let id = SceneTarget::Cursor.resolve(document, selected).unwrap();
        let snapshot = SceneSnapshot::capture(document, id).unwrap();
        let prompt = writing_prompt(document, &brief, Some((id, &snapshot)), WritingTask::Revise);
        for expected in [
            "GENRE AND TONE NOTES (MARKDOWN)\nRestrained mystery",
            "SCENE DESCRIPTION (MARKDOWN)\nThe last train has left",
            "CHARACTER DESCRIPTIONS (MARKDOWN)\nMara keeps a matchbook",
            "WRITING INSTRUCTIONS\nTighten the action",
            "FIXED SCENE HEADING\n",
            "Mara reads the empty timetable.",
            "Return the Scruple v1 JSON header followed by the complete body once.",
        ] {
            assert!(prompt.contains(expected), "{expected}");
        }
        assert!(!prompt.contains("A light goes out."));
    }

    #[test]
    fn scene_plan_reads_the_target_summary_mapping_and_linked_beats() {
        let mut app = screenplay();
        let document = &mut app.session.document;
        let target = document.paragraphs[0].id;
        let other = document.paragraphs[2].id;
        document.paragraphs[0].synopsis = "Mara must catch the last train.".into();
        document.paragraphs[2].synopsis = "A porter closes the platform.".into();
        let mut mapping = SceneMapping {
            intention: "Find a witness".into(),
            obstacle: "The ticket gate is locked".into(),
            reaction: "Mara calls across the tracks".into(),
            ..Default::default()
        };
        mapping.three_act.act_two.complication = "The witness starts to leave".into();
        document.scene_mappings.insert(target, mapping);
        for (scene, title, body) in [
            (
                Some(target),
                "The red signal",
                "The lights go red as the train approaches.",
            ),
            (Some(other), "Another scene beat", "Another scene's context"),
            (None, "Unlinked beat", "Freeform context"),
        ] {
            document.beats.push(Beat {
                id: document.next_id,
                title: title.into(),
                body: body.into(),
                color: Color(0, 0, 0),
                x: 0.0,
                y: 0.0,
                page: None,
                scene,
            });
            document.next_id += 1;
        }
        let snapshot = SceneSnapshot::capture(document, target).unwrap();
        let mut brief = Brief::default();
        let selection = Some((target, &snapshot));
        let revise = writing_prompt(document, &brief, selection, WritingTask::Revise);
        assert!(!revise.contains("The ticket gate is locked"));

        let brainstorm = writing_prompt(document, &brief, selection, WritingTask::Brainstorm);
        brief.use_scene_plan = true;
        let draft = writing_prompt(document, &brief, selection, WritingTask::Draft);
        assert!(draft.contains("PRECEDING SCENE PLAN"));
        let preceding = scruple_source(&[("Action", "Mara reads the empty timetable.")]);
        assert!(draft.contains(&format!("END OF PRECEDING SCENE (SCRUPLE)\n{preceding}")));
        for prompt in [brainstorm, draft] {
            for field in [
                "Index Card summary: Mara must catch the last train.",
                "Intention: Find a witness",
                "Obstacle: The ticket gate is locked",
                "Reaction: Mara calls across the tracks",
                "Act Two complication: The witness starts to leave",
                "Linked beat: The red signal",
                "Beat notes: The lights go red as the train approaches.",
            ] {
                assert!(prompt.contains(field), "{field}");
            }
            assert!(!prompt.contains("A porter closes the platform."));
            assert!(!prompt.contains("Another scene beat"));
            assert!(!prompt.contains("Unlinked beat"));
        }
    }

    #[test]
    fn scene_reference_keeps_its_identity_after_reordering_and_preserves_the_target() {
        let mut app = screenplay();
        let target = app.session.document.paragraphs[0].id;
        let reference = app.session.document.paragraphs[2].id;
        app.session
            .execute(Command::MoveScene {
                id: target,
                before: None,
            })
            .unwrap();
        app.select(target);
        let mut brief = Brief {
            references: vec![reference, target],
            ..Default::default()
        };
        jump_to_reference(&mut app, &mut brief, reference);
        assert_eq!(app.session.selected, reference);
        let document = &app.session.document;
        assert_eq!(
            brief.target.resolve(document, app.session.selected),
            Some(target)
        );
        let snapshot = SceneSnapshot::capture(document, target).unwrap();
        let prompt = writing_prompt(
            document,
            &brief,
            Some((target, &snapshot)),
            WritingTask::Revise,
        );
        let heading = serde_json::json!({"kind": "SceneHeading", "text": "EXT. PLATFORM - NIGHT"});
        let excerpt = scruple_source(&[("Action", "A light goes out.")]);
        assert!(prompt.contains(&format!(
            "SCENE 1 REFERENCE\n{heading}\nScruple excerpt:\n{excerpt}"
        )));
        assert_eq!(prompt.matches("Mara reads the empty timetable.").count(), 1);
    }

    #[test]
    fn outline_and_planned_writing_use_scene_structure_and_neighbors() {
        let app = screenplay();
        let document = &app.session.document;
        let id = document.paragraphs[0].id;
        let snapshot = SceneSnapshot::capture(document, id).unwrap();
        let mut brief = Brief::default();
        let plan = writing_prompt(document, &brief, Some((id, &snapshot)), WritingTask::Plan);
        assert!(plan.contains("NEXT SCENE"));
        assert!(plan.contains("EXT. PLATFORM - NIGHT"));
        let role = context::writing_role(WritingTask::Plan);
        for field in ["intention", "obstacle", "reaction", "exit_state"] {
            assert!(role.contains(field));
        }
        let planned = writing_prompt(
            document,
            &brief,
            Some((id, &snapshot)),
            WritingTask::FromPlan,
        );
        assert!(planned.contains("FIXED SCENE HEADING"));
        assert!(context::writing_role(WritingTask::FromPlan).contains("Scene Mapping"));
        for focus in [
            BrainstormFocus::Intention,
            BrainstormFocus::Obstacle,
            BrainstormFocus::Reaction,
        ] {
            brief.focus = focus;
            let prompt = writing_prompt(
                document,
                &brief,
                Some((id, &snapshot)),
                WritingTask::Brainstorm,
            );
            assert!(prompt.contains(&format!("BRAINSTORM FOCUS: {}", focus.label())));
        }
    }

    #[test]
    fn brainstorm_selection_supplies_one_direction_to_the_matching_scene() {
        let app = screenplay();
        let document = &app.session.document;
        let target = document.paragraphs[0].id;
        let other = document.paragraphs[2].id;
        let brainstorm = Brainstorm::from_result(
            target,
            GeneratedText {
                text: r#"["The witness leaves.","The signal goes red.","Someone locks the door."]"#
                    .into(),
                reached_limit: false,
            },
        )
        .unwrap();
        let mut brief = Brief {
            target: SceneTarget::Scene(other),
            instructions: "Keep the scene quiet.".into(),
            brainstorm: Some(brainstorm),
            ..Default::default()
        };
        brief.use_idea(0);
        brief.use_idea(1);
        assert_eq!(
            brief.target.resolve(document, app.session.selected),
            Some(target)
        );
        let snapshot = SceneSnapshot::capture(document, target).unwrap();
        let selection = Some((target, &snapshot));
        for task in [WritingTask::Draft, WritingTask::Revise] {
            let prompt = writing_prompt(document, &brief, selection, task);
            assert!(prompt.contains("SELECTED BRAINSTORM DIRECTION\nThe signal goes red."));
            assert!(prompt.contains("WRITING INSTRUCTIONS\nKeep the scene quiet."));
            assert!(!prompt.contains("The witness leaves."));
        }
        let other_snapshot = SceneSnapshot::capture(document, other).unwrap();
        let prompt = writing_prompt(
            document,
            &brief,
            Some((other, &other_snapshot)),
            WritingTask::Revise,
        );
        assert!(!prompt.contains("The signal goes red."));
        let prompt = writing_prompt(document, &brief, selection, WritingTask::Brainstorm);
        assert!(!prompt.contains("The signal goes red."));
    }

    #[test]
    fn identical_second_pass_keeps_a_single_editable_result() {
        let first = GeneratedText {
            text: "Mara takes the key.".into(),
            reached_limit: false,
        };
        let passes = GeneratedPasses {
            first: first.clone(),
            second: Some(Ok(first.clone())),
        };
        let (review, message) = passes.for_review(false).unwrap();
        assert_eq!(review.selected().text, first.text);
        assert!(review.second.is_none());
        assert!(message.unwrap().contains("same text"));
    }

    #[test]
    fn paragraph_revision_limits_context_and_preserves_the_scene_on_apply_and_undo() {
        let source = scruple_source(&[
            ("SceneHeading", "INT. HALL - DAY"),
            ("Action", "The guard looks up."),
            ("Action", &"A distant sound. ".repeat(150)),
            ("Character", "CAL"),
            ("Dialogue", "Give it back."),
            ("Action", "Mara palms the key."),
            ("SceneHeading", "EXT. PLATFORM - NIGHT"),
        ]);
        let doc = scrupulous_switcher::scruple::read(&source).unwrap();
        let mut app = ScriptApp::new(Session::new(doc).unwrap());
        app.ai_workstation_available = true;
        app.view = View::Writing;
        let doc = &app.session.document;
        let original = doc.paragraphs.clone();
        let id = original[0].id;
        let selected = original[4].id;
        let scene = SceneSnapshot::capture(doc, id).unwrap();
        assert!(WritingTask::at_cursor(doc, original[3].id, Some(id)).is_none());
        assert!(WritingTask::at_cursor(doc, selected, Some(original[6].id)).is_none());
        let task = WritingTask::at_cursor(doc, selected, Some(id)).unwrap();
        assert!(task == WritingTask::PolishDialogue);
        let prompt = compose_prompt(
            doc,
            &Brief::default(),
            Some((id, &scene)),
            task,
            WORKSTATION_FORMAT,
            Some(selected),
        );
        assert!(prompt.required.contains("SPEAKER: CAL"));
        assert!(prompt.required.contains("Mara palms the key."));
        assert!(!prompt.required.contains("The guard looks up."));
        assert!(prompt.plan_material_end.is_none());
        assert_eq!(
            prompt.required[prompt.revision_body.unwrap()].trim(),
            scruple_source(&[("Dialogue", "Give it back.")])
        );
        let mut draft = Draft::new(
            Some(DraftTarget {
                id,
                paragraph: Some(selected),
                heading: scene.heading,
                fingerprint: scene.fingerprint,
            }),
            true,
            GeneratedText {
                text: scruple_source(&[("Dialogue", "Keep it.")]),
                reached_limit: false,
            },
        );
        let edit = draft.edit(doc).unwrap();
        for wrong in [
            scruple_source(&[("Action", "She waits.")]),
            scruple_source(&[("Dialogue", "No."), ("Dialogue", "Yes.")]),
        ] {
            draft.result.text = wrong.clone();
            draft.validate_source();
            assert!(draft.edit(&app.session.document).is_err());
            assert!(app.apply_scene_draft(edit, wrong).is_err());
            assert_eq!(app.session.document.paragraphs, original);
        }
        app.apply_scene_draft(edit, scruple_source(&[("Dialogue", "Keep it.")]))
            .unwrap();
        let mut expected = original.clone();
        expected[4].text = "Keep it.".into();
        assert_eq!(app.session.document.paragraphs, expected);
        assert_eq!(app.session.selected, selected);
        assert!(app.session.undo());
        assert_eq!(app.session.document.paragraphs, original);
    }

    #[test]
    fn reviewed_scruple_scene_can_be_replaced_or_inserted_and_undone() {
        let mut app = screenplay();
        let original = app.session.document.paragraphs.clone();
        let heading = &original[0];
        let source = SceneSnapshot::capture(&app.session.document, heading.id).unwrap();
        let revised_action = "Mara checks the station clock.";
        let mut draft = Draft::new(
            Some(DraftTarget {
                id: heading.id,
                heading: source.heading,
                fingerprint: source.fingerprint,
                paragraph: None,
            }),
            true,
            GeneratedText {
                text: scruple_source(&[("Action", revised_action)]),
                reached_limit: false,
            },
        );

        let edit = draft.edit(&app.session.document).unwrap();
        app.apply_scene_draft(edit, draft.result.text.clone())
            .unwrap();
        assert_eq!(app.session.document.paragraphs[0], *heading);
        assert_eq!(app.session.document.paragraphs[1].text, revised_action);
        assert_eq!(app.session.document.paragraphs[2..], original[2..]);
        assert!(app.session.undo());
        assert_eq!(app.session.document.paragraphs, original);

        draft.revise = false;
        draft.result.text = scruple_source(&[
            ("SceneHeading", "INT. TICKET OFFICE - NIGHT"),
            ("Action", "A telephone rings."),
        ]);
        let edit = draft.edit(&app.session.document).unwrap();
        app.apply_scene_draft(edit, draft.result.text).unwrap();
        assert_eq!(
            app.session.document.paragraphs[2].kind,
            Element::SceneHeading
        );
        assert_eq!(
            app.session.document.paragraphs[2].text,
            "INT. TICKET OFFICE - NIGHT"
        );
        assert_eq!(app.session.document.paragraphs[4], original[2]);
        assert!(app.session.undo());
        assert_eq!(app.session.document.paragraphs, original);
    }

    #[test]
    fn revision_corrects_only_an_echo_of_the_locked_scruple_heading() {
        let app = screenplay();
        let doc = &app.session.document;
        let scene = SceneSnapshot::capture(doc, doc.paragraphs[0].id).unwrap();
        for (heading, accepted) in [
            ("int. station – night", true),
            ("INT. STATION - DAY", false),
        ] {
            let text = scruple_source(&[
                ("SceneHeading", heading),
                ("Dialogue", "MARA: (quietly) Home."),
            ]);
            let draft = Draft::new(
                Some(DraftTarget {
                    id: doc.paragraphs[0].id,
                    heading: scene.heading.clone(),
                    fingerprint: scene.fingerprint,
                    paragraph: None,
                }),
                true,
                GeneratedText {
                    text: text.clone(),
                    reached_limit: false,
                },
            );
            assert_eq!(draft.preview.is_ok(), accepted);
            if accepted {
                assert_eq!(
                    draft.result.text.trim(),
                    scruple_source(&[
                        ("Character", "MARA"),
                        ("Parenthetical", "(quietly)"),
                        ("Dialogue", "Home."),
                    ])
                );
            } else {
                assert_eq!(draft.result.text, text);
            }
        }
    }

    #[test]
    fn draft_preview_checks_scruple_scene_body_edits() {
        let app = screenplay();
        let document = &app.session.document;
        let id = document.paragraphs[0].id;
        let scene = SceneSnapshot::capture(document, id).unwrap();
        let body = scruple_source(&[
            ("Action", "Mara checks the station clock."),
            ("Character", "MARA"),
            ("Parenthetical", "(quietly)"),
            ("Dialogue", "Too late."),
        ]);
        let mut draft = Draft::new(
            Some(DraftTarget {
                id,
                heading: scene.heading.clone(),
                fingerprint: scene.fingerprint,
                paragraph: None,
            }),
            true,
            GeneratedText {
                text: format!("{}\n\n{body}", scene.heading),
                reached_limit: false,
            },
        );
        assert_eq!(draft.result.text, body);
        assert!(draft.preview.is_ok());

        draft.result.text = scruple_source(&[
            ("SceneHeading", "EXT. DIFFERENT LOCATION - DAY"),
            ("Action", "Mara checks the station clock."),
        ]);
        draft.validate_source();
        assert!(draft.preview.is_err());
        draft.result.text = body;
        draft.validate_source();
        assert!(draft.preview.is_ok());
    }

    #[test]
    fn scene_edit_during_generation_invalidates_the_reviewed_replacement() {
        let mut app = screenplay();
        let id = app.session.document.paragraphs[0].id;
        let action = app.session.document.paragraphs[1].id;
        let source = SceneSnapshot::capture(&app.session.document, id).unwrap();
        let draft = Draft::new(
            Some(DraftTarget {
                id,
                heading: source.heading,
                fingerprint: source.fingerprint,
                paragraph: None,
            }),
            true,
            GeneratedText {
                text: scruple_source(&[("Action", "Mara checks the station clock.")]),
                reached_limit: false,
            },
        );

        app.session
            .execute(Command::SetText {
                id: action,
                text: "Mara checks her watch.".into(),
            })
            .unwrap();
        assert!(draft.edit(&app.session.document).is_err());
    }
}
