use crate::{FileAction, MenuAction, MenuToggle, ScriptApp, SplitView, ThemeMode, View};
use egui::{Color32, FontId, RichText, ScrollArea, TextEdit, Ui};
use scrupulous_studio_doc::{Color, Element, Paper, ScheduleEntry, SubtitleTiming};
use scrupulous_studio_engine::Command;

const MAX_CONSOLE_LINES: usize = 300;
const ENGINE_COMMAND_HELP: &str = include_str!("../../../docs/commands.md");
const VIEW_NAMES: &[&str] = &[
    "home",
    "projects",
    "schedule",
    "writing",
    "pages",
    "subtitle-editor",
    "transcription-library",
    "board",
    "scene-mapping",
    "cards",
    "reports",
    "title-page",
];
const ELEMENT_NAMES: &[&str] = &[
    "Scene Heading",
    "Action",
    "Character",
    "Dialogue",
    "Parenthetical",
    "Transition",
    "Shot",
    "General",
    "Centered",
    "Lyrics",
    "Section",
    "Synopsis",
    "Page Break",
];
const TOGGLE_NAMES: &[&str] = &[
    "console",
    "inspector",
    "ai-workstation",
    "timeline",
    "ruler",
    "invisibles",
    "focus",
    "typewriter",
    "soundscapes",
    "grid-snap",
    "spelling",
    "grammar",
];
const NEW_TYPES: &[&str] = &[
    "screenplay",
    "novel",
    "academic",
    "sitcom",
    "storyboard",
    "pitch-deck",
    "subtitles",
];
const LIST_OPTIONS: &[&str] = &[
    "--kind",
    "--contains",
    "--offset",
    "--limit",
    "--ids-only",
    "--json",
];
const EXPORT_EXTENSIONS: &[&str] = &[
    "pdf", "fdx", "fountain", "scrupule", "html", "markdown", "docx", "rtf", "odt", "txt", "srt",
    "vtt", "ass", "ssa", "epub", "fb2", "xml", "png", "cbz",
];
const CONSOLE_COMMANDS: &[&str] = &[
    "help",
    "status",
    "history",
    "view",
    "split",
    "zoom",
    "theme",
    "toggle",
    "console",
    "list",
    "scenes",
    "characters",
    "stats",
    "notes",
    "versions",
    "cues",
    "revisions",
    "schedule",
    "tags",
    "get",
    "select",
    "find",
    "replace-all",
    "set-text",
    "set-kind",
    "style",
    "dual-dialogue",
    "insert",
    "insert-cue",
    "normalize-cues",
    "set-cue-timing",
    "cursor",
    "merge",
    "move-scene",
    "scene-meta",
    "delete",
    "add-note",
    "add-tag",
    "delete-tag",
    "resolve-note",
    "delete-note",
    "set-goal",
    "set-paper",
    "number-scenes",
    "show-scene-numbers",
    "set-revision",
    "save-version",
    "restore-version",
    "title",
    "undo",
    "redo",
    "new",
    "open",
    "open-project",
    "save",
    "save-project",
    "close",
    "export",
    "about",
    "quit",
    "clear",
    "command",
];

