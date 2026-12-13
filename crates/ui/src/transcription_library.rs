mod browser;
mod reader;
mod search;

use crate::{
    FileAction, MenuAction, MenuToggle, ScriptApp, View, icons::Icon,
    subtitle_editor::format_timestamp, theme::Palette,
};
use egui::{AtomExt as _, FontId, Id, Rect, RichText, Stroke, Ui, vec2};
use scrupulous_studio_engine::transcription_library::{
    SearchHit, SearchOptions, Transcription, TranscriptionLibrary, search_files,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fmt::Write as _, ops::Range};

pub(crate) const MODE_NAME: &str = "Transcription Library";
pub(crate) const PICK_FOLDER: &str = "Choose Library Folder…";
const SEARCH_INPUT: &str = "transcription-library-query";
const FILTER_INPUT: &str = "transcription-library-filter";
const JUMP_INPUT: &str = "transcription-library-jump";
const FROM_INPUT: &str = "transcription-search-from";
const UNTIL_INPUT: &str = "transcription-search-until";
const COMPACT_READER_WIDTH: f32 = 420.0;
const COMPACT_READER_HEIGHT: f32 = 460.0;

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
struct Bookmark {
    path: String,
    start_ms: u64,
    end_ms: u64,
    text: String,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum SearchScope {
    #[default]
    Library,
    Filtered,
    Current,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum FileOrder {
    #[default]
    Path,
    Duration,
    CueCount,
}

enum ResultRow {
    File { index: usize, matches: usize },
    Hit(usize),
}

#[derive(Default)]
pub(crate) struct LibraryView {
    pub(crate) hide_inspector: bool,
    tab_open: bool,
    return_view: Option<View>,
    folder: Option<String>,
    collection: TranscriptionLibrary,
    loading: bool,
    error: Option<String>,
    selected: usize,
    filter: String,
    subfolder: String,
    format: String,
    formats: Vec<String>,
    subfolders: Vec<String>,
    file_order: FileOrder,
    visible_files: Vec<usize>,
    reveal_file: bool,
    query: String,
    options: SearchOptions,
    scope: SearchScope,
    single_cue: bool,
    advanced_open: bool,
    from: String,
    until: String,
    search_open: bool,
    expand_results: bool,
    focus_search: bool,
    hits: Vec<SearchHit>,
    searched: bool,
    search_error: Option<String>,
    active_hit: Option<usize>,
    grouped_results: Vec<ResultRow>,
    matching_files: usize,
    hit_rows: Vec<usize>,
    scroll_results: bool,
    jump: Option<usize>,
    selected_cue: Option<usize>,
    jump_input: String,
    jump_error: bool,
    reader_font_step: i8,
    bookmark_tab: bool,
    bookmarks: BTreeMap<String, Vec<Bookmark>>,
    bookmarks_dirty: bool,
    bookmark_cues: Vec<(usize, usize)>,
    status: Option<String>,
    revision: u64,
    search_revision: u64,
    reader_layout: Option<ReaderLayout>,
}

struct ReaderLayout {
    width: f32,
    font_size: f32,
    offsets: Vec<f32>,
}

impl LibraryView {
    pub(crate) fn tab_is_open(&self) -> bool {
        self.tab_open
    }

    pub(crate) fn is_loading(&self) -> bool {
        self.loading
    }

    pub(crate) fn can_reload(&self) -> bool {
        cfg!(not(target_arch = "wasm32")) && !self.loading && self.folder.is_some()
    }

    pub(crate) fn has_results(&self) -> bool {
        !self.hits.is_empty()
    }

    fn search(&mut self) {
        self.clear_search();
        self.search_revision += 1;
        self.searched = !self.query.trim().is_empty();
        if !self.searched {
            return;
        }
        let window = match self.time_window() {
            Ok(window) => window,
            Err(error) => {
                self.search_error = Some(error.into());
                return;
            }
        };
        let files: Box<dyn Iterator<Item = usize>> = match self.scope {
            SearchScope::Library => Box::new(0..self.collection.files.len()),
            SearchScope::Filtered => Box::new(self.visible_files.iter().copied()),
            SearchScope::Current => Box::new(std::iter::once(self.selected)),
        };
        match search_files(
            &self.collection,
            &self.query,
            self.options,
            files,
            self.single_cue,
            window,
        ) {
            Ok(hits) => {
                self.hits = hits;
                self.group_results();
            }
            Err(error) => self.search_error = Some(error.to_string()),
        }
    }

    fn clear_search(&mut self) {
        self.active_hit = None;
        self.hits.clear();
        self.grouped_results.clear();
        self.hit_rows.clear();
        self.matching_files = 0;
        self.scroll_results = false;
        self.searched = false;
        self.search_error = None;
    }

    fn time_window(&self) -> Result<Option<Range<u64>>, &'static str> {
        if self.from.trim().is_empty() && self.until.trim().is_empty() {
            return Ok(None);
        }
        let parse = |value: &str, fallback| {
            if value.trim().is_empty() {
                Some(fallback)
            } else {
                parse_time(value)
            }
        };
        let start = parse(&self.from, 0).ok_or("Enter a valid start time.")?;
        let end = parse(&self.until, u64::MAX).ok_or("Enter a valid end time.")?;
        if start >= end {
            return Err("The end time must be after the start time.");
        }
        Ok(Some(start..end))
    }

    fn group_results(&mut self) {
        let mut first = 0;
        while let Some(hit) = self.hits.get(first) {
            let index = hit.transcription;
            let count = self.hits[first..]
                .iter()
                .take_while(|hit| hit.transcription == index)
                .count();
            self.matching_files += 1;
            self.grouped_results.push(ResultRow::File {
                index,
                matches: count,
            });
            for hit in first..first + count {
                self.hit_rows.push(self.grouped_results.len());
                self.grouped_results.push(ResultRow::Hit(hit));
            }
            first += count;
        }
    }

    fn rebuild_file_list(&mut self) {
        let filter = self.filter.trim().to_lowercase();
        self.visible_files = self
            .collection
            .files
            .iter()
            .enumerate()
            .filter_map(|(index, file)| {
                let in_subfolder =
                    self.subfolder.is_empty() || file.path.starts_with(&self.subfolder);
                let matches_format = self.format.is_empty() || extension(file) == self.format;
                let matches_name = filter.is_empty()
                    || file.path.to_string_lossy().to_lowercase().contains(&filter);
                (in_subfolder && matches_format && matches_name).then_some(index)
            })
            .collect();
        let files = &self.collection.files;
        match self.file_order {
            FileOrder::Path => {}
            FileOrder::Duration => self.visible_files.sort_by_key(|&index| {
                let file = &files[index];
                std::cmp::Reverse(if file.has_timing() {
                    file.duration_ms()
                } else {
                    file.cues().len() as u64
                })
            }),
            FileOrder::CueCount => self
                .visible_files
                .sort_by_key(|&index| std::cmp::Reverse(files[index].cues().len())),
        }
    }

    fn rebuild_facets(&mut self) {
        self.formats = self.collection.files.iter().map(extension).collect();
        self.formats.sort_unstable();
        self.formats.dedup();
        self.subfolders = self
            .collection
            .files
            .iter()
            .flat_map(|file| file.path.ancestors().skip(1))
            .filter(|path| !path.as_os_str().is_empty())
            .map(|path| path.to_string_lossy().into_owned())
            .collect();
        self.subfolders.sort_unstable();
        self.subfolders.dedup();
        if !self.formats.contains(&self.format) {
            self.format.clear();
        }
        if !self.subfolders.contains(&self.subfolder) {
            self.subfolder.clear();
        }
        self.rebuild_file_list();
    }

    fn select(&mut self, index: usize) {
        if self.selected != index {
            self.selected = index;
            self.reader_layout = None;
            self.active_hit = None;
            self.jump = Some(0);
            self.selected_cue = None;
            self.jump_input.clear();
            self.jump_error = false;
            if self.scope == SearchScope::Current && self.searched {
                self.search();
            }
        }
    }

    fn show_match(&mut self, index: usize) {
        if let Some(hit) = self.hits.get(index) {
            let (file, cue) = (hit.transcription, hit.first_cue);
            self.select(file);
            self.reveal_file = true;
            self.expand_results = false;
            self.active_hit = Some(index);
            self.select_cue(cue, true);
        }
    }

    fn select_cue(&mut self, cue: usize, scroll: bool) {
        self.selected_cue = Some(cue);
        if scroll {
            self.jump = Some(cue);
        }
    }

    fn step_match(&mut self, previous: bool) {
        let count = self.hits.len();
        if count == 0 {
            return;
        }
        let next = match self.active_hit {
            Some(index) if previous => index.checked_sub(1).unwrap_or(count - 1),
            Some(index) => (index + 1) % count,
            None if previous => count - 1,
            None => 0,
        };
        self.show_match(next);
        self.scroll_results = true;
    }

    fn jump_to_time(&mut self) {
        let Some(file) = self.collection.files.get(self.selected) else {
            return;
        };
        let Some(time) = parse_time(&self.jump_input) else {
            self.jump_error = true;
            return;
        };
        let cues = file.cues();
        let following = cues.partition_point(|cue| cue.start_ms <= time);
        let cue = cues[..following]
            .iter()
            .rposition(|cue| cue.end_ms > time)
            .unwrap_or_else(|| following.min(cues.len() - 1));
        self.active_hit = None;
        self.jump_error = false;
        self.select_cue(cue, true);
    }

    fn rebuild_bookmarks(&mut self) {
        self.bookmark_cues.clear();
        let Some(bookmarks) = self
            .folder
            .as_ref()
            .and_then(|folder| self.bookmarks.get(folder))
        else {
            return;
        };
        let paths: BTreeMap<_, _> = self
            .collection
            .files
            .iter()
            .enumerate()
            .map(|(index, file)| (file.path.to_string_lossy(), index))
            .collect();
        for bookmark in bookmarks {
            let Some(&index) = paths.get(bookmark.path.as_str()) else {
                continue;
            };
            let file = &self.collection.files[index];
            if let Some(cue) = file.cue_index(bookmark.start_ms, bookmark.end_ms, &bookmark.text) {
                self.bookmark_cues.push((index, cue));
            }
        }
        self.bookmark_cues.sort_unstable();
    }

    fn toggle_bookmark(&mut self, index: usize) {
        let Some(folder) = &self.folder else {
            return;
        };
        let Some(file) = self.collection.files.get(self.selected) else {
            return;
        };
        let Some(cue) = file.cues().get(index) else {
            return;
        };
        let bookmark = Bookmark {
            path: file.path.to_string_lossy().into_owned(),
            start_ms: cue.start_ms,
            end_ms: cue.end_ms,
            text: cue.text.clone(),
        };
        let bookmarks = self.bookmarks.entry(folder.clone()).or_default();
        let message = match bookmarks.binary_search(&bookmark) {
            Ok(index) => {
                bookmarks.remove(index);
                "Bookmark removed"
            }
            Err(index) => {
                bookmarks.insert(index, bookmark);
                if file.has_timing() {
                    "Cue bookmarked"
                } else {
                    "Paragraph bookmarked"
                }
            }
        };
        self.bookmarks_dirty = true;
        self.rebuild_bookmarks();
        self.status = Some(message.into());
    }
}

impl ScriptApp {
    pub(crate) fn open_transcription_library(&mut self) {
        if self.view != View::TranscriptionLibrary {
            self.transcription_library.return_view = Some(self.view);
        }
        self.transcription_library.tab_open = true;
        self.view = View::TranscriptionLibrary;
    }

    pub(crate) fn close_transcription_library_tab(&mut self) {
        let was_active = self.view == View::TranscriptionLibrary;
        self.transcription_library.tab_open = false;
        let previous = self
            .transcription_library
            .return_view
            .take()
            .filter(|view| *view != View::TranscriptionLibrary)
            .unwrap_or(View::Home);
        if was_active {
            self.view = if self.has_document() {
                previous
            } else {
                View::Home
            };
        }
    }

    pub fn begin_transcription_load(&mut self) {
        self.transcription_library.loading = true;
        self.transcription_library.error = None;
    }

    pub fn finish_transcription_load(
        &mut self,
        result: Result<Option<(String, TranscriptionLibrary)>, String>,
    ) {
        let state = &mut self.transcription_library;
        state.loading = false;
        match result {
            Ok(Some((folder, collection))) => {
                let same_folder = state.folder.as_ref() == Some(&folder);
                let mut selected = 0;
                let mut selected_cue = None;
                if same_folder
                    && let Some(previous) = state.collection.files.get(state.selected)
                    && let Some(index) = collection
                        .files
                        .iter()
                        .position(|file| file.path == previous.path)
                {
                    selected = index;
                    if let Some(cue) = state
                        .selected_cue
                        .and_then(|index| previous.cues().get(index))
                    {
                        selected_cue =
                            collection.files[index].cue_index(cue.start_ms, cue.end_ms, &cue.text);
                    }
                }
                state.folder = Some(folder);
                state.collection = collection;
                state.selected = selected;
                state.selected_cue = selected_cue;
                state.jump_error = false;
                state.reader_layout = None;
                if !same_folder {
                    state.filter.clear();
                    state.format.clear();
                    state.subfolder.clear();
                    state.jump_input.clear();
                    state.bookmark_tab = false;
                }
                state.revision += 1;
                state.jump = selected_cue;
                state.status = same_folder.then(|| "Folder reloaded".into());
                state.rebuild_facets();
                state.rebuild_bookmarks();
                state.search();
            }
            Ok(None) => {}
            Err(error) => state.error = Some(error),
        }
    }