impl ScriptApp {
    pub(crate) fn console_panel(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Console").strong());
            let toggle_shortcut = "Ctrl+`";
            ui.label(
                RichText::new(format!(
                    "Application terminal · {toggle_shortcut} toggles · Tab completes · ↑↓ recalls history · Ctrl+L clears"
                ))
                .weak(),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("×")
                    .on_hover_text("Close console")
                    .clicked()
                {
                    self.console_open = false;
                }
                if ui.small_button("Help").clicked() {
                    self.submit_console_line("help", ui.ctx());
                }
                if ui.small_button("Copy").clicked() {
                    let filter = self.console_filter.to_lowercase();
                    let text = self
                        .console_output
                        .iter()
                        .filter(|line| filter.is_empty() || line.to_lowercase().contains(&filter))
                        .cloned()
                        .collect::<Vec<_>>()
                        .join("\n");
                    ui.ctx().copy_text(text);
                }
                if ui.small_button("Clear").clicked() {
                    self.console_output.clear();
                }
                ui.add(
                    TextEdit::singleline(&mut self.console_filter)
                        .hint_text("Filter output")
                        .desired_width(140.0),
                );
            });
        });
        ui.separator();

        let log_height = (ui.available_height() - 34.0).max(45.0);
        let filter = self.console_filter.to_lowercase();
        let matching_lines: Vec<_> = self
            .console_output
            .iter()
            .filter(|line| filter.is_empty() || line.to_lowercase().contains(&filter))
            .collect();
        let visible_line_count = matching_lines.len();
        let no_matching_lines = matching_lines.is_empty();
        let total_lines = self.console_output.len();
        ScrollArea::vertical()
            .id_salt("scrupulous-console-log")
            .stick_to_bottom(true)
            .max_height(log_height)
            .show(ui, move |ui| {
                for line in matching_lines {
                    let color = if line.starts_with("error:") {
                        Color32::from_rgb(220, 90, 80)
                    } else {
                        ui.visuals().text_color()
                    };
                    ui.label(
                        RichText::new((*line).as_str())
                            .font(FontId::monospace(12.5))
                            .color(color),
                    );
                }
                if no_matching_lines {
                    ui.label(
                        RichText::new(if total_lines == 0 {
                            "Console is ready. Type help to see commands."
                        } else {
                            "No output matches this filter."
                        })
                        .weak(),
                    );
                }
            });

        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{visible_line_count}/{total_lines} lines")).weak());
            ui.label(RichText::new("›").monospace().strong());
            let input_id = egui::Id::unique("scrupulous-console-input");
            let focused = ui.memory(|memory| memory.has_focus(input_id));
            let history_up = focused
                && ui.ctx().input_mut(|input| {
                    input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)
                });
            let history_down = focused
                && ui.ctx().input_mut(|input| {
                    input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)
                });
            let complete = focused
                && ui
                    .ctx()
                    .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Tab));
            let escape = focused
                && ui
                    .ctx()
                    .input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
            let clear_output = focused
                && ui
                    .ctx()
                    .input_mut(|input| input.consume_key(egui::Modifiers::CTRL, egui::Key::L));
            if clear_output {
                self.console_output.clear();
            }
            if history_up {
                self.console_history_up();
            } else if history_down {
                self.console_history_down();
            }
            if complete {
                self.complete_console_input();
            }
            if escape {
                if self.console_input.is_empty() {
                    self.console_open = false;
                } else {
                    self.console_input.clear();
                    self.console_history_position = None;
                }
            }
            let response = ui.add(
                TextEdit::singleline(&mut self.console_input)
                    .id(input_id)
                    .font(FontId::monospace(13.0))
                    .hint_text("help")
                    .desired_width(f32::INFINITY),
            );
            if history_up || history_down || complete || escape {
                let mut state =
                    egui::text_edit::TextEditState::load(ui.ctx(), input_id).unwrap_or_default();
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::one(
                        egui::text::CCursor::new(self.console_input.chars().count()),
                    )));
                state.store(ui.ctx(), input_id);
            }
            let submitted =
                response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            if response.changed() && !history_up && !history_down {
                self.console_history_position = None;
                self.console_history_draft = self.console_input.clone();
            }
            if submitted {
                let line = std::mem::take(&mut self.console_input);
                if !self.submit_console_line(&line, ui.ctx()) {
                    response.request_focus();
                }
            }
        });
    }

    fn submit_console_line(&mut self, line: &str, ctx: &egui::Context) -> bool {
        let line = line.trim();
        if line.is_empty() {
            return false;
        }
        self.console_history.push(line.to_owned());
        if self.console_history.len() > 100 {
            self.console_history.remove(0);
        }
        self.console_history_position = None;
        self.console_history_draft.clear();
        let commands = match split_console_commands(line) {
            Ok(commands) => commands,
            Err(error) => {
                self.console_write(format!("› {line}"));
                self.console_write(format!("error: {error}"));
                return false;
            }
        };
        let mut last_succeeded = true;
        let mut focus_editor = false;
        for (command, requires_success) in commands {
            self.console_write(format!("› {command}"));
            if requires_success && !last_succeeded {
                self.console_write("skipped: previous command failed.".into());
                focus_editor = false;
                continue;
            }
            let move_cursor = split_console_args(&command).is_ok_and(|args| {
                args.first()
                    .is_some_and(|name| name.eq_ignore_ascii_case("cursor"))
                    && args.len() > 1
            });
            match self.run_console_command(&command, ctx) {
                Ok(output) if !output.is_empty() => {
                    for line in output.lines() {
                        self.console_write(line.to_owned());
                    }
                    last_succeeded = true;
                    focus_editor = move_cursor;
                }
                Ok(_) => {
                    last_succeeded = true;
                    focus_editor = move_cursor;
                }
                Err(error) => {
                    self.console_write(format!("error: {error}"));
                    last_succeeded = false;
                    focus_editor = false;
                }
            }
        }
        focus_editor
    }

    fn console_write(&mut self, line: String) {
        if self.console_output.len() >= MAX_CONSOLE_LINES {
            let discard = self.console_output.len() + 1 - MAX_CONSOLE_LINES;
            self.console_output.drain(..discard);
        }
        self.console_output.push(line);
    }

    fn console_history_up(&mut self) {
        if self.console_history.is_empty() {
            return;
        }
        let position = match self.console_history_position {
            Some(position) => position.saturating_sub(1),
            None => {
                self.console_history_draft.clone_from(&self.console_input);
                self.console_history.len() - 1
            }
        };
        self.console_history_position = Some(position);
        self.console_input = self.console_history[position].clone();
    }

    fn console_history_down(&mut self) {
        let Some(position) = self.console_history_position else {
            return;
        };
        if position + 1 < self.console_history.len() {
            self.console_history_position = Some(position + 1);
            self.console_input = self.console_history[position + 1].clone();
        } else {
            self.console_history_position = None;
            self.console_input = std::mem::take(&mut self.console_history_draft);
        }
    }

    fn complete_console_input(&mut self) {
        let input = self.console_input.clone();
        let trimmed = input.trim_start();
        let start = input
            .rfind(char::is_whitespace)
            .map_or(input.len(), |index| index + 1);
        let raw_prefix = if input.ends_with(char::is_whitespace) {
            ""
        } else {
            &input[start..]
        };
        let prefix = raw_prefix.trim_matches(['"', '\'']);
        let options = if let Some((command, _)) = trimmed.split_once(char::is_whitespace) {
            let command = command.to_ascii_lowercase();
            let args = split_console_args(trimmed).unwrap_or_default();
            let at_new_arg = input.ends_with(char::is_whitespace);
            let paragraph_ids = || {
                self.session
                    .document
                    .paragraphs
                    .iter()
                    .map(|paragraph| paragraph.id.to_string())
                    .collect::<Vec<_>>()
            };
            let options: Vec<String> = match command.as_str() {
                "cursor" if args.len() == 1 || (args.len() == 2 && !at_new_arg) => paragraph_ids(),
                "cursor" if args.len() == 2 && at_new_arg => vec!["end".into()],
                "style" if args.len() == 1 || (args.len() == 2 && !at_new_arg) => paragraph_ids(),
                "style" if args.len() == 2 && at_new_arg => {
                    ["bold", "italic", "underline", "strike"]
                        .into_iter()
                        .map(str::to_owned)
                        .collect()
                }
                "style" if args.len() == 3 && at_new_arg => ["on", "off", "toggle"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
                "dual-dialogue" | "dual_dialogue"
                    if args.len() == 1 || (args.len() == 2 && !at_new_arg) =>
                {
                    self.session
                        .document
                        .paragraphs
                        .iter()
                        .filter(|paragraph| paragraph.kind == Element::Character)
                        .map(|paragraph| paragraph.id.to_string())
                        .collect()
                }
                "dual-dialogue" | "dual_dialogue" if args.len() == 2 && at_new_arg => {
                    ["on", "off", "toggle"]
                        .into_iter()
                        .map(str::to_owned)
                        .collect()
                }
                "set-cue-timing" | "set_cue_timing"
                    if args.len() == 1 || (args.len() == 2 && !at_new_arg) =>
                {
                    self.session
                        .document
                        .paragraphs
                        .iter()
                        .filter(|paragraph| paragraph.subtitle_timing.is_some())
                        .map(|paragraph| paragraph.id.to_string())
                        .collect()
                }
                "set-cue-timing" | "set_cue_timing" if args.len() == 2 && at_new_arg => {
                    vec!["off".into()]
                }
                "get" | "show" | "select" | "delete" | "merge"
                    if args.len() == 1 || (args.len() == 2 && !at_new_arg) =>
                {
                    paragraph_ids()
                }
                "set-text" | "set_text" | "set-kind" | "set_kind"
                    if args.len() == 1 && at_new_arg || args.len() == 2 && !at_new_arg =>
                {
                    paragraph_ids()
                }
                "delete-note" | "delete_note" | "resolve-note" | "resolve_note"
                    if args.len() == 1 || (args.len() == 2 && !at_new_arg) =>
                {
                    self.session
                        .document
                        .notes
                        .iter()
                        .map(|note| note.id.to_string())
                        .collect()
                }
                "delete-tag" | "delete_tag"
                    if args.len() == 1 || (args.len() == 2 && !at_new_arg) =>
                {
                    self.session
                        .document
                        .tags
                        .iter()
                        .map(|tag| tag.id.to_string())
                        .collect()
                }
                "restore-version" | "restore_version"
                    if args.len() == 1 || (args.len() == 2 && !at_new_arg) =>
                {
                    self.session
                        .document
                        .versions
                        .iter()
                        .map(|version| version.id.to_string())
                        .collect()
                }
                "move-scene" | "move_scene" if args.last().is_some_and(|arg| arg == "--before") => {
                    let mut scenes = self
                        .session
                        .document
                        .scenes()
                        .into_iter()
                        .map(|scene| scene.id.to_string())
                        .collect::<Vec<_>>();
                    scenes.push("end".into());
                    scenes
                }
                "move-scene" | "move_scene" if args.len() == 2 && at_new_arg => {
                    ["--before"].into_iter().map(str::to_owned).collect()
                }
                "move-scene" | "move_scene"
                    if args.len() == 1 || (args.len() == 2 && !at_new_arg) =>
                {
                    self.session
                        .document
                        .scenes()
                        .into_iter()
                        .map(|scene| scene.id.to_string())
                        .collect()
                }
                "view" => VIEW_NAMES.iter().map(|value| (*value).to_owned()).collect(),
                "theme" => ["light", "dark", "dark-with-light-page"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
                "split" if args.len() <= 1 => ["none", "vertical", "horizontal"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
                "toggle" => TOGGLE_NAMES
                    .iter()
                    .map(|value| (*value).to_owned())
                    .collect(),
                "new" => NEW_TYPES.iter().map(|value| (*value).to_owned()).collect(),
                "export" => EXPORT_EXTENSIONS
                    .iter()
                    .map(|value| (*value).to_owned())
                    .collect(),
                "help" | "commands" => CONSOLE_COMMANDS
                    .iter()
                    .map(|value| (*value).to_owned())
                    .collect(),
                "history" => ["--limit", "--clear"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
                "insert" => ELEMENT_NAMES
                    .iter()
                    .map(|value| (*value).to_owned())
                    .collect(),
                "set-kind" | "set_kind" if args.len() >= 3 => ELEMENT_NAMES
                    .iter()
                    .map(|value| (*value).to_owned())
                    .collect(),
                "scene-meta" | "scene_meta" if args.len() >= 2 => ["--synopsis", "--omitted"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
                "scenes" => ["--omitted", "--contains", "--json"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
                "characters" => ["--limit", "--json"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
                "stats" | "versions" | "cues" => {
                    ["--json"].into_iter().map(str::to_owned).collect()
                }
                "revisions" if args.len() <= 2 && args.first().is_none_or(|arg| arg != "add") => {
                    ["--json", "standard", "clear", "enable", "disable", "add"]
                        .into_iter()
                        .map(str::to_owned)
                        .collect()
                }
                "revisions"
                    if at_new_arg
                        && args.first().is_some_and(|arg| arg == "add")
                        && args.len() >= 3 =>
                {
                    ["--date", "--color"]
                        .into_iter()
                        .map(str::to_owned)
                        .collect()
                }
                "schedule" if args.len() == 1 => ["--json", "clear", "set-json"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
                "notes" | "tags" if args.last().is_some_and(|arg| arg == "--paragraph") => self
                    .session
                    .document
                    .paragraphs
                    .iter()
                    .map(|paragraph| paragraph.id.to_string())
                    .collect(),
                "tags" => ["--paragraph", "--json"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
                "title" if args.len() == 1 => ["show", "include", "set"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
                "title" if args.len() == 2 && args[1] == "set" => {
                    ["title", "credit", "author", "source", "date", "contact"]
                        .into_iter()
                        .map(str::to_owned)
                        .collect()
                }
                "title" if args.len() == 2 && args[1] == "include" => {
                    ["on", "off"].into_iter().map(str::to_owned).collect()
                }
                "insert-cue" | "insert_cue" if args.last().is_some_and(|arg| arg == "--after") => {
                    let mut ids = self
                        .session
                        .document
                        .paragraphs
                        .iter()
                        .map(|paragraph| paragraph.id.to_string())
                        .collect::<Vec<_>>();
                    ids.push("start".into());
                    ids
                }
                "insert-cue" | "insert_cue" if at_new_arg && args.len() >= 4 => {
                    vec!["--after".into()]
                }
                "notes" => ["--open", "--resolved", "--paragraph", "--json"]
                    .into_iter()
                    .map(str::to_owned)
                    .collect(),
                "list" if args.iter().any(|arg| arg == "--kind") => ELEMENT_NAMES
                    .iter()
                    .map(|value| (*value).to_owned())
                    .collect(),
                "list" => LIST_OPTIONS
                    .iter()
                    .map(|value| (*value).to_owned())
                    .collect(),
                "replace-all" | "replace_all" if args.iter().any(|arg| arg == "--element") => {
                    ELEMENT_NAMES
                        .iter()
                        .map(|value| (*value).to_owned())
                        .collect()
                }
                "replace-all" | "replace_all" if at_new_arg || prefix.starts_with('-') => {
                    ["--case", "--element"]
                        .into_iter()
                        .map(str::to_owned)
                        .collect()
                }
                _ => Vec::new(),
            };
            options
        } else {
            CONSOLE_COMMANDS
                .iter()
                .map(|value| (*value).to_owned())
                .collect()
        };
        let mut matches: Vec<_> = options
            .iter()
            .filter(|option| {
                option
                    .to_ascii_lowercase()
                    .starts_with(&prefix.to_ascii_lowercase())
            })
            .cloned()
            .collect();
        if matches.len() == 1 {
            let completion = matches.remove(0);
            let mut completed = input[..start].to_owned();
            if completion.chars().any(char::is_whitespace) {
                completed.push('"');
                completed.push_str(&completion.replace('"', "\\\""));
                completed.push('"');
            } else {
                completed.push_str(&completion);
            }
            completed.push(' ');
            self.console_input = completed;
            self.console_history_position = None;
            self.console_history_draft = self.console_input.clone();
        } else if matches.len() > 1 {
            self.console_write(format!("suggestions: {}", matches.join(" · ")));
        }
    }

    fn run_console_command(&mut self, line: &str, ctx: &egui::Context) -> Result<String, String> {
        if line.starts_with('{') {
            let command = serde_json::from_str::<Command>(line)
                .map_err(|error| format!("invalid command JSON: {error}"))?;
            return self.apply_console_engine_command(command);
        }

        let args = split_console_args(line)?;
        let Some(command) = args.first().map(|arg| arg.to_ascii_lowercase()) else {
            return Ok(String::new());
        };
        let rest = &args[1..];
        match command.as_str() {
            "help" => console_help(rest),
            "commands" => console_help(&[]),
            "clear" => {
                self.console_output.clear();
                Ok(String::new())
            }
            "status" => self.console_status(rest),
            "history" => self.console_history_list(rest),
            "view" => self.console_view(rest, ctx),
            "console" => self.console_visibility(rest),
            "toggle" => self.console_toggle(rest, ctx),
            "split" => self.console_split(rest, ctx),
            "zoom" => self.console_zoom(rest, ctx),
            "theme" => self.console_theme(rest, ctx),
            "list" => self.console_list(rest),
            "scenes" => self.console_scenes(rest),
            "characters" => self.console_characters(rest),
            "stats" => self.console_stats(rest),
            "notes" => self.console_notes(rest),
            "versions" => self.console_versions(rest),
            "cues" => self.console_cues(rest),
            "revisions" => self.console_revisions(rest),
            "schedule" => self.console_schedule(rest),
            "tags" => self.console_tags(rest),
            "get" | "show" => self.console_get(rest),
            "select" => self.console_select(rest),
            "find" | "search" => self.console_find(rest, ctx),
            "set-text" | "set_text" => self.console_set_text(rest),
            "set-kind" | "set_kind" => self.console_set_kind(rest),
            "style" => self.console_style(rest),
            "dual-dialogue" | "dual_dialogue" => self.console_dual_dialogue(rest),
            "insert" => self.console_insert(rest),
            "insert-cue" | "insert_cue" => self.console_insert_cue(rest),
            "normalize-cues" | "normalize_cues" => self.console_normalize_cues(rest),
            "set-cue-timing" | "set_cue_timing" => self.console_set_cue_timing(rest),
            "cursor" => self.console_cursor(rest, ctx),
            "merge" => self.console_merge(rest),
            "move-scene" | "move_scene" => self.console_move_scene(rest),
            "scene-meta" | "scene_meta" => self.console_scene_meta(rest),
            "delete" => self.console_delete(rest),
            "replace-all" | "replace_all" => self.console_replace_all(rest),
            "add-note" | "add_note" => self.console_add_note(rest),
            "add-tag" | "add_tag" => self.console_add_tag(rest),
            "delete-tag" | "delete_tag" => self.console_delete_tag(rest),
            "resolve-note" | "resolve_note" => self.console_resolve_note(rest),
            "delete-note" | "delete_note" => self.console_delete_note(rest),
            "set-goal" | "set_goal" => self.console_set_goal(rest),
            "set-paper" | "set_paper" => self.console_set_paper(rest),
            "number-scenes" | "number_scenes" => self.console_number_scenes(rest),
            "show-scene-numbers" | "show_scene_numbers" => self.console_show_scene_numbers(rest),
            "set-revision" | "set_revision" => self.console_set_revision(rest),
            "save-version" | "save_version" => self.console_save_version(rest),
            "restore-version" | "restore_version" => self.console_restore_version(rest),
            "title" => self.console_title(rest),
            "undo" => {
                if self.session.can_undo() {
                    self.run_menu_action(MenuAction::Undo, ctx);
                    Ok("Undid the last change.".into())
                } else {
                    Err("nothing to undo".into())
                }
            }
            "redo" => {
                if self.session.can_redo() {
                    self.run_menu_action(MenuAction::Redo, ctx);
                    Ok("Redid the last change.".into())
                } else {
                    Err("nothing to redo".into())
                }
            }
            "save" => {
                if rest.iter().any(|arg| arg != "--as") {
                    return Err("usage: save [--as]".into());
                }
                self.file_action = Some(if rest.iter().any(|arg| arg == "--as") {
                    FileAction::SaveAs
                } else if self.has_document() {
                    FileAction::Save
                } else {
                    FileAction::SaveProject
                });
                Ok("Save requested.".into())
            }
            "open" => {
                if !rest.is_empty() {
                    return Err("usage: open".into());
                }
                self.file_action = Some(FileAction::Open);
                Ok("Opening the document picker.".into())
            }
            "open-project" => {
                if !rest.is_empty() {
                    return Err("usage: open-project".into());
                }
                self.file_action = Some(FileAction::OpenProject);
                Ok("Opening the project picker.".into())
            }
            "close" => {
                if !rest.is_empty() {
                    return Err("usage: close".into());
                }
                if !self.has_document() {
                    return Err("no document is open".into());
                }
                self.file_action = Some(FileAction::CloseDocument);
                Ok("Close requested.".into())
            }
            "new" => {
                let action = match rest {
                    [] => FileAction::New,
                    [kind] if kind.eq_ignore_ascii_case("screenplay") => FileAction::New,
                    [kind] if kind.eq_ignore_ascii_case("novel") => FileAction::NewNovel,
                    [kind]
                        if kind.eq_ignore_ascii_case("academic")
                            || kind.eq_ignore_ascii_case("academic-writing") =>
                    {
                        FileAction::NewAcademicWriting
                    }
                    [kind] if kind.eq_ignore_ascii_case("sitcom") => FileAction::NewMultiCamSitcom,
                    [kind] if kind.eq_ignore_ascii_case("storyboard") => FileAction::NewStoryboard,
                    [kind] if kind.eq_ignore_ascii_case("pitch-deck") => FileAction::NewPitchDeck,
                    [kind] if kind.eq_ignore_ascii_case("subtitles") => FileAction::NewSubtitles,
                    _ => {
                        return Err("usage: new [screenplay|novel|academic|sitcom|storyboard|pitch-deck|subtitles]".into());
                    }
                };
                self.file_action = Some(action);
                Ok("New document requested.".into())
            }
            "save-project" => {
                if !rest.is_empty() {
                    return Err("usage: save-project".into());
                }
                self.file_action = Some(FileAction::SaveProject);
                Ok("Project save requested.".into())
            }
            "export" => self.console_export(rest),
            "about" => {
                if !rest.is_empty() {
                    return Err("usage: about".into());
                }
                self.run_menu_action(MenuAction::About, ctx);
                Ok("About window opened.".into())
            }
            "quit" | "exit" => {
                if !rest.is_empty() {
                    return Err("usage: quit".into());
                }
                self.file_action = Some(FileAction::Quit);
                Ok("Quit requested.".into())
            }
            "command" => {
                let json = line
                    .strip_prefix(args[0].as_str())
                    .unwrap_or_default()
                    .trim_start();
                let command = serde_json::from_str::<Command>(json)
                    .map_err(|error| format!("invalid command JSON: {error}"))?;
                self.apply_console_engine_command(command)
            }
            _ => Err(format!(
                "unknown command '{command}'. Type help for a list."
            )),
        }
    }

    fn apply_console_engine_command(&mut self, command: Command) -> Result<String, String> {
        if !self.has_document() {
            return Err("open a document before using document commands".into());
        }
        let previous_error = self.error.take();
        self.command(command);
        let command_error = self.error.take();
        self.error = previous_error;
        if let Some(error) = command_error {
            Err(error)
        } else {
            Ok("Command applied.".into())
        }
    }

    fn console_status(&self, args: &[String]) -> Result<String, String> {
        if args.len() > 1 || args.first().is_some_and(|arg| arg != "--json") {
            return Err("usage: status [--json]".into());
        }
        let json = args.first().is_some_and(|arg| arg == "--json");
        if !self.has_document() {
            return Ok(if json {
                serde_json::json!({ "open": false, "view": view_name(self.view) }).to_string()
            } else {
                format!("No document open · view: {}", view_name(self.view))
            });
        }
        let document = &self.session.document;
        let title = document.title_page.title.trim();
        let title = if title.is_empty() { "Untitled" } else { title };
        let path = self
            .session
            .path
            .as_ref()
            .map_or_else(|| "unsaved".to_owned(), |path| path.display().to_string());
        if json {
            Ok(serde_json::json!({
                "open": true,
                "title": title,
                "kind": document.kind.label(),
                "dirty": self.unsaved(),
                "path": path,
                "paragraphs": document.paragraphs.len(),
                "selected": self.session.selected,
                "view": view_name(self.view),
                "zoom_percent": (self.zoom * 100.0).round(),
                "split": split_name(self.split_view),
                "cursor": self.session.cursor_position(),
            })
            .to_string())
        } else {
            Ok(format!(
                "{title} · {} · {} · {} paragraphs · selected ID {} · view: {} · zoom {:.0}% · split: {} · {path}",
                document.kind.label(),
                if self.unsaved() { "modified" } else { "saved" },
                document.paragraphs.len(),
                self.session.selected,
                view_name(self.view),
                self.zoom * 100.0,
                split_name(self.split_view),
            ))
        }
    }

    fn console_stats(&self, args: &[String]) -> Result<String, String> {
        if args.len() > 1 || args.first().is_some_and(|arg| arg != "--json") {
            return Err("usage: stats [--json]".into());
        }
        if !self.has_document() {
            return Err("no document is open".into());
        }
        let document = &self.session.document;
        let scenes = document.scenes();
        let characters = document.characters();
        let open_notes = document.notes.iter().filter(|note| !note.resolved).count();
        let resolved_notes = document.notes.len() - open_notes;
        let title = document.title_page.title.trim();
        let title = if title.is_empty() { "Untitled" } else { title };
        if args.first().is_some_and(|arg| arg == "--json") {
            return Ok(serde_json::json!({
                "title": title,
                "kind": document.kind.label(),
                "dirty": self.unsaved(),
                "paragraphs": document.paragraphs.len(),
                "words": document.word_count(),
                "scenes": scenes.len(),
                "characters": characters.len(),
                "open_notes": open_notes,
                "resolved_notes": resolved_notes,
                "versions": document.versions.len(),
                "tags": document.tags.len(),
                "page_goal": document.page_goal,
                "selected": self.session.selected,
            })
            .to_string());
        }
        Ok(format!(
            "{title} · {} · {} words · {} paragraphs · {} scenes · {} characters · {} open / {} resolved notes · {} versions · {} tags · goal {} pages · selected ID {}",
            document.kind.label(),
            document.word_count(),
            document.paragraphs.len(),
            scenes.len(),
            characters.len(),
            open_notes,
            resolved_notes,
            document.versions.len(),
            document.tags.len(),
            document.page_goal,
            self.session.selected,
        ))
    }

    fn console_scenes(&self, args: &[String]) -> Result<String, String> {
        if !self.has_document() {
            return Err("no document is open".into());
        }
        let mut omitted_only = false;
        let mut contains = None;
        let mut json = false;
        let mut index = 0;
        while index < args.len() {
            match args[index].as_str() {
                "--omitted" => {
                    omitted_only = true;
                    index += 1;
                }
                "--contains" => {
                    contains = Some(
                        args.get(index + 1)
                            .ok_or_else(|| "--contains requires text".to_owned())?
                            .to_lowercase(),
                    );
                    index += 2;
                }
                "--json" => {
                    json = true;
                    index += 1;
                }
                option => return Err(format!("unknown scenes option '{option}'")),
            }
        }
        let scenes: Vec<_> = self
            .session
            .document
            .scenes()
            .into_iter()
            .filter(|scene| !omitted_only || scene.omitted)
            .filter(|scene| {
                contains.as_ref().is_none_or(|query| {
                    scene.heading.to_lowercase().contains(query)
                        || scene.synopsis.to_lowercase().contains(query)
                        || scene
                            .characters
                            .iter()
                            .any(|name| name.to_lowercase().contains(query))
                })
            })
            .collect();
        if json {
            return serde_json::to_string_pretty(&scenes).map_err(|error| error.to_string());
        }
        if scenes.is_empty() {
            return Ok("No matching scenes.".into());
        }
        Ok(format!(
            "NO.\tID\tWORDS\tSCENE\tCHARACTERS\n{}",
            scenes
                .iter()
                .map(|scene| format!(
                    "{}\t{}\t{}\t{}{}\t{}",
                    scene.number,
                    scene.id,
                    scene.word_count,
                    if scene.omitted { "[OMITTED] " } else { "" },
                    scene.heading.replace('\n', " "),
                    scene.characters.join(", "),
                ))
                .collect::<Vec<_>>()
                .join("\n")
        ))
    }

    fn console_characters(&self, args: &[String]) -> Result<String, String> {
        if !self.has_document() {
            return Err("no document is open".into());
        }
        let mut limit = usize::MAX;
        let mut json = false;
        let mut index = 0;
        while index < args.len() {
            match args[index].as_str() {
                "--limit" => {
                    let value = args
                        .get(index + 1)
                        .ok_or_else(|| "--limit requires a number".to_owned())?;
                    limit = value
                        .parse::<usize>()
                        .map_err(|_| format!("invalid limit '{value}'"))?;
                    index += 2;
                }
                "--json" => {
                    json = true;
                    index += 1;
                }
                option => return Err(format!("unknown characters option '{option}'")),
            }
        }
        let characters = self.session.document.characters();
        if json {
            return serde_json::to_string_pretty(&characters).map_err(|error| error.to_string());
        }
        let mut rows: Vec<_> = characters.into_iter().collect();
        rows.sort_by(|(name_a, stats_a), (name_b, stats_b)| {
            stats_b
                .dialogue_words
                .cmp(&stats_a.dialogue_words)
                .then_with(|| name_a.cmp(name_b))
        });
        rows.truncate(limit);
        if rows.is_empty() {
            return Ok("No characters found.".into());
        }
        Ok(format!(
            "CHARACTER\tCUES\tDIALOGUE WORDS\tSCENES\n{}",
            rows.iter()
                .map(|(name, stats)| format!(
                    "{name}\t{}\t{}\t{}",
                    stats.cues, stats.dialogue_words, stats.scenes
                ))
                .collect::<Vec<_>>()
                .join("\n")
        ))
    }

    fn console_notes(&self, args: &[String]) -> Result<String, String> {
        if !self.has_document() {
            return Err("no document is open".into());
        }
        let mut resolved = None;
        let mut paragraph = None;
        let mut json = false;
        let mut index = 0;
        while index < args.len() {
            match args[index].as_str() {
                "--open" => {
                    resolved = Some(false);
                    index += 1;
                }
                "--resolved" => {
                    resolved = Some(true);
                    index += 1;
                }
                "--paragraph" => {
                    paragraph = Some(parse_id(
                        args.get(index + 1)
                            .ok_or_else(|| "--paragraph requires an ID".to_owned())?,
                    )?);
                    index += 2;
                }
                "--json" => {
                    json = true;
                    index += 1;
                }
                option => return Err(format!("unknown notes option '{option}'")),
            }
        }
        let notes: Vec<_> = self
            .session
            .document
            .notes
            .iter()
            .filter(|note| resolved.is_none_or(|value| note.resolved == value))
            .filter(|note| paragraph.is_none_or(|id| note.paragraph == id))
            .collect();
        if json {
            return serde_json::to_string_pretty(&notes).map_err(|error| error.to_string());
        }
        if notes.is_empty() {
            return Ok("No matching notes.".into());
        }
        Ok(format!(
            "NOTE\tPARAGRAPH\tSTATE\tTEXT\n{}",
            notes
                .iter()
                .map(|note| format!(
                    "{}\t{}\t{}\t{}",
                    note.id,
                    note.paragraph,
                    if note.resolved { "resolved" } else { "open" },
                    note.text.replace('\n', "\\n")
                ))
                .collect::<Vec<_>>()
                .join("\n")
        ))
    }

    fn console_versions(&self, args: &[String]) -> Result<String, String> {
        if !self.has_document() {
            return Err("no document is open".into());
        }
        if args.len() > 1 || args.first().is_some_and(|arg| arg != "--json") {
            return Err("usage: versions [--json]".into());
        }
        let versions = &self.session.document.versions;
        if args.first().is_some_and(|arg| arg == "--json") {
            let versions: Vec<_> = versions
                .iter()
                .map(|version| {
                    serde_json::json!({
                        "id": version.id,
                        "name": version.name,
                        "timestamp": version.timestamp,
                    })
                })
                .collect();
            return serde_json::to_string_pretty(&versions).map_err(|error| error.to_string());
        }
        if versions.is_empty() {
            return Ok("No saved versions.".into());
        }
        Ok(format!(
            "ID\tNAME\tSAVED\n{}",
            versions
                .iter()
                .map(|version| format!(
                    "{}\t{}\t{}",
                    version.id,
                    version.name,
                    version.timestamp.as_deref().unwrap_or("unknown")
                ))
                .collect::<Vec<_>>()
                .join("\n")
        ))
    }

    fn console_cues(&self, args: &[String]) -> Result<String, String> {
        if !self.has_document() {
            return Err("no document is open".into());
        }
        if args.len() > 1 || args.first().is_some_and(|arg| arg != "--json") {
            return Err("usage: cues [--json]".into());
        }
        let cues: Vec<_> = self
            .session
            .document
            .paragraphs
            .iter()
            .filter_map(|paragraph| {
                paragraph.subtitle_timing.map(|timing| {
                    (
                        paragraph.id,
                        timing.start_ms,
                        timing.end_ms,
                        paragraph.text.clone(),
                    )
                })
            })
            .collect();
        if args.first().is_some_and(|arg| arg == "--json") {
            let cues: Vec<_> = cues
                .iter()
                .map(|(id, start_ms, end_ms, text)| {
                    serde_json::json!({
                        "id": id,
                        "start_ms": start_ms,
                        "end_ms": end_ms,
                        "text": text,
                    })
                })
                .collect();
            return serde_json::to_string_pretty(&cues).map_err(|error| error.to_string());
        }
        if cues.is_empty() {
            return Ok("No timed subtitle cues.".into());
        }
        Ok(format!(
            "ID\tSTART MS\tEND MS\tTEXT\n{}",
            cues.iter()
                .map(|(id, start_ms, end_ms, text)| format!(
                    "{id}\t{start_ms}\t{end_ms}\t{}",
                    text.replace('\n', "\\n")
                ))
                .collect::<Vec<_>>()
                .join("\n")
        ))
    }

    fn console_revisions(&mut self, args: &[String]) -> Result<String, String> {
        if !self.has_document() {
            return Err("no document is open".into());
        }
        match args.first().map(String::as_str) {
            Some("standard") if args.len() == 1 => {
                return self.apply_console_engine_command(Command::StandardRevisions);
            }
            Some("clear") if args.len() == 1 => {
                return self.apply_console_engine_command(Command::ClearRevisions);
            }
            Some("enable") | Some("disable") if args.len() == 1 => {
                return self.apply_console_engine_command(Command::SetRevisionMode {
                    enabled: args[0] == "enable",
                });
            }
            Some("add") => {
                let mut name = Vec::new();
                let mut date = String::new();
                let mut color = Color::default();
                let mut index = 1;
                while index < args.len() {
                    match args[index].as_str() {
                        "--date" => {
                            date = args
                                .get(index + 1)
                                .ok_or_else(|| "--date requires a value".to_owned())?
                                .clone();
                            index += 2;
                        }
                        "--color" => {
                            color = parse_console_color(
                                args.get(index + 1)
                                    .ok_or_else(|| "--color requires a value".to_owned())?,
                            )?;
                            index += 2;
                        }
                        value if value.starts_with("--") => {
                            return Err(format!("unknown revisions option '{value}'"));
                        }
                        value => {
                            name.push(value.to_owned());
                            index += 1;
                        }
                    }
                }
                if name.is_empty() {
                    return Err(
                        "usage: revisions add <NAME...> [--date DATE] [--color #RRGGBB]".into(),
                    );
                }
                return self.apply_console_engine_command(Command::AddRevision {
                    name: name.join(" "),
                    color,
                    date,
                });
            }
            _ => {}
        }
        if args.len() > 1 || args.first().is_some_and(|arg| arg != "--json") {
            return Err("usage: revisions [--json]|standard|clear|enable|disable|add <NAME...> [--date DATE] [--color #RRGGBB]".into());
        }
        let document = &self.session.document;
        if args.first().is_some_and(|arg| arg == "--json") {
            let rows: Vec<_> = document
                .revisions
                .iter()
                .map(|revision| {
                    serde_json::json!({
                        "id": revision.id,
                        "name": revision.name,
                        "date": revision.date,
                        "active": document.active_revision == Some(revision.id),
                        "full_draft": revision.full_draft,
                    })
                })
                .collect();
            return serde_json::to_string_pretty(&rows).map_err(|error| error.to_string());
        }
        if document.revisions.is_empty() {
            return Ok("No revision sets.".into());
        }
        Ok(format!(
            "ID\tACTIVE\tNAME\tDATE\tFULL DRAFT\n{}",
            document
                .revisions
                .iter()
                .map(|revision| format!(
                    "{}\t{}\t{}\t{}\t{}",
                    revision.id,
                    if document.active_revision == Some(revision.id) {
                        "*"
                    } else {
                        ""
                    },
                    revision.name,
                    revision.date,
                    revision.full_draft
                ))
                .collect::<Vec<_>>()
                .join("\n")
        ))
    }

    fn console_schedule(&mut self, args: &[String]) -> Result<String, String> {
        if !self.has_document() {
            return Err("no document is open".into());
        }
        if args.len() == 1 && args[0] == "clear" {
            return self.apply_console_engine_command(Command::SetSchedule { rows: Vec::new() });
        }
        if args.len() == 2 && args[0] == "set-json" {
            let rows = serde_json::from_str::<Vec<ScheduleEntry>>(&args[1])
                .map_err(|error| format!("invalid schedule JSON: {error}"))?;
            return self.apply_console_engine_command(Command::SetSchedule { rows });
        }
        if args.len() > 1 || args.first().is_some_and(|arg| arg != "--json") {
            return Err("usage: schedule [--json]|clear|set-json '<JSON_ARRAY>'".into());
        }
        let rows = &self.session.document.schedule;
        if args.first().is_some_and(|arg| arg == "--json") {
            return serde_json::to_string_pretty(rows).map_err(|error| error.to_string());
        }
        if rows.is_empty() {
            return Ok("Production schedule is empty.".into());
        }
        Ok(format!(
            "DAY\tTYPE\tITEM\tMINUTES\n{}",
            rows.iter()
                .map(|row| match row {
                    ScheduleEntry::Scene {
                        scene,
                        day,
                        minutes,
                    } => format!("{day}\tScene\tID {scene}\t{minutes}"),
                    ScheduleEntry::Break {
                        label,
                        day,
                        minutes,
                    } => format!("{day}\tBreak\t{label}\t{minutes}"),
                })
                .collect::<Vec<_>>()
                .join("\n")
        ))
    }

    fn console_tags(&self, args: &[String]) -> Result<String, String> {
        if !self.has_document() {
            return Err("no document is open".into());
        }
        let mut paragraph = None;
        let mut json = false;
        let mut index = 0;
        while index < args.len() {
            match args[index].as_str() {
                "--paragraph" => {
                    paragraph = Some(parse_id(
                        args.get(index + 1)
                            .ok_or_else(|| "--paragraph requires an ID".to_owned())?,
                    )?);
                    index += 2;
                }
                "--json" => {
                    json = true;
                    index += 1;
                }
                option => return Err(format!("unknown tags option '{option}'")),
            }
        }
        let tags: Vec<_> = self
            .session
            .document
            .tags
            .iter()
            .filter(|tag| paragraph.is_none_or(|id| tag.paragraph == id))
            .collect();
        if json {
            return serde_json::to_string_pretty(&tags).map_err(|error| error.to_string());
        }
        if tags.is_empty() {
            return Ok("No matching tags.".into());
        }
        Ok(format!(
            "TAG ID\tPARAGRAPH\tCATEGORY\tITEM\n{}",
            tags.iter()
                .map(|tag| format!(
                    "{}\t{}\t{}\t{}",
                    tag.id, tag.paragraph, tag.category, tag.item
                ))
                .collect::<Vec<_>>()
                .join("\n")
        ))
    }

    fn console_view(&mut self, args: &[String], ctx: &egui::Context) -> Result<String, String> {
        if args.is_empty() {
            return Ok(format!("Current view: {}", view_name(self.view)));
        }
        if args.len() != 1 {
            return Err("usage: view [home|projects|writing|pages|subtitle-editor|transcription-library|cards|board|scene-mapping|reports|title-page|schedule]".into());
        }
        let view = parse_view(&args[0]).ok_or_else(|| {
            format!(
                "unknown view '{}'; type help view for available views",
                args[0]
            )
        })?;
        if !matches!(
            view,
            View::Home | View::Projects | View::TranscriptionLibrary
        ) && !self.has_document()
        {
            return Err("open a document before switching to that view".into());
        }
        self.run_menu_action(MenuAction::View(view), ctx);
        Ok(format!("View set to {}.", view_name(view)))
    }

    fn console_history_list(&mut self, args: &[String]) -> Result<String, String> {
        if args.len() == 1 && args[0] == "--clear" {
            self.console_history.clear();
            self.console_history_position = None;
            self.console_history_draft.clear();
            return Ok("Command history cleared.".into());
        }
        if args.len() > 2 || (!args.is_empty() && args[0] != "--limit") {
            return Err("usage: history [--limit N|--clear]".into());
        }
        let limit = if args.is_empty() {
            20
        } else {
            args.get(1)
                .ok_or_else(|| "--limit requires a number".to_owned())?
                .parse::<usize>()
                .map_err(|_| "--limit requires a positive number".to_owned())?
                .max(1)
        };
        let end = self.console_history.len().saturating_sub(1);
        let start = end.saturating_sub(limit);
        let lines = self.console_history[start..end]
            .iter()
            .enumerate()
            .map(|(index, command)| format!("{}  {command}", start + index + 1))
            .collect::<Vec<_>>();
        Ok(if lines.is_empty() {
            "No previous commands.".into()
        } else {
            lines.join("\n")
        })
    }

    fn console_toggle(&mut self, args: &[String], ctx: &egui::Context) -> Result<String, String> {
        if !(1..=2).contains(&args.len()) {
            return Err("usage: toggle <feature> [on|off|toggle]".into());
        }
        let action = match normalize_name(&args[0]).as_str() {
            "console" => MenuAction::Toggle(MenuToggle::Console),
            "inspector" => MenuAction::Toggle(MenuToggle::Inspector),
            "ai" | "aiworkstation" => MenuAction::Toggle(MenuToggle::AiWorkstation),
            "timeline" | "outlinertimeline" => MenuAction::Toggle(MenuToggle::OutlinerToolbar),
            "ruler" => MenuAction::Toggle(MenuToggle::Ruler),
            "invisibles" => MenuAction::Toggle(MenuToggle::Invisibles),
            "focus" | "focusmode" => MenuAction::Toggle(MenuToggle::FocusMode),
            "typewriter" => MenuAction::Toggle(MenuToggle::Typewriter),
            "soundscapes" => MenuAction::Toggle(MenuToggle::Soundscapes),
            "gridsnap" => MenuAction::Toggle(MenuToggle::GridSnap),
            "spelling" => MenuAction::Toggle(MenuToggle::Spelling),
            "grammar" => MenuAction::Toggle(MenuToggle::Grammar),
            _ => return Err(format!("unknown feature '{}'; type help toggle", args[0])),
        };
        let state = self.menu_action_state(action, ctx);
        if !state.enabled {
            return Err(format!("{} is unavailable in the current view", args[0]));
        }
        let desired = match args.get(1).map(String::as_str) {
            None | Some("toggle") => !state.checked,
            Some(value)
                if value.eq_ignore_ascii_case("on") || value.eq_ignore_ascii_case("show") =>
            {
                true
            }
            Some(value)
                if value.eq_ignore_ascii_case("off") || value.eq_ignore_ascii_case("hide") =>
            {
                false
            }
            Some(_) => return Err("usage: toggle <feature> [on|off|toggle]".into()),
        };
        if desired != state.checked {
            self.run_menu_action(action, ctx);
        }
        Ok(format!(
            "{} {}.",
            args[0],
            if desired { "enabled" } else { "disabled" }
        ))
    }

    fn console_split(&mut self, args: &[String], ctx: &egui::Context) -> Result<String, String> {
        if !self.has_document() {
            return Err("open a document before changing split view".into());
        }
        if args.len() == 2 {
            let id = parse_id(&args[0])?;
            let offset = args[1]
                .parse::<usize>()
                .map_err(|_| format!("invalid character offset '{}'", args[1]))?;
            return self.apply_console_engine_command(Command::Split { id, offset });
        }
        if args.len() != 1 {
            return Err("usage: split <none|vertical|horizontal> | split <ID> <OFFSET>".into());
        }
        let split = match normalize_name(&args[0]).as_str() {
            "none" | "off" => SplitView::None,
            "vertical" | "columns" => SplitView::Vertical,
            "horizontal" | "rows" => SplitView::Horizontal,
            _ => {
                return Err("usage: split <none|vertical|horizontal> | split <ID> <OFFSET>".into());
            }
        };
        self.run_menu_action(MenuAction::Split(split), ctx);
        Ok(format!("Split view: {}.", args[0]))
    }

    fn console_zoom(&mut self, args: &[String], ctx: &egui::Context) -> Result<String, String> {
        if args.is_empty() {
            return Ok(format!("Zoom: {:.0}%", self.zoom * 100.0));
        }
        if args.len() != 1 {
            return Err("usage: zoom [in|out|fit|reset|PERCENT]".into());
        }
        match normalize_name(&args[0]).as_str() {
            "in" => {
                self.zoom = (self.zoom * 1.1).clamp(0.25, 3.0);
                self.fit_page_width = false;
            }
            "out" => {
                self.zoom = (self.zoom / 1.1).clamp(0.25, 3.0);
                self.fit_page_width = false;
            }
            "fit" => self.fit_page_width = true,
            "reset" => {
                self.zoom = 1.0;
                self.fit_page_width = false;
            }
            _ => {
                let value = args[0].trim_end_matches('%');
                let mut zoom = value
                    .parse::<f32>()
                    .map_err(|_| "zoom expects in, out, fit, reset, or a percentage".to_owned())?;
                if args[0].ends_with('%') || zoom > 3.0 {
                    zoom /= 100.0;
                }
                if !(0.25..=3.0).contains(&zoom) {
                    return Err("zoom must be between 25% and 300%".into());
                }
                self.zoom = zoom;
                self.fit_page_width = false;
            }
        }
        ctx.request_repaint();
        Ok(if self.fit_page_width {
            "Zoom set to fit page width.".into()
        } else {
            format!("Zoom set to {:.0}%.", self.zoom * 100.0)
        })
    }

    fn console_theme(&mut self, args: &[String], ctx: &egui::Context) -> Result<String, String> {
        if args.is_empty() {
            return Ok(format!("App appearance: {}", self.theme_mode.label()));
        }
        if args.len() != 1 {
            return Err("usage: theme [light|dark|dark-with-light-page]".into());
        }
        let mode = match normalize_name(&args[0]).as_str() {
            "light" => ThemeMode::Light,
            "dark" => ThemeMode::Dark,
            "darkwithlightpage" | "darklightpage" => ThemeMode::DarkWithLightPage,
            _ => return Err("usage: theme [light|dark|dark-with-light-page]".into()),
        };
        self.set_theme_mode(ctx, mode);
        Ok(format!("App appearance set to {}.", mode.label()))
    }

    fn console_find(&mut self, args: &[String], ctx: &egui::Context) -> Result<String, String> {
        if !self.has_document() && self.view != View::TranscriptionLibrary {
            return Err("open a document before searching".into());
        }
        let match_case = args.first().is_some_and(|arg| arg == "--case");
        let query = if match_case { &args[1..] } else { args };
        if query.is_empty() {
            return Err("usage: find [--case] <text...>".into());
        }
        let query = query.join(" ");
        if self.view == View::TranscriptionLibrary {
            self.set_transcription_search_query(query.clone());
            ctx.request_repaint();
            return Ok(format!("Transcription Library search opened for: {query}"));
        }
        self.query = query.clone();
        self.match_case = match_case;
        self.search_index = 0;
        self.find_open = true;
        Ok(format!("Find opened for: {query}"))
    }

    fn console_replace_all(&mut self, args: &[String]) -> Result<String, String> {
        if !self.has_document() {
            return Err("open a document before replacing text".into());
        }
        let mut match_case = false;
        let mut element_name = None;
        let mut values = Vec::new();
        let mut index = 0;
        while index < args.len() {
            match args[index].as_str() {
                "--case" => {
                    match_case = true;
                    index += 1;
                }
                "--element" => {
                    let name = args
                        .get(index + 1)
                        .ok_or_else(|| "--element requires a name".to_owned())?;
                    element_name = Some(name.clone());
                    index += 2;
                }
                value => {
                    values.push(value.to_owned());
                    index += 1;
                }
            }
        }
        if values.len() != 2 {
            return Err(
                "usage: replace-all [--case] [--element NAME] <query> <replacement>".into(),
            );
        }
        self.apply_console_engine_command(Command::ReplaceAll {
            query: values.remove(0),
            replacement: values.remove(0),
            match_case,
            element_name,
        })
    }

    fn console_add_note(&mut self, args: &[String]) -> Result<String, String> {
        if args.len() < 2 {
            return Err("usage: add-note <PARAGRAPH_ID> <text...>".into());
        }
        let paragraph = parse_id(&args[0])?;
        self.apply_console_engine_command(Command::AddNote {
            paragraph,
            text: args[1..].join(" "),
        })
    }

    fn console_add_tag(&mut self, args: &[String]) -> Result<String, String> {
        if args.len() < 3 {
            return Err("usage: add-tag <PARAGRAPH_ID> <CATEGORY> <ITEM...>".into());
        }
        let paragraph = parse_id(&args[0])?;
        self.apply_console_engine_command(Command::AddTag {
            paragraph,
            category: args[1].clone(),
            item: args[2..].join(" "),
        })
    }

    fn console_delete_tag(&mut self, args: &[String]) -> Result<String, String> {
        let id = parse_one_id(args, "delete-tag <TAG_ID>")?;
        self.apply_console_engine_command(Command::DeleteTag { id })
    }

    fn console_insert_cue(&mut self, args: &[String]) -> Result<String, String> {
        if !self.has_document() {
            return Err("open a document before inserting a subtitle cue".into());
        }
        if args.len() < 3 {
            return Err(
                "usage: insert-cue <START_MS> <END_MS> <TEXT...> [--after <ID|start>]".into(),
            );
        }
        let start_ms = args[0]
            .parse::<u64>()
            .map_err(|_| format!("invalid start time '{}'", args[0]))?;
        let end_ms = args[1]
            .parse::<u64>()
            .map_err(|_| format!("invalid end time '{}'", args[1]))?;
        let mut text = Vec::new();
        let mut after = Some(self.session.selected);
        let mut index = 2;
        while index < args.len() {
            if args[index] == "--after" {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| "--after requires an ID or start".to_owned())?;
                after = if value.eq_ignore_ascii_case("start") || value == "null" {
                    None
                } else {
                    Some(parse_id(value)?)
                };
                index += 2;
            } else {
                text.push(args[index].clone());
                index += 1;
            }
        }
        if text.is_empty() {
            return Err("insert-cue requires subtitle text".into());
        }
        self.apply_console_engine_command(Command::InsertSubtitleCue {
            after,
            start_ms,
            end_ms,
            text: text.join(" "),
        })
    }

    fn console_normalize_cues(&mut self, args: &[String]) -> Result<String, String> {
        if !args.is_empty() {
            return Err("usage: normalize-cues".into());
        }
        self.apply_console_engine_command(Command::NormalizeSubtitleCues)
    }

    fn console_resolve_note(&mut self, args: &[String]) -> Result<String, String> {
        if !self.has_document() {
            return Err("no document is open".into());
        }
        if !(1..=2).contains(&args.len()) {
            return Err("usage: resolve-note <NOTE_ID> [on|off]".into());
        }
        let id = parse_id(&args[0])?;
        let (text, current) = self
            .session
            .document
            .notes
            .iter()
            .find(|note| note.id == id)
            .map(|note| (note.text.clone(), note.resolved))
            .ok_or_else(|| format!("note {id} does not exist"))?;
        let resolved = match args.get(1).map(String::as_str) {
            None => !current,
            Some("on") | Some("true") => true,
            Some("off") | Some("false") => false,
            Some(_) => return Err("usage: resolve-note <NOTE_ID> [on|off]".into()),
        };
        self.apply_console_engine_command(Command::UpdateNote { id, text, resolved })?;
        Ok(format!(
            "Note {id} {}.",
            if resolved { "resolved" } else { "reopened" }
        ))
    }

    fn console_delete_note(&mut self, args: &[String]) -> Result<String, String> {
        let id = parse_one_id(args, "delete-note <NOTE_ID>")?;
        self.apply_console_engine_command(Command::DeleteNote { id })
    }

    fn console_set_goal(&mut self, args: &[String]) -> Result<String, String> {
        if args.len() != 1 {
            return Err("usage: set-goal <PAGES>".into());
        }
        let pages = args[0]
            .parse::<usize>()
            .map_err(|_| "page goal must be a positive number".to_owned())?;
        self.apply_console_engine_command(Command::SetGoal { pages })
    }

    fn console_set_paper(&mut self, args: &[String]) -> Result<String, String> {
        if args.len() != 1 {
            return Err("usage: set-paper <letter|a4|legal|a5|b5>".into());
        }
        let paper = match normalize_name(&args[0]).as_str() {
            "letter" => Paper::Letter,
            "a4" => Paper::A4,
            "legal" => Paper::Legal,
            "a5" => Paper::A5,
            "b5" => Paper::B5,
            _ => return Err("usage: set-paper <letter|a4|legal|a5|b5>".into()),
        };
        self.apply_console_engine_command(Command::SetPaper { paper })
    }

    fn console_number_scenes(&mut self, args: &[String]) -> Result<String, String> {
        let locked = parse_optional_switch(args, true, "number-scenes [on|off]")?;
        self.apply_console_engine_command(Command::NumberScenes { locked })
    }

    fn console_show_scene_numbers(&mut self, args: &[String]) -> Result<String, String> {
        let show = parse_optional_switch(args, true, "show-scene-numbers [on|off]")?;
        self.apply_console_engine_command(Command::ShowSceneNumbers { show })
    }

    fn console_set_revision(&mut self, args: &[String]) -> Result<String, String> {
        if args.len() != 1 {
            return Err("usage: set-revision <ID|off>".into());
        }
        let id = if args[0].eq_ignore_ascii_case("off") {
            None
        } else {
            Some(parse_id(&args[0])?)
        };
        self.apply_console_engine_command(Command::SetRevision { id })
    }

    fn console_save_version(&mut self, args: &[String]) -> Result<String, String> {
        if args.is_empty() {
            return Err("usage: save-version <name...>".into());
        }
        self.apply_console_engine_command(Command::SaveVersion {
            name: args.join(" "),
        })
    }

    fn console_restore_version(&mut self, args: &[String]) -> Result<String, String> {
        if !self.has_document() {
            return Err("no document is open".into());
        }
        let id = parse_one_id(args, "restore-version <ID>")?;
        let name = self
            .session
            .document
            .versions
            .iter()
            .find(|version| version.id == id)
            .map(|version| version.name.clone())
            .ok_or_else(|| format!("saved version {id} does not exist"))?;
        self.apply_console_engine_command(Command::RestoreVersion { id })?;
        Ok(format!("Restored saved version {id}: {name}."))
    }

    fn console_title(&mut self, args: &[String]) -> Result<String, String> {
        if !self.has_document() {
            return Err("no document is open".into());
        }
        match args {
            [] => self.console_title_show(),
            [action] if action.eq_ignore_ascii_case("show") => self.console_title_show(),
            [action] if action.eq_ignore_ascii_case("include") => {
                let include = !self.session.document.include_title_page;
                let title = self.session.document.title_page.clone();
                self.apply_console_engine_command(Command::SetTitle { title, include })?;
                Ok(format!("Title page export inclusion set to {include}."))
            }
            [action, value] if action.eq_ignore_ascii_case("include") => {
                let include =
                    parse_optional_switch(&[value.clone()], false, "title include [on|off]")?;
                let title = self.session.document.title_page.clone();
                self.apply_console_engine_command(Command::SetTitle { title, include })?;
                Ok(format!("Title page export inclusion set to {include}."))
            }
            [action, field, value @ ..] if action.eq_ignore_ascii_case("set") => {
                if value.is_empty() {
                    return Err("usage: title set <FIELD> <TEXT...>".into());
                }
                let mut title = self.session.document.title_page.clone();
                let text = value.join(" ");
                match normalize_name(field).as_str() {
                    "title" => title.title = text,
                    "credit" => title.credit = text,
                    "author" => title.author = text,
                    "source" => title.source = text,
                    "date" | "draftdate" => title.draft_date = text,
                    "contact" => title.contact = text,
                    _ => {
                        return Err(
                            "title field must be title, credit, author, source, date, or contact"
                                .into(),
                        );
                    }
                }
                let include = self.session.document.include_title_page;
                self.apply_console_engine_command(Command::SetTitle { title, include })
            }
            _ => Err("usage: title [show|include [on|off]|set <FIELD> <TEXT...>]".into()),
        }
    }

    fn console_title_show(&self) -> Result<String, String> {
        let title = &self.session.document.title_page;
        Ok(format!(
            "Title: {}\nCredit: {}\nAuthor: {}\nSource: {}\nDraft date: {}\nContact: {}\nIncluded in export: {}",
            title.title,
            title.credit,
            title.author,
            title.source,
            title.draft_date,
            title.contact,
            self.session.document.include_title_page
        ))
    }

    fn console_export(&mut self, args: &[String]) -> Result<String, String> {
        if !self.has_document() {
            return Err("open a document before exporting".into());
        }
        if args.len() != 1 {
            return Err("usage: export <format>".into());
        }
        let extension = args[0].trim_start_matches('.').to_ascii_lowercase();
        if matches!(extension.as_str(), "srt" | "vtt" | "ass" | "ssa") {
            self.file_action = Some(FileAction::Export(match extension.as_str() {
                "srt" => "srt",
                "vtt" => "vtt",
                "ass" => "ass",
                _ => "ssa",
            }));
            return Ok(format!("Exporting .{extension}."));
        }
        if extension == "pdf" {
            self.file_action = Some(FileAction::Export("pdf"));
            return Ok("PDF export requested.".into());
        }
        let kind = self.session.document.kind;
        let format = scrupulous_switcher::ExportFormat::ALL
            .iter()
            .copied()
            .find(|format| {
                format.extension().eq_ignore_ascii_case(&extension)
                    && format.supports_document_kind(kind)
            })
            .ok_or_else(|| format!("unsupported export format '.{extension}'; use help export"))?;
        self.file_action = Some(FileAction::ExportFormat(format));
        Ok(format!("Exporting {}.", format.label()))
    }

    fn console_visibility(&mut self, args: &[String]) -> Result<String, String> {
        match args {
            [] => {
                self.console_open = !self.console_open;
            }
            [command] if command_is(command, "toggle") => {
                self.console_open = !self.console_open;
            }
            [command] if command_is(command, "on") || command_is(command, "show") => {
                self.console_open = true;
            }
            [command] if command_is(command, "off") || command_is(command, "hide") => {
                self.console_open = false;
            }
            _ => return Err("usage: console [on|off|toggle]".into()),
        }
        Ok(if self.console_open {
            "Console shown.".into()
        } else {
            "Console hidden.".into()
        })
    }

    fn console_list(&self, args: &[String]) -> Result<String, String> {
        if !self.has_document() {
            return Err("no document is open".into());
        }
        let mut kind_filter = None;
        let mut limit = 100_usize;
        let mut offset = 0_usize;
        let mut contains = None;
        let mut ids_only = false;
        let mut json = false;
        let mut index = 0;
        while index < args.len() {
            match args[index].as_str() {
                "--kind" => {
                    let value = args
                        .get(index + 1)
                        .ok_or_else(|| "--kind requires an element name".to_owned())?;
                    kind_filter = Some(
                        parse_element(value).ok_or_else(|| format!("unknown element '{value}'"))?,
                    );
                    index += 2;
                }
                "--limit" => {
                    let value = args
                        .get(index + 1)
                        .ok_or_else(|| "--limit requires a number".to_owned())?;
                    limit = value
                        .parse::<usize>()
                        .map_err(|_| format!("invalid limit '{value}'"))?
                        .max(1);
                    index += 2;
                }
                "--offset" => {
                    let value = args
                        .get(index + 1)
                        .ok_or_else(|| "--offset requires a number".to_owned())?;
                    offset = value
                        .parse::<usize>()
                        .map_err(|_| format!("invalid offset '{value}'"))?;
                    index += 2;
                }
                "--contains" => {
                    contains = Some(
                        args.get(index + 1)
                            .ok_or_else(|| "--contains requires text".to_owned())?
                            .to_lowercase(),
                    );
                    index += 2;
                }
                "--ids-only" => {
                    ids_only = true;
                    index += 1;
                }
                "--json" => {
                    json = true;
                    index += 1;
                }
                option => return Err(format!("unknown list option '{option}'")),
            }
        }
        if ids_only && json {
            return Err("choose either --ids-only or --json".into());
        }
        let rows: Vec<_> = self
            .session
            .document
            .paragraphs
            .iter()
            .filter(|paragraph| kind_filter.is_none_or(|kind| paragraph.kind == kind))
            .filter(|paragraph| {
                contains
                    .as_ref()
                    .is_none_or(|query| paragraph.text.to_lowercase().contains(query))
            })
            .skip(offset)
            .take(limit)
            .map(|paragraph| (paragraph.id, paragraph.kind.label(), paragraph.text.clone()))
            .collect();
        if rows.is_empty() {
            Ok("No matching paragraphs.".into())
        } else if json {
            serde_json::to_string_pretty(
                &rows
                    .iter()
                    .map(|(id, kind, text)| {
                        serde_json::json!({ "id": id, "kind": kind, "text": text })
                    })
                    .collect::<Vec<_>>(),
            )
            .map_err(|error| error.to_string())
        } else if ids_only {
            Ok(rows
                .iter()
                .map(|(id, _, _)| id.to_string())
                .collect::<Vec<_>>()
                .join("\n"))
        } else {
            Ok(format!(
                "ID\tELEMENT\tTEXT\n{}",
                rows.iter()
                    .map(|(id, kind, text)| {
                        format!("{id}\t{kind}\t{}", text.replace('\n', "\\n"))
                    })
                    .collect::<Vec<_>>()
                    .join("\n")
            ))
        }
    }

    fn console_get(&self, args: &[String]) -> Result<String, String> {
        if !self.has_document() {
            return Err("no document is open".into());
        }
        let id = parse_one_id(args, "get <ID>")?;
        let paragraph = self
            .session
            .document
            .paragraph(id)
            .ok_or_else(|| format!("paragraph {id} does not exist"))?;
        Ok(format!(
            "ID {} · {}{}\n{}",
            paragraph.id,
            paragraph.kind.label(),
            if paragraph.omitted { " · omitted" } else { "" },
            paragraph.text
        ))
    }

    fn console_select(&mut self, args: &[String]) -> Result<String, String> {
        if !self.has_document() {
            return Err("no document is open".into());
        }
        let id = parse_one_id(args, "select <ID>")?;
        if self.session.document.paragraph(id).is_none() {
            return Err(format!("paragraph {id} does not exist"));
        }
        self.select_nav(id);
        Ok(format!("Selected paragraph {id}."))
    }

    fn console_set_text(&mut self, args: &[String]) -> Result<String, String> {
        if args.len() < 2 {
            return Err("usage: set-text <ID> <text...>".into());
        }
        let id = parse_id(&args[0])?;
        self.apply_console_engine_command(Command::SetText {
            id,
            text: args[1..].join(" "),
        })
    }

    fn console_set_kind(&mut self, args: &[String]) -> Result<String, String> {
        if args.len() < 2 {
            return Err("usage: set-kind <ID> <element>".into());
        }
        let id = parse_id(&args[0])?;
        let (kind, consumed) = parse_element_prefix(&args[1..])
            .ok_or_else(|| format!("unknown element '{}'; type help set-kind", args[1]))?;
        if consumed != args.len() - 1 {
            return Err("usage: set-kind <ID> <element>".into());
        }
        self.apply_console_engine_command(Command::SetKind { id, kind })
    }

    fn console_style(&mut self, args: &[String]) -> Result<String, String> {
        if !(2..=3).contains(&args.len()) {
            return Err("usage: style <ID> <bold|italic|underline|strike> [on|off|toggle]".into());
        }
        let id = parse_id(&args[0])?;
        let mut style = self
            .session
            .document
            .paragraph(id)
            .ok_or_else(|| format!("paragraph {id} does not exist"))?
            .style;
        let current = match normalize_name(&args[1]).as_str() {
            "bold" => style.bold,
            "italic" => style.italic,
            "underline" => style.underline,
            "strike" | "strikethrough" => style.strikethrough,
            _ => return Err("style must be bold, italic, underline, or strike".into()),
        };
        let enabled = parse_optional_switch(
            args.get(2..).unwrap_or_default(),
            !current,
            "style <ID> <bold|italic|underline|strike> [on|off|toggle]",
        )?;
        match normalize_name(&args[1]).as_str() {
            "bold" => style.bold = enabled,
            "italic" => style.italic = enabled,
            "underline" => style.underline = enabled,
            "strike" | "strikethrough" => style.strikethrough = enabled,
            _ => unreachable!(),
        }
        self.apply_console_engine_command(Command::SetStyle { id, style })
    }

    fn console_dual_dialogue(&mut self, args: &[String]) -> Result<String, String> {
        if !(1..=2).contains(&args.len()) {
            return Err("usage: dual-dialogue <CHARACTER_ID> [on|off|toggle]".into());
        }
        let id = parse_id(&args[0])?;
        let current = self
            .session
            .document
            .paragraph(id)
            .ok_or_else(|| format!("paragraph {id} does not exist"))?
            .dual;
        let enabled = parse_optional_switch(
            args.get(1..).unwrap_or_default(),
            !current,
            "dual-dialogue <CHARACTER_ID> [on|off|toggle]",
        )?;
        self.apply_console_engine_command(Command::DualDialogue { id, enabled })
    }

    fn console_cursor(&mut self, args: &[String], ctx: &egui::Context) -> Result<String, String> {
        if !self.has_document() {
            return Err("no document is open".into());
        }
        if args.is_empty() {
            return Ok(self
                .session
                .cursor_position()
                .map(|position| {
                    format!(
                        "Cursor: paragraph {} at character offset {}.",
                        position.paragraph, position.offset
                    )
                })
                .unwrap_or_else(|| {
                    format!(
                        "Selected paragraph {}; editor cursor has not been recorded yet.",
                        self.session.selected
                    )
                }));
        }
        if !(1..=2).contains(&args.len()) {
            return Err("usage: cursor <ID> [OFFSET|end]".into());
        }
        let id = parse_id(&args[0])?;
        let (length, printed) = self
            .session
            .document
            .paragraph(id)
            .map(|paragraph| (paragraph.text.chars().count(), paragraph.kind.is_printed()))
            .ok_or_else(|| format!("paragraph {id} does not exist"))?;
        if !printed {
            return Err("the cursor can only move to a printed paragraph".into());
        }
        let offset = match args.get(1).map(String::as_str) {
            None | Some("end") => length,
            Some(value) => value
                .parse::<usize>()
                .map_err(|_| format!("invalid character offset '{value}'"))?,
        };
        if offset > length {
            return Err(format!("offset {offset} exceeds paragraph length {length}"));
        }
        if !matches!(self.view, View::Writing | View::Pages) {
            self.run_menu_action(MenuAction::View(View::Writing), ctx);
        }
        self.select_nav(id);
        self.pending_cursor = Some((id, offset));
        ctx.memory_mut(|memory| memory.request_focus(egui::Id::unique(("paragraph", id))));
        ctx.request_repaint();
        Ok(format!(
            "Cursor moved to paragraph {id}, character {offset}."
        ))
    }

    fn console_set_cue_timing(&mut self, args: &[String]) -> Result<String, String> {
        if !(2..=3).contains(&args.len()) {
            return Err("usage: set-cue-timing <ID> <START_MS> <END_MS>|off".into());
        }
        let id = parse_id(&args[0])?;
        let timing = if args.len() == 2 && args[1].eq_ignore_ascii_case("off") {
            None
        } else if args.len() == 3 {
            let start_ms = args[1]
                .parse::<u64>()
                .map_err(|_| format!("invalid start time '{}'", args[1]))?;
            let end_ms = args[2]
                .parse::<u64>()
                .map_err(|_| format!("invalid end time '{}'", args[2]))?;
            Some(SubtitleTiming { start_ms, end_ms })
        } else {
            return Err("usage: set-cue-timing <ID> <START_MS> <END_MS>|off".into());
        };
        self.apply_console_engine_command(Command::SetSubtitleTiming { id, timing })
    }

    fn console_insert(&mut self, args: &[String]) -> Result<String, String> {
        if !self.has_document() {
            return Err("open a document before inserting a paragraph".into());
        }
        let mut remaining = Vec::new();
        let mut after = Some(self.session.selected);
        let mut index = 0;
        while index < args.len() {
            if args[index] == "--after" {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| "--after requires an ID or start".to_owned())?;
                after = if value.eq_ignore_ascii_case("start") || value == "null" {
                    None
                } else {
                    Some(parse_id(value)?)
                };
                index += 2;
            } else {
                remaining.push(args[index].clone());
                index += 1;
            }
        }
        let (kind, consumed) = parse_element_prefix(&remaining)
            .ok_or_else(|| "usage: insert <element> <text...> [--after <ID|start>]".to_owned())?;
        if remaining.len() <= consumed {
            return Err("usage: insert <element> <text...> [--after <ID|start>]".into());
        }
        let text = remaining[consumed..].join(" ");
        self.apply_console_engine_command(Command::Insert { after, kind, text })
    }

    fn console_delete(&mut self, args: &[String]) -> Result<String, String> {
        let id = parse_one_id(args, "delete <ID>")?;
        self.apply_console_engine_command(Command::Delete { id })
    }

    fn console_merge(&mut self, args: &[String]) -> Result<String, String> {
        let id = parse_one_id(args, "merge <ID>")?;
        self.apply_console_engine_command(Command::MergePrevious { id })
    }

    fn console_move_scene(&mut self, args: &[String]) -> Result<String, String> {
        if !(1..=3).contains(&args.len()) {
            return Err("usage: move-scene <SCENE_ID> [--before <SCENE_ID|end>]".into());
        }
        let id = parse_id(&args[0])?;
        let mut before = None;
        if args.len() > 1 {
            if args.len() != 3 || args[1] != "--before" {
                return Err("usage: move-scene <SCENE_ID> [--before <SCENE_ID|end>]".into());
            }
            if !args[2].eq_ignore_ascii_case("end") && args[2] != "null" {
                before = Some(parse_id(&args[2])?);
            }
        }
        self.apply_console_engine_command(Command::MoveScene { id, before })
    }

    fn console_scene_meta(&mut self, args: &[String]) -> Result<String, String> {
        if !self.has_document() {
            return Err("no document is open".into());
        }
        if args.len() < 2 {
            return Err(
                "usage: scene-meta <SCENE_ID> [--synopsis TEXT...] [--omitted on|off]".into(),
            );
        }
        let id = parse_id(&args[0])?;
        let (mut synopsis, color, mut omitted) = self
            .session
            .document
            .paragraph(id)
            .filter(|paragraph| paragraph.kind == Element::SceneHeading)
            .map(|paragraph| {
                (
                    paragraph.synopsis.clone(),
                    paragraph.color,
                    paragraph.omitted,
                )
            })
            .ok_or_else(|| format!("scene heading {id} does not exist"))?;
        let mut index = 1;
        let mut changed = false;
        while index < args.len() {
            match args[index].as_str() {
                "--synopsis" => {
                    let start = index + 1;
                    index = start;
                    while index < args.len()
                        && !matches!(args[index].as_str(), "--synopsis" | "--omitted")
                    {
                        index += 1;
                    }
                    if start == index {
                        return Err("--synopsis requires text".into());
                    }
                    synopsis = args[start..index].join(" ");
                    changed = true;
                }
                "--omitted" => {
                    omitted = match args.get(index + 1).map(String::as_str) {
                        Some("on") | Some("true") => true,
                        Some("off") | Some("false") => false,
                        _ => return Err("--omitted expects on or off".into()),
                    };
                    changed = true;
                    index += 2;
                }
                option => return Err(format!("unknown scene-meta option '{option}'")),
            }
        }
        if !changed {
            return Err(
                "usage: scene-meta <SCENE_ID> [--synopsis TEXT...] [--omitted on|off]".into(),
            );
        }
        self.apply_console_engine_command(Command::SceneMeta {
            id,
            synopsis,
            color,
            omitted,
        })
    }
}

fn console_help(args: &[String]) -> Result<String, String> {
    if args.len() > 1 {
        return Err("usage: help [command]".into());
    }
    let entries = [
        ("help [COMMAND]", "List commands, options, and examples."),
        (
            "status [--json]",
            "Show document, dirty state, selection, view, split, zoom, and path.",
        ),
        (
            "history [--limit N|--clear]",
            "Show recent commands, clear history, or recall with ↑ and ↓.",
        ),
        (
            "view [NAME]",
            "Get or set home, projects, schedule, writing, pages, subtitle-editor, transcription-library, board, scene-mapping, cards, reports, or title-page.",
        ),
        (
            "split <none|vertical|horizontal> | split <ID> <OFFSET>",
            "Set document split view or split a paragraph at a Unicode character offset.",
        ),
        (
            "zoom [in|out|fit|reset|PERCENT]",
            "Change page zoom from 25% to 300%.",
        ),
        (
            "theme [light|dark|dark-with-light-page]",
            "Get or set app appearance.",
        ),
        (
            "toggle <FEATURE> [on|off|toggle]",
            "Toggle console, inspector, timeline, ruler, invisibles, focus, typewriter, soundscapes, grid-snap, spelling, or grammar.",
        ),
        (
            "console [on|off|toggle]",
            "Show or hide this panel; Ctrl+` toggles it.",
        ),
        (
            "list [--kind ELEMENT] [--contains TEXT] [--offset N] [--limit N] [--ids-only|--json]",
            "Filter paragraphs; --ids-only and --json are mutually exclusive.",
        ),
        (
            "scenes [--omitted] [--contains TEXT] [--json]",
            "List scenes with IDs, word counts, characters, and synopsis search.",
        ),
        (
            "characters [--limit N] [--json]",
            "List dialogue cues, spoken words, and scene counts.",
        ),
        (
            "stats [--json]",
            "Summarize document words, scenes, notes, versions, and tags.",
        ),
        (
            "notes [--open|--resolved] [--paragraph ID] [--json]",
            "List editorial notes; filters can be combined.",
        ),
        (
            "resolve-note <NOTE_ID> [on|off]",
            "Toggle a note's resolution state, or set it explicitly.",
        ),
        ("delete-note <NOTE_ID>", "Delete an editorial note."),
        (
            "versions [--json]",
            "List saved document versions and their IDs.",
        ),
        (
            "cues [--json]",
            "List timed subtitle cues with paragraph IDs and millisecond ranges.",
        ),
        (
            "revisions [--json]|standard|clear|enable|disable|add NAME [OPTIONS]",
            "List or manage revision sets. Add options: --date DATE, --color #RRGGBB.",
        ),
        (
            "schedule [--json]|clear|set-json '<JSON_ARRAY>'",
            "Show, clear, or replace production schedule rows.",
        ),
        (
            "tags [--paragraph ID] [--json]",
            "List production tags, optionally for one paragraph.",
        ),
        (
            "get <ID>",
            "Show one paragraph's element, omitted state, and text.",
        ),
        ("select <ID>", "Select a paragraph and scroll it into view."),
        (
            "cursor [<ID> [OFFSET|end]]",
            "Inspect or move the editor cursor; moving it focuses the paragraph.",
        ),
        (
            "find [--case] <TEXT...>",
            "Open Find with a query; --case enables case matching.",
        ),
        (
            "replace-all [OPTIONS] <QUERY> <REPLACEMENT>",
            "Options: --case and --element NAME. Quote phrases containing spaces.",
        ),
        ("set-text <ID> <TEXT...>", "Replace a paragraph's text."),
        (
            "set-kind <ID> <ELEMENT>",
            "Change element, such as Action or Scene Heading.",
        ),
        (
            "style <ID> <bold|italic|underline|strike> [on|off|toggle]",
            "Set or toggle a paragraph's text style.",
        ),
        (
            "dual-dialogue <CHARACTER_ID> [on|off|toggle]",
            "Toggle dual dialogue for a character cue.",
        ),
        (
            "insert <ELEMENT> <TEXT...> [--after <ID|start>]",
            "Insert at selection by default; start inserts at the beginning.",
        ),
        (
            "insert-cue <START_MS> <END_MS> <TEXT...> [--after <ID|start>]",
            "Insert a timed subtitle cue after the selection or a specified cue.",
        ),
        (
            "normalize-cues",
            "Normalize subtitle cue timing and ordering.",
        ),
        (
            "set-cue-timing <ID> <START_MS> <END_MS>|off",
            "Set or clear a subtitle cue's timing range.",
        ),
        (
            "merge <ID>",
            "Merge a paragraph into its previous paragraph.",
        ),
        (
            "move-scene <ID> [--before <ID|end>]",
            "Reorder a scene heading; omitting --before moves it to the end.",
        ),
        (
            "scene-meta <ID> [--synopsis TEXT...] [--omitted on|off]",
            "Edit a scene synopsis or mark the scene omitted.",
        ),
        ("delete <ID>", "Delete a paragraph."),
        (
            "add-note <ID> <TEXT...>",
            "Add an editorial note to a paragraph.",
        ),
        (
            "add-tag <ID> <CATEGORY> <ITEM...>",
            "Add a production tag to a paragraph.",
        ),
        ("delete-tag <TAG_ID>", "Delete a production tag."),
        (
            "title [show|include [on|off]|set <FIELD> <TEXT...>]",
            "Inspect or edit title-page fields and export inclusion.",
        ),
        ("set-goal <PAGES>", "Set the writing goal in pages."),
        (
            "set-paper <letter|a4|legal|a5|b5>",
            "Change the document page size.",
        ),
        (
            "number-scenes [on|off]",
            "Renumber scenes and optionally lock the numbers.",
        ),
        ("show-scene-numbers [on|off]", "Show or hide scene numbers."),
        (
            "set-revision <ID|off>",
            "Select a revision set or disable revision selection.",
        ),
        (
            "save-version <NAME...>",
            "Save the current document as a named version.",
        ),
        (
            "restore-version <ID>",
            "Restore a saved version; the change can be undone.",
        ),
        ("undo", "Undo the last document change."),
        ("redo", "Redo the last document change."),
        (
            "new [TYPE]",
            "Create screenplay, novel, academic, sitcom, storyboard, pitch-deck, or subtitles.",
        ),
        ("open | open-project", "Open a document or project."),
        (
            "save [--as] | save-project",
            "Save the current document or project.",
        ),
        ("close", "Close the current document."),
        (
            "export <FORMAT>",
            "Export using the app's available formats; use help export to list them.",
        ),
        ("about | quit", "Open About or request app exit."),
        (
            "clear",
            "Clear console output; command history is retained.",
        ),
        (
            "command <JSON>",
            "Apply any engine command using the documented JSON schema.",
        ),
    ];
    if let Some(requested) = args.first() {
        let requested = requested.to_ascii_lowercase();
        let key = match requested.replace('_', "-").as_str() {
            "commands" => "help".to_owned(),
            "show" => "get".to_owned(),
            "search" => "find".to_owned(),
            "exit" => "quit".to_owned(),
            other => other.to_owned(),
        };
        if key == "export" {
            let mut formats = Vec::new();
            for format in scrupulous_switcher::ExportFormat::ALL {
                let extension = format.extension();
                if !formats.iter().any(|existing: &&str| *existing == extension) {
                    formats.push(extension);
                }
            }
            return Ok(format!(
                "export <FORMAT>\nSupported export extensions include: {}\nAvailability depends on the open document type.",
                formats.join(", ")
            ));
        }
        if key == "engine" || key == "command" {
            return Ok(format!(
                "command <JSON> accepts every scrupulous_studio_engine::Command. Example:\ncommand {{\"command\":\"set_text\",\"id\":4,\"text\":\"New text\"}}\n\n{ENGINE_COMMAND_HELP}"
            ));
        }
        if key == "syntax" {
            return Ok("Command chains\nUse ; to run the next command even if the previous one fails. Use && to run the next command only when the previous command succeeds. Separators inside quoted text or JSON strings are preserved.".into());
        }
        if key == "open-project" {
            return Ok("open-project\nOpen the project picker.".into());
        }
        if key == "save-project" {
            return Ok("save-project\nSave the current project.".into());
        }
        if key == "quit" || key == "about" {
            return Ok(format!(
                "{key}\n{}",
                if key == "quit" {
                    "Request app exit."
                } else {
                    "Open the About window."
                }
            ));
        }
        if let Some((usage, description)) = entries.iter().find(|(usage, _)| {
            usage
                .split_whitespace()
                .next()
                .is_some_and(|name| name == key)
        }) {
            return Ok(format!("{usage}\n{description}"));
        }
        return Err(format!("no help is available for '{requested}'"));
    }
    let mut output =
        String::from("Application console commands (quote values that contain spaces):");
    for (usage, description) in entries {
        output.push_str(&format!("\n{usage:<48} {description}"));
    }
    output.push_str("\n\nUse help export to list export formats, or help engine for the complete JSON editing API.");
    output.push_str(" Use help syntax for command chaining.");
    output.push_str("\nExamples: list --kind \"Scene Heading\" --limit 20 · set-text 4 \"New text\" · insert Action \"New paragraph\" --after 4");
    output.push_str("\nChain commands with ; to continue after errors, or && to continue only when the previous command succeeds.");
    Ok(output)
}

fn split_console_commands(input: &str) -> Result<Vec<(String, bool)>, String> {
    let characters: Vec<char> = input.chars().collect();
    let mut commands = Vec::new();
    let mut command = String::new();
    let mut quote = None;
    let mut escaped = false;
    let mut requires_success = false;
    let mut index = 0;
    while index < characters.len() {
        let character = characters[index];
        if escaped {
            command.push(character);
            escaped = false;
            index += 1;
            continue;
        }
        if character == '\\' {
            command.push(character);
            escaped = true;
            index += 1;
            continue;
        }
        if let Some(delimiter) = quote {
            command.push(character);
            if character == delimiter {
                quote = None;
            }
            index += 1;
            continue;
        }
        if character == '\'' || character == '"' {
            quote = Some(character);
            command.push(character);
            index += 1;
            continue;
        }
        if character == ';' || (character == '&' && characters.get(index + 1) == Some(&'&')) {
            let value = command.trim();
            if !value.is_empty() {
                commands.push((value.to_owned(), requires_success));
            }
            command.clear();
            requires_success = character == '&';
            index += if character == '&' { 2 } else { 1 };
            continue;
        }
        command.push(character);
        index += 1;
    }
    if quote.is_some() {
        return Err("unclosed quote".into());
    }
    let value = command.trim();
    if !value.is_empty() {
        commands.push((value.to_owned(), requires_success));
    }
    if commands.is_empty() {
        return Err("command chain is empty".into());
    }
    Ok(commands)
}

fn split_console_args(input: &str) -> Result<Vec<String>, String> {
    let mut args = Vec::new();
    let mut value = String::new();
    let mut quote = None;
    let mut escaped = false;
    let mut started = false;
    for character in input.chars() {
        if escaped {
            if matches!(character, '\\' | '\'' | '"') || character.is_whitespace() {
                value.push(character);
            } else {
                value.push('\\');
                value.push(character);
            }
            escaped = false;
            started = true;
            continue;
        }
        if character == '\\' && quote != Some('\'') {
            escaped = true;
            started = true;
            continue;
        }
        if let Some(delimiter) = quote {
            if character == delimiter {
                quote = None;
            } else {
                value.push(character);
            }
            started = true;
        } else if character == '\'' || character == '"' {
            quote = Some(character);
            started = true;
        } else if character.is_whitespace() {
            if started {
                args.push(std::mem::take(&mut value));
                started = false;
            }
        } else {
            value.push(character);
            started = true;
        }
    }
    if escaped {
        value.push('\\');
    }
    if quote.is_some() {
        return Err("unclosed quote".into());
    }
    if started {
        args.push(value);
    }
    Ok(args)
}

fn command_is(value: &str, expected: &str) -> bool {
    value.eq_ignore_ascii_case(expected)
}

fn parse_optional_switch(args: &[String], default: bool, usage: &str) -> Result<bool, String> {
    match args {
        [] => Ok(default),
        [value] if matches!(value.to_ascii_lowercase().as_str(), "on" | "true" | "lock") => {
            Ok(true)
        }
        [value]
            if matches!(
                value.to_ascii_lowercase().as_str(),
                "off" | "false" | "unlock"
            ) =>
        {
            Ok(false)
        }
        _ => Err(format!("usage: {usage}")),
    }
}

fn parse_id(value: &str) -> Result<u64, String> {
    let id = value
        .parse::<u64>()
        .map_err(|_| format!("invalid paragraph ID '{value}'"))?;
    if id == 0 {
        return Err("paragraph IDs start at 1".into());
    }
    Ok(id)
}

fn parse_console_color(value: &str) -> Result<Color, String> {
    let value = value.trim();
    let hex = value.strip_prefix('#').unwrap_or(value);
    if hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        let channel = |start| {
            u8::from_str_radix(&hex[start..start + 2], 16)
                .map_err(|_| format!("invalid color '{value}'"))
        };
        return Ok(Color(channel(0)?, channel(2)?, channel(4)?));
    }
    let channels: Vec<_> = value.split(',').map(str::trim).collect();
    if let [red, green, blue] = channels.as_slice() {
        return Ok(Color(
            red.parse::<u8>()
                .map_err(|_| format!("invalid color '{value}'"))?,
            green
                .parse::<u8>()
                .map_err(|_| format!("invalid color '{value}'"))?,
            blue.parse::<u8>()
                .map_err(|_| format!("invalid color '{value}'"))?,
        ));
    }
    Err(format!("color must be #RRGGBB or R,G,B; got '{value}'"))
}

fn parse_one_id(args: &[String], usage: &str) -> Result<u64, String> {
    if args.len() != 1 {
        return Err(format!("usage: {usage}"));
    }
    parse_id(&args[0])
}

fn parse_element(value: &str) -> Option<Element> {
    Element::EDITABLE
        .into_iter()
        .chain([Element::Section, Element::Synopsis, Element::PageBreak])
        .find(|element| normalize_name(element.label()) == normalize_name(value))
}

fn parse_element_prefix(args: &[String]) -> Option<(Element, usize)> {
    (1..=args.len().min(3)).rev().find_map(|count| {
        let candidate = args[..count].join(" ");
        parse_element(&candidate).map(|element| (element, count))
    })
}

fn normalize_name(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn parse_view(value: &str) -> Option<View> {
    match normalize_name(value).as_str() {
        "home" | "welcome" => Some(View::Home),
        "projects" => Some(View::Projects),
        "schedule" => Some(View::Schedule),
        "writing" => Some(View::Writing),
        "pages" | "page" => Some(View::Pages),
        "subtitleeditor" | "subtitles" => Some(View::SubtitleEditor),
        "transcriptionlibrary" | "transcriptions" => Some(View::TranscriptionLibrary),
        "board" | "beatboard" => Some(View::Board),
        "scenemapping" => Some(View::SceneMapping),
        "cards" | "indexcards" => Some(View::Cards),
        "reports" | "stats" => Some(View::Reports),
        "titlepage" => Some(View::TitlePage),
        _ => None,
    }
}

fn view_name(view: View) -> &'static str {
    match view {
        View::Home => "home",
        View::Projects => "projects",
        View::Schedule => "schedule",
        View::Writing => "writing",
        View::Pages => "pages",
        View::SubtitleEditor => "subtitle-editor",
        View::TranscriptionLibrary => "transcription-library",
        View::Board => "board",
        View::SceneMapping => "scene-mapping",
        View::Cards => "cards",
        View::Reports => "reports",
        View::TitlePage => "title-page",
    }
}

fn split_name(split: SplitView) -> &'static str {
    match split {
        SplitView::None => "none",
        SplitView::Vertical => "vertical",
        SplitView::Horizontal => "horizontal",
    }
}