    pub fn restore_transcription_bookmarks(&mut self, json: &str) {
        if let Ok(bookmarks) = serde_json::from_str::<BTreeMap<String, Vec<Bookmark>>>(json) {
            let state = &mut self.transcription_library;
            state.bookmarks = bookmarks;
            for bookmarks in state.bookmarks.values_mut() {
                bookmarks.sort_unstable();
                bookmarks.dedup();
            }
            state.bookmarks_dirty = false;
            state.rebuild_bookmarks();
        }
    }

    pub fn transcription_bookmarks_to_save(&self) -> Option<String> {
        let state = &self.transcription_library;
        state
            .bookmarks_dirty
            .then(|| serde_json::to_string(&state.bookmarks).ok())
            .flatten()
    }

    pub fn transcription_bookmarks_saved(&mut self) {
        self.transcription_library.bookmarks_dirty = false;
    }

    pub fn transcription_feedback(&mut self, message: String) {
        self.transcription_library.status = Some(message);
    }

    pub fn transcription_results_csv(&self) -> Option<String> {
        let state = &self.transcription_library;
        if state.hits.is_empty() {
            return None;
        }
        let mut csv = String::from("File,Start,End,Match,Context\r\n");
        for hit in &state.hits {
            let (context, range) = hit.context(&state.collection);
            let file = &state.collection.files[hit.transcription];
            let (start, end) = if file.has_timing() {
                let time = hit.time_range(&state.collection);
                (format_timestamp(time.start), format_timestamp(time.end))
            } else {
                let first = &file.cues()[hit.first_cue];
                let last = &file.cues()[hit.last_cue];
                let first_paragraph = first.start_ms + 1;
                let last_paragraph = last.start_ms + 1;
                if first_paragraph == last_paragraph {
                    (format!("Paragraph {first_paragraph}"), String::new())
                } else {
                    (
                        format!("Paragraph {first_paragraph}"),
                        format!("Paragraph {last_paragraph}"),
                    )
                }
            };
            let values = [
                file.path.to_string_lossy(),
                start.into(),
                end.into(),
                context[range].into(),
                context.into(),
            ];
            for (index, field) in values.iter().enumerate() {
                if index > 0 {
                    csv.push(',');
                }
                // Spreadsheet apps can interpret untrusted captions and filenames as formulas.
                let prefix = if field.trim_start().starts_with(['=', '+', '-', '@']) {
                    "'"
                } else {
                    ""
                };
                let _ = write!(csv, "\"{prefix}{}\"", field.replace('"', "\"\""));
            }
            csv.push_str("\r\n");
        }
        Some(csv)
    }

    pub(crate) fn open_transcription_search(&mut self) {
        self.transcription_library.search_open = true;
        self.transcription_library.focus_search = true;
    }

    pub(crate) fn set_transcription_search_query(&mut self, query: String) {
        self.transcription_library.query = query;
        self.transcription_library.clear_search();
        self.open_transcription_search();
    }

    pub(crate) fn transcription_input_focused(&self, ctx: &egui::Context) -> bool {
        ctx.memory(|memory| {
            [
                SEARCH_INPUT,
                FILTER_INPUT,
                JUMP_INPUT,
                FROM_INPUT,
                UNTIL_INPUT,
            ]
            .into_iter()
            .any(|id| memory.has_focus(Id::unique(id)))
        })
    }

    pub(crate) fn transcription_shortcuts(&mut self, ctx: &egui::Context) {
        let command = egui::Modifiers::COMMAND;
        if ctx.input_mut(|input| input.consume_key(command, egui::Key::F)) {
            self.run_menu_action(MenuAction::Find, ctx);
        }
        if ctx.input_mut(|input| input.consume_key(command, egui::Key::Q)) {
            self.run_menu_action(MenuAction::File(FileAction::Quit), ctx);
        }
        if ctx.input_mut(|input| input.consume_key(command, egui::Key::O)) {
            self.run_menu_action(MenuAction::File(FileAction::OpenTranscriptionFolder), ctx);
        }
        if self.close_dialog.is_some() {
            return;
        }
        for (modifiers, previous) in [(command | egui::Modifiers::SHIFT, true), (command, false)] {
            if ctx.input_mut(|input| input.consume_key(modifiers, egui::Key::G)) {
                self.transcription_library.step_match(previous);
            }
        }
        if self.transcription_library.search_open
            && !ctx.memory(|memory| {
                [JUMP_INPUT, FILTER_INPUT]
                    .into_iter()
                    .any(|id| memory.has_focus(Id::unique(id)))
            })
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.transcription_library.search_open = false;
            self.transcription_library.expand_results = false;
        }
    }

    pub(crate) fn transcription_library_toolbar(&mut self, ui: &mut Ui) {
        let palette = self.palette();
        let (bar, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), 46.0), egui::Sense::hover());
        self.control_rects
            .insert(format!("{MODE_NAME} Toolbar"), bar);
        ui.painter()
            .hline(bar.x_range(), bar.bottom(), Stroke::new(1.0, palette.line));
        let button = |x| Rect::from_min_size(bar.left_top() + vec2(x, 5.0), vec2(32.0, 36.0));
        let can_pick = self
            .menu_action_state(
                MenuAction::File(FileAction::OpenTranscriptionFolder),
                ui.ctx(),
            )
            .enabled;
        let enabled = self.close_dialog.is_none();
        if self
            .workspace_toolbar_button(ui, button(10.0), "Workspace", Icon::Home, enabled, false)
            .clicked()
        {
            let previous = self
                .transcription_library
                .return_view
                .take()
                .unwrap_or(View::Home);
            if self.has_document() {
                self.view = previous;
            } else {
                self.view = View::Home;
            }
        }
        let divider = bar.left_top() + vec2(47.0, 13.0);
        ui.painter().line_segment(
            [divider, divider + vec2(0.0, 20.0)],
            Stroke::new(1.0, palette.line),
        );
        if self
            .workspace_toolbar_button(ui, button(56.0), PICK_FOLDER, Icon::Open, can_pick, false)
            .clicked()
        {
            self.file_action = Some(FileAction::OpenTranscriptionFolder);
        }
        let search_open = self.transcription_library.search_open;
        if self
            .workspace_toolbar_button(
                ui,
                button(90.0),
                "Search Library",
                Icon::Find,
                enabled,
                search_open,
            )
            .clicked()
        {
            if search_open {
                self.transcription_library.search_open = false;
                self.transcription_library.expand_results = false;
            } else {
                self.open_transcription_search();
            }
        }
        let has_results = self.transcription_library.has_results();
        if self
            .workspace_toolbar_button(
                ui,
                button(124.0),
                "Export Search Results…",
                Icon::Export,
                enabled && has_results,
                false,
            )
            .clicked()
        {
            self.file_action = Some(FileAction::ExportTranscriptionResults);
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self
            .workspace_toolbar_button(
                ui,
                button(158.0),
                "Reload Library Folder",
                Icon::Redo,
                enabled && self.transcription_library.can_reload(),
                false,
            )
            .clicked()
        {
            self.file_action = Some(FileAction::ReloadTranscriptionFolder);
        }
        let inspector = self.inspector_is_shown();
        let right = (bar.width() - 42.0).max(192.0);
        if self
            .workspace_toolbar_button(
                ui,
                button(right),
                "Inspector",
                Icon::Inspector,
                enabled,
                inspector,
            )
            .clicked()
        {
            self.run_menu_action(MenuAction::Toggle(MenuToggle::Inspector), ui.ctx());
        }
    }

    pub(crate) fn transcription_status_bar(&mut self, ui: &mut Ui) {
        let palette = self.palette();
        let state = &self.transcription_library;
        ui.set_min_height(25.0);
        let bar = ui.max_rect();
        let text_rect = Rect::from_min_size(
            bar.left_top() + vec2(12.0, 0.0),
            vec2((bar.width() - 50.0).max(0.0), bar.height()),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(text_rect), |ui| {
            ui.horizontal(|ui| {
                let summary = if state.loading {
                    "Reading folder…".to_owned()
                } else {
                    let count = state.collection.files.len();
                    if count == 1 {
                        "1 File".into()
                    } else {
                        format!("{count} Files")
                    }
                };
                ui.label(RichText::new(summary).small().color(palette.muted));
                if let Some(message) = &state.status {
                    ui.separator();
                    ui.add(
                        egui::Label::new(RichText::new(message).small().color(palette.ink))
                            .truncate(),
                    );
                }
            });
        });
        let appearance = Rect::from_min_size(bar.right_top() + vec2(-30.0, 1.0), vec2(24.0, 22.0));
        self.appearance_status_button(ui, appearance);
    }
}

fn extension(file: &Transcription) -> String {
    scrupulous_switcher::extension(&file.path)
}

fn file_name(file: &Transcription) -> std::borrow::Cow<'_, str> {
    file.path
        .file_name()
        .unwrap_or(file.path.as_os_str())
        .to_string_lossy()
}

fn cue_citation(file: &Transcription, index: usize) -> String {
    let cue = &file.cues()[index];
    citation_text(file, cue.start_ms..cue.end_ms, &cue.text)
}

fn citation_text(file: &Transcription, time: Range<u64>, text: &str) -> String {
    if file.has_timing() {
        format!(
            "{} [{}–{}]\n{text}",
            file.path.display(),
            format_timestamp(time.start),
            format_timestamp(time.end),
        )
    } else {
        let start = time.start + 1;
        let end = time.end;
        let position = if start == end {
            format!("Paragraph {start}")
        } else {
            format!("Paragraphs {start}–{end}")
        };
        format!("{} [{position}]\n{text}", file.path.display())
    }
}

fn parse_time(value: &str) -> Option<u64> {
    let value = value.trim();
    let mut parts = value.rsplit(':');
    let seconds = parts.next()?;
    let (seconds, fraction) = seconds.split_once(['.', ',']).unwrap_or((seconds, ""));
    let digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    if !digits(seconds) || !digits(fraction) || fraction.len() > 3 {
        return None;
    }
    let seconds = seconds.parse::<u64>().ok()?;
    let fraction_ms = fraction.parse::<u64>().unwrap_or(0) * 10u64.pow((3 - fraction.len()) as u32);
    let mut total = seconds.checked_mul(1000)?.checked_add(fraction_ms)?;
    if let Some(minutes) = parts.next() {
        if seconds >= 60 || !digits(minutes) {
            return None;
        }
        let minutes = minutes.parse::<u64>().ok()?;
        total = total.checked_add(minutes.checked_mul(60_000)?)?;
        if let Some(hours) = parts.next() {
            if minutes >= 60 || !digits(hours) {
                return None;
            }
            total = total.checked_add(hours.parse::<u64>().ok()?.checked_mul(3_600_000)?)?;
        }
    }
    parts.next().is_none().then_some(total)
}

fn duration_label(milliseconds: u64) -> String {
    let seconds = milliseconds / 1000;
    if seconds >= 3600 {
        format!(
            "{}:{:02}:{:02}",
            seconds / 3600,
            seconds / 60 % 60,
            seconds % 60
        )
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

fn stacked_label<'a>(ui: &Ui, title: &str, detail: &str, palette: Palette) -> egui::Atom<'a> {
    stacked_jobs(
        ui,
        egui::text::LayoutJob::simple_singleline(
            title.into(),
            FontId::proportional(13.0),
            palette.ink,
        ),
        detail,
        palette,
    )
}

fn stacked_jobs<'a>(
    ui: &Ui,
    title: egui::text::LayoutJob,
    detail: &str,
    palette: Palette,
) -> egui::Atom<'a> {
    let width = (ui.available_width() - ui.spacing().button_padding.x * 2.0 - 2.0).max(1.0);
    let title = single_line(ui, title, width);
    let detail = single_line(
        ui,
        egui::text::LayoutJob::simple_singleline(
            detail.into(),
            FontId::proportional(10.0),
            palette.muted,
        ),
        width,
    );
    egui::Atom::container(
        egui::ContainerAtom::new((
            egui::WidgetText::from(title).atom_align(egui::Align2::LEFT_CENTER),
            egui::WidgetText::from(detail).atom_align(egui::Align2::LEFT_CENTER),
        ))
        .direction(egui::Direction::TopDown)
        .align2(egui::Align2::LEFT_CENTER)
        .gap(2.0),
    )
}

fn list_row(ui: &mut Ui, height: f32, selected: bool, label: egui::Atom<'_>) -> egui::Response {
    ui.add(egui::Button::selectable(selected, label).min_size(vec2(ui.available_width(), height)))
}

fn highlighted(
    text: &str,
    range: Option<Range<usize>>,
    size: f32,
    palette: Palette,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    let normal = egui::TextFormat::simple(FontId::proportional(size), palette.ink);
    if let Some(range) = range {
        let highlight_ink = if palette.accent.intensity() > 0.5 {
            palette.canvas
        } else {
            egui::Color32::WHITE
        };
        job.append(&text[..range.start], 0.0, normal.clone());
        job.append(
            &text[range.clone()],
            0.0,
            egui::TextFormat {
                color: highlight_ink,
                background: palette.accent,
                underline: Stroke::new(1.0, highlight_ink),
                ..normal.clone()
            },
        );
        job.append(&text[range.end..], 0.0, normal);
    } else {
        job.append(text, 0.0, normal);
    }
    job
}

fn single_line(
    ui: &Ui,
    mut job: egui::text::LayoutJob,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    job.wrap.max_width = width;
    job.wrap.max_rows = 1;
    ui.painter().layout_job(job)
}
