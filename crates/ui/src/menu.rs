//! Commands shared with the platform menu bar.
use crate::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuToggle {
    Inspector,
    Console,
    AiWorkstation,
    OutlinerToolbar,
    Ruler,
    Invisibles,
    FocusMode,
    Typewriter,
    Soundscapes,
    GridSnap,
    Spelling,
    Grammar,
    IgnoreUppercase,
    IgnoreNumbers,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormatAction {
    Bold,
    Italic,
    Underline,
    Strikethrough,
    ChangeCase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuAction {
    File(FileAction),
    Undo,
    Redo,
    Cut,
    Copy,
    CopyFountain,
    PasteFountain,
    CopyPlainText,
    SelectAll,
    Find,
    Emojis,
    Fullscreen,
    View(View),
    Cards(IndexCardMode),
    CardsAcross(usize),
    Split(SplitView),
    Toggle(MenuToggle),
    Appearance(ThemeMode),
    Themes,
    Library,
    Elements,
    SmartTypes,
    NamesDatabase,
    DictionaryThesaurus,
    AppearanceMap,
    GenderAnalysis,
    TableRead,
    RenameCharacter,
    TypewriterSettings,
    SoundscapesSettings,
    CustomizeCursor,
    MoreContinues,
    WriterPreferences,
    PdfExportOptions,
    HeaderFooter,
    SetCursorStyle(crate::CursorStyle),
    Format(FormatAction),
    DualDialogue,
    AddAlternateDialogue,
    RemoveAlternateDialogue,
    SetElement(&'static str),
    InsertElement(&'static str),
    NewBeat,
    NewScene,
    ArrangeSceneMappings,
    PageBreak,
    IncludeTitle,
    Proofing,
    Sprint,
    NumberScenes(bool),
    Production(ProductionAction),
    About,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MenuState {
    pub enabled: bool,
    pub checked: bool,
}

impl ScriptApp {
    pub fn menu_element_shortcut(&self, name: &str) -> Option<u8> {
        let defaults = [
            "General",
            "Scene Heading",
            "Action",
            "Character",
            "Parenthetical",
            "Dialogue",
            "Transition",
            "Shot",
            "Cast List",
            "New Act",
        ];
        (0..=9).find(|digit| {
            self.session
                .document
                .element_definitions
                .iter()
                .find(|definition| definition.shortcut == Some(*digit))
                .map_or(defaults[usize::from(*digit)], |definition| {
                    definition.name.as_str()
                })
                == name
        })
    }
    pub fn menu_action_state(&self, action: MenuAction, ctx: &egui::Context) -> MenuState {
        use MenuAction::*;
        let document = self.has_document();
        let editing = !self.session.document.kind.is_visual_workspace()
            && matches!(self.view, crate::View::Writing | crate::View::Pages);
        let blocked = self.close_dialog.is_some()
            || self.elements_editor.is_some()
            || self.smart_types_editor.is_some()
            || self.themes_open
            || self.production_dialog.is_some();
        let blocked = blocked
            || self.names_database.is_some()
            || self.dictionary.is_some()
            || self.appearance_map.is_some()
            || self.rename_character.is_some();
        let blocked = blocked || self.gender_analysis.is_some();
        let blocked = blocked || self.table_read.open;
        let blocked = blocked
            || self.typewriter_settings_open
            || self.cursor_settings_open
            || self.more_continues_settings.is_some();
        let blocked = blocked || self.header_footer_settings.is_some();
        let blocked = blocked
            || self.writer_preferences_open
            || self.proofreading.is_some()
            || self.pdf_export.is_some()
            || self.export_options.is_some();
        let names_input = self.names_database.is_some()
            && self.close_dialog.is_none()
            && ctx.memory(|m| m.has_focus(egui::Id::unique("names-search")));
        let dict_input = self.dictionary.is_some()
            && self.close_dialog.is_none()
            && ctx.memory(|m| m.has_focus(egui::Id::unique("dictionary-search")));
        let tool_input = names_input
            || dict_input
            || ((self.appearance_map.is_some() || self.rename_character.is_some())
                && self.close_dialog.is_none()
                && ctx
                    .memory(|m| m.focused())
                    .and_then(|id| egui::text_edit::TextEditState::load(ctx, id))
                    .is_some());
        let tool_input = tool_input
            || (self.gender_analysis.is_some()
                && self.close_dialog.is_none()
                && ctx.memory(|m| m.has_focus(egui::Id::unique("gender-filter"))));
        let tool_input = tool_input
            || (self.proofreading.is_some()
                && self.close_dialog.is_none()
                && ctx.memory(|m| m.has_focus(egui::Id::unique("proofreading-replacement"))));
        let tool_input = tool_input
            || (self.pdf_export.is_some()
                && self.close_dialog.is_none()
                && ctx.memory(|m| m.has_focus(egui::Id::unique("pdf-export-watermark"))));
        let in_transcriptions = self.view == crate::View::TranscriptionLibrary;
        let workstation_input = self.ai_workstation_input_focused(ctx);
        let tool_input = tool_input
            || (!blocked && workstation_input)
            || (in_transcriptions && !blocked && self.transcription_input_focused(ctx));
        let enabled = match action {
            Library => !blocked,
            About => self.close_dialog.is_none(),
            Fullscreen => !cfg!(target_arch = "wasm32") && self.close_dialog.is_none(),
            Emojis => (document || in_transcriptions) && !blocked,
            NamesDatabase => {
                !blocked || (self.names_database.is_some() && self.close_dialog.is_none())
            }
            DictionaryThesaurus => {
                !blocked || (self.dictionary.is_some() && self.close_dialog.is_none())
            }
            AppearanceMap => {
                document
                    && (!blocked || (self.appearance_map.is_some() && self.close_dialog.is_none()))
            }
            GenderAnalysis => {
                document
                    && (!blocked || (self.gender_analysis.is_some() && self.close_dialog.is_none()))
            }
            TableRead => {
                document
                    && self.session.document.kind == scrupulous_studio_doc::DocumentKind::Screenplay
                    && self.table_read.speech_supported
                    && (!blocked || self.table_read.open)
            }
            RenameCharacter => {
                document
                    && (!blocked
                        || (self.rename_character.is_some() && self.close_dialog.is_none()))
            }
            TypewriterSettings => !blocked || self.typewriter_settings_open,
            SoundscapesSettings => !blocked || self.soundscapes_open,
            CustomizeCursor => !blocked || self.cursor_settings_open,
            MoreContinues => document && (!blocked || self.more_continues_settings.is_some()),
            WriterPreferences => !blocked || self.writer_preferences_open,
            PdfExportOptions => {
                document
                    && (!blocked || self.pdf_export.is_some())
                    && (self.session.document.kind.is_screenplay()
                        || self.session.document.kind.is_long_form())
            }
            Proofing => document && (!blocked || self.proofreading.is_some()),
            HeaderFooter => document && (!blocked || self.header_footer_settings.is_some()),
            SetCursorStyle(_) => !blocked,
            Toggle(MenuToggle::Typewriter) => document && !blocked && editing,
            Toggle(MenuToggle::Console) => true,
            Toggle(MenuToggle::AiWorkstation) => self.ai_workstation_supported() && !blocked,
            Toggle(MenuToggle::FocusMode) => {
                document
                    && !blocked
                    && matches!(self.view, crate::View::Writing | crate::View::Pages)
            }
            Toggle(MenuToggle::Soundscapes) => !blocked,
            Themes | Appearance(_) => !blocked || self.themes_open,
            File(
                FileAction::New
                | FileAction::NewNovel
                | FileAction::NewAcademicWriting
                | FileAction::NewMultiCamSitcom
                | FileAction::NewStoryboard
                | FileAction::NewPitchDeck
                | FileAction::NewSubtitles
                | FileAction::Open
                | FileAction::OpenProject
                | FileAction::Sample
                | FileAction::Quit,
            ) => !blocked,
            File(FileAction::Export(_) | FileAction::ExportPdfWithOptions) => {
                document
                    && !blocked
                    && (self.session.document.kind.is_screenplay()
                        || self.session.document.kind.is_long_form())
            }
            File(FileAction::ExportRasterPdf(mode)) => {
                document && !blocked && mode.supports_document_kind(self.session.document.kind)
            }
            File(FileAction::ExportMp4Video) => {
                self.mp4_export_available
                    && document
                    && !blocked
                    && self.session.document.kind.is_screenplay()
            }
            File(FileAction::ExportFormat(format)) => {
                document && !blocked && format.supports_document_kind(self.session.document.kind)
            }
            File(FileAction::ImportStoryboardSvg | FileAction::ExportStoryboardSvg) => {
                document
                    && !blocked
                    && self.session.document.kind == scrupulous_studio_doc::DocumentKind::Storyboard
                    && self.storyboard_has_active_drawing()
            }
            File(FileAction::ExportSchedule | FileAction::BatchWatermark) => {
                document && !blocked && self.session.document.kind.is_screenplay()
            }
            File(FileAction::ImportFormat(_) | FileAction::ImportSubtitleVideo) => {
                !blocked
                    && (!document
                        || self.session.document.kind
                            == scrupulous_studio_doc::DocumentKind::Screenplay)
            }
            File(FileAction::AddPdfDebugCorrection) => !blocked,
            File(FileAction::CloseDocument) => document && !blocked,
            File(FileAction::Recover) => !blocked && self.recovery_path.is_some(),
            File(FileAction::BackupVault) => {
                document
                    && !blocked
                    && self.session.path.is_some()
                    && self.session.document.kind == scrupulous_studio_doc::DocumentKind::Screenplay
            }
            File(FileAction::SaveProject) => !blocked && (document || self.unsaved()),
            File(FileAction::OpenTranscriptionFolder) => {
                in_transcriptions && !blocked && !self.transcription_library.is_loading()
            }
            File(FileAction::ReloadTranscriptionFolder) => {
                in_transcriptions && !blocked && self.transcription_library.can_reload()
            }
            File(FileAction::ExportTranscriptionResults) => {
                in_transcriptions && !blocked && self.transcription_library.has_results()
            }
            View(crate::View::Home | crate::View::Projects | crate::View::TranscriptionLibrary) => {
                !blocked
            }
            View(_) => document && !blocked,
            Undo => {
                document
                    && !blocked
                    && !workstation_input
                    && (self.session.can_undo() || self.storyboard_has_pending_drawing())
            }
            Redo => document && !blocked && !workstation_input && self.session.can_redo(),
            Format(_) => {
                document
                    && !blocked
                    && if self.session.document.pitch_deck.is_some() {
                        self.can_format_deck_text()
                    } else {
                        self.view == crate::View::TitlePage
                            || (editing
                                && (self.all_selected
                                    || self.multi_selection.is_some()
                                    || self.selected_char_range(ctx).is_some()))
                    }
            }
            DualDialogue => {
                document
                    && !blocked
                    && editing
                    && self.session.document.kind == scrupulous_studio_doc::DocumentKind::Screenplay
                    && self.dual_dialogue_target().is_some()
            }
            AddAlternateDialogue | RemoveAlternateDialogue => {
                let selected_dialogue = self
                    .session
                    .document
                    .paragraph(self.session.selected)
                    .filter(|paragraph| paragraph.kind == Element::Dialogue);
                document
                    && !blocked
                    && editing
                    && self.session.document.kind == scrupulous_studio_doc::DocumentKind::Screenplay
                    && self.writer_preferences.alternative_dialogue
                    && selected_dialogue.is_some_and(|paragraph| {
                        action == AddAlternateDialogue || paragraph.alternate_dialogue.is_some()
                    })
            }
            SetElement(_) | InsertElement(_) | PageBreak => document && !blocked && editing,
            NewBeat => document && !blocked && self.view == crate::View::Board,
            NewScene | CardsAcross(_) => document && !blocked && self.view == crate::View::Cards,
            ArrangeSceneMappings => document && !blocked && self.view == crate::View::SceneMapping,
            Toggle(MenuToggle::GridSnap) => {
                document
                    && !blocked
                    && matches!(self.view, crate::View::Board | crate::View::SceneMapping)
            }
            Toggle(MenuToggle::Ruler | MenuToggle::Invisibles) => {
                document
                    && !blocked
                    && matches!(self.view, crate::View::Writing | crate::View::Pages)
            }
            Toggle(MenuToggle::Inspector) if in_transcriptions => !blocked,
            Toggle(MenuToggle::Inspector | MenuToggle::OutlinerToolbar) => {
                document
                    && !blocked
                    && matches!(
                        self.view,
                        crate::View::Writing
                            | crate::View::Pages
                            | crate::View::Cards
                            | crate::View::Board
                            | crate::View::SceneMapping
                            | crate::View::Reports
                    )
            }
            Cut | Copy => {
                let selected = if self.script_text_focus(ctx) {
                    self.all_selected
                        || self.multi_selection.is_some()
                        || self.selected_char_range(ctx).is_some()
                } else {
                    ctx.memory(|memory| memory.focused())
                        .and_then(|id| egui::text_edit::TextEditState::load(ctx, id))
                        .and_then(|state| state.cursor.char_range())
                        .is_some_and(|range| range.primary.index != range.secondary.index)
                };
                ((document && !blocked) || tool_input) && selected
            }
            CopyFountain | CopyPlainText => {
                document
                    && !blocked
                    && editing
                    && self.script_text_focus(ctx)
                    && (self.all_selected
                        || self.multi_selection.is_some()
                        || self.selected_char_range(ctx).is_some())
            }
            PasteFountain => {
                document
                    && !blocked
                    && editing
                    && self.script_text_focus(ctx)
                    && (self.all_selected
                        || self.multi_selection.is_some()
                        || self
                            .session
                            .document
                            .paragraph(self.session.selected)
                            .is_some_and(|p| !p.omitted))
            }
            SelectAll => {
                tool_input
                    || (document && !blocked && (editing || ctx.memory(|m| m.focused().is_some())))
            }
            Find => {
                !blocked && (in_transcriptions || (document && self.view != crate::View::TitlePage))
            }
            Production(action) => {
                document
                    && !blocked
                    && match action {
                        ProductionAction::EditSceneNumber | ProductionAction::OmitScene => {
                            self.current_scene_id().is_some()
                        }
                        ProductionAction::UnlockAllPages
                        | ProductionAction::RelockPages
                        | ProductionAction::AdjustLockedPage
                        | ProductionAction::EditLockedPageNumber
                        | ProductionAction::LockNewPage
                        | ProductionAction::UnlockPage => {
                            !self.session.document.locked_pages.is_empty()
                        }
                        ProductionAction::LockInsertedPages => {
                            !self.session.document.locked_pages.is_empty()
                        }
                        ProductionAction::UnlockInsertedPages => self
                            .session
                            .document
                            .locked_pages
                            .iter()
                            .any(|p| p.level > 0),
                        ProductionAction::Mark | ProductionAction::Clear => editing,
                        _ => true,
                    }
            }
            _ => document && !blocked,
        };
        let checked = match action {
            Library => self.library_window.is_some(),
            Fullscreen => ctx.input(|input| input.viewport().fullscreen.unwrap_or(false)),
            View(view) => self.view == view,
            Cards(mode) => self.view == crate::View::Cards && self.card_mode == mode,
            CardsAcross(columns) => self.cards_across == columns,
            Split(split) => self.split_view == split,
            Appearance(mode) => self.theme_mode == mode,
            IncludeTitle => self.session.document.include_title_page,
            Production(ProductionAction::RevisionMode) => {
                self.session.document.revision_settings.enabled
            }
            Production(ProductionAction::LockScenes) => self.session.document.scene_numbers_locked,
            NumberScenes(locked) => self.session.document.scene_numbers_locked == locked,
            Toggle(toggle) => match toggle {
                MenuToggle::Inspector => self.inspector_is_shown(),
                MenuToggle::Console => self.console_open,
                MenuToggle::AiWorkstation => self.show_ai_workstation,
                MenuToggle::OutlinerToolbar => self.show_outliner_toolbar,
                MenuToggle::Ruler => self.show_ruler,
                MenuToggle::Invisibles => self.show_invisibles,
                MenuToggle::FocusMode => self.focus_mode_active(),
                MenuToggle::Typewriter => self.typewriter.enabled,
                MenuToggle::Soundscapes => self.soundscapes.enabled,
                MenuToggle::GridSnap => self.board_snap,
                MenuToggle::Spelling => self.check_spelling,
                MenuToggle::Grammar => self.check_grammar,
                MenuToggle::IgnoreUppercase => self.proof_options.ignore_uppercase,
                MenuToggle::IgnoreNumbers => self.proof_options.ignore_numbers,
            },
            CustomizeCursor => self.cursor_settings_open,
            MoreContinues => self.more_continues_settings.is_some(),
            WriterPreferences => self.writer_preferences_open,
            HeaderFooter => self.header_footer_settings.is_some(),
            SetCursorStyle(style) => self.cursor_settings.style == style,
            DualDialogue => self.dual_dialogue_target().is_some_and(|(_, dual)| dual),
            _ => false,
        };
        let storyboard_allowed = !self.session.document.kind.is_visual_workspace()
            || matches!(
                action,
                About
                    | Library
                    | Emojis
                    | Undo
                    | Redo
                    | Cut
                    | Copy
                    | SelectAll
                    | WriterPreferences
                    | Appearance(_)
                    | View(
                        crate::View::Home
                            | crate::View::Projects
                            | crate::View::Pages
                            | crate::View::TranscriptionLibrary
                    )
                    | File(
                        FileAction::New
                            | FileAction::NewNovel
                            | FileAction::NewAcademicWriting
                            | FileAction::NewMultiCamSitcom
                            | FileAction::NewStoryboard
                            | FileAction::NewPitchDeck
                            | FileAction::NewSubtitles
                            | FileAction::Sample
                            | FileAction::Open
                            | FileAction::OpenProject
                            | FileAction::Save
                            | FileAction::SaveAs
                            | FileAction::SaveProject
                            | FileAction::CloseDocument
                            | FileAction::Quit
                            | FileAction::Recover
                            | FileAction::ImportStoryboardSvg
                            | FileAction::ExportStoryboardSvg
                    )
            );
        let library_allowed = !in_transcriptions
            || matches!(
                action,
                About
                    | Library
                    | Emojis
                    | Cut
                    | Copy
                    | SelectAll
                    | Find
                    | Themes
                    | Appearance(_)
                    | View(_)
                    | Toggle(MenuToggle::Inspector)
                    | File(
                        FileAction::OpenTranscriptionFolder
                            | FileAction::ReloadTranscriptionFolder
                            | FileAction::ExportTranscriptionResults
                            | FileAction::Quit
                    )
            );
        MenuState {
            enabled: enabled && (storyboard_allowed || in_transcriptions) && library_allowed,
            checked,
        }
    }

    pub(crate) fn script_text_focus(&self, ctx: &egui::Context) -> bool {
        !self.session.document.kind.is_visual_workspace()
            && self.names_database.is_none()
            && self.dictionary.is_none()
            && self.proofreading.is_none()
            && self.pdf_export.is_none()
            && self.appearance_map.is_none()
            && self.rename_character.is_none()
            && self.gender_analysis.is_none()
            && !self.typewriter_settings_open
            && !self.cursor_settings_open
            && self.more_continues_settings.is_none()
            && self.header_footer_settings.is_none()
            && !self.table_read.open
            && matches!(self.view, View::Writing | View::Pages)
            && ctx.memory(|m| {
                m.focused()
                    .is_none_or(|id| id == egui::Id::unique(("paragraph", self.session.selected)))
            })
    }

    pub fn run_menu_action(&mut self, action: MenuAction, ctx: &egui::Context) {
        if !self.menu_action_state(action, ctx).enabled {
            return;
        }
        match action {
            MenuAction::File(action) => self.file_action = Some(action),
            MenuAction::Library => {
                if self.library_window.is_some() {
                    self.library_window = None;
                } else {
                    self.library_window = Some(Default::default());
                }
            }
            MenuAction::Fullscreen => {
                let fullscreen = ctx.input(|input| input.viewport().fullscreen.unwrap_or(false));
                ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!fullscreen));
            }
            MenuAction::Undo => {
                let pending = self.storyboard_has_pending_drawing();
                self.cancel_storyboard_gesture();
                if !pending {
                    self.session.undo();
                }
            }
            MenuAction::Redo => {
                self.cancel_storyboard_gesture();
                self.session.redo();
            }
            MenuAction::CopyFountain => self.copy_screenplay_text(ctx, false),
            MenuAction::CopyPlainText => self.copy_screenplay_text(ctx, true),
            MenuAction::PasteFountain => self.request_fountain_paste(ctx),
            MenuAction::Copy | MenuAction::Cut => {
                let cut = action == MenuAction::Cut;
                if self.session.document.kind.is_screenplay()
                    && self.script_text_focus(ctx)
                    && self.copy_formatted_text(ctx)
                {
                    if cut {
                        self.delete_context_selection(ctx);
                    }
                } else if self.script_text_focus(ctx) && self.all_selected {
                    ctx.copy_text(self.document_plain_text());
                    if cut {
                        self.clear_document();
                        self.all_selected = false;
                        self.active_selection = None;
                    }
                } else if self.script_text_focus(ctx)
                    && let Some((id, a, b)) = self.selected_char_range(ctx)
                    && let Some(paragraph) = self.session.document.paragraph(id)
                {
                    let chars: Vec<_> = paragraph.text.chars().collect();
                    let (a, b) = (a.min(chars.len()), b.min(chars.len()));
                    ctx.copy_text(chars[a..b].iter().collect());
                    if cut {
                        let text = chars[..a].iter().chain(chars[b..].iter()).collect();
                        self.command(Command::SetText { id, text });
                        self.active_selection = None;
                        let text_id = egui::Id::unique(("paragraph", id));
                        if let Some(mut state) = egui::text_edit::TextEditState::load(ctx, text_id)
                        {
                            state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::one(
                                    egui::text::CCursor::new(a),
                                )));
                            state.store(ctx, text_id);
                        }
                    }
                } else {
                    ctx.input_mut(|input| {
                        input.events.push(if cut {
                            egui::Event::Cut
                        } else {
                            egui::Event::Copy
                        })
                    });
                }
            }
            MenuAction::SelectAll => {
                if self.script_text_focus(ctx) {
                    self.select_all(ctx);
                } else {
                    ctx.input_mut(|input| {
                        input.events.push(egui::Event::Key {
                            key: egui::Key::A,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers: egui::Modifiers::COMMAND,
                        })
                    });
                }
            }
            MenuAction::Find if self.view == View::TranscriptionLibrary => {
                self.open_transcription_search()
            }
            MenuAction::Find => self.find_open = true,
            MenuAction::Emojis => self.open_emoji_picker(ctx),
            MenuAction::ArrangeSceneMappings => self.command(Command::ArrangeSceneMappings),
            MenuAction::View(View::TranscriptionLibrary) => self.open_transcription_library(),
            MenuAction::View(view) => {
                if view == View::TitlePage && self.view != View::TitlePage {
                    self.title_return_view = self.view;
                }
                self.view = view;
            }
            MenuAction::Cards(mode) => {
                self.view = View::Cards;
                self.card_mode = mode;
            }
            MenuAction::CardsAcross(columns) => self.cards_across = columns.clamp(1, 9),
            MenuAction::Split(split) => {
                self.split_view = split;
                self.show_script_view();
            }
            MenuAction::Appearance(mode) => self.switch_to_default_theme(ctx, mode),
            MenuAction::Themes => {
                self.themes_open = true;
            }
            MenuAction::Elements => self.open_elements_editor(),
            MenuAction::SmartTypes => self.open_smart_types_editor(),
            MenuAction::NamesDatabase => self.open_names_database(ctx),
            MenuAction::DictionaryThesaurus => self.open_dictionary(ctx, None),
            MenuAction::AppearanceMap => self.open_appearance_map(),
            MenuAction::GenderAnalysis => self.open_gender_analysis(),
            MenuAction::TableRead => self.open_table_read(),
            MenuAction::RenameCharacter => self.open_rename_character(),
            MenuAction::TypewriterSettings => self.typewriter_settings_open = true,
            MenuAction::SoundscapesSettings => self.soundscapes_open = true,
            MenuAction::CustomizeCursor => self.cursor_settings_open = true,
            MenuAction::MoreContinues => {
                self.more_continues_settings = Some(self.session.document.more_continues.clone());
            }
            MenuAction::WriterPreferences => self.open_writer_preferences(),
            MenuAction::PdfExportOptions => self.open_pdf_export_options(),
            MenuAction::HeaderFooter => {
                self.open_header_footer();
            }
            MenuAction::SetCursorStyle(style) => self.cursor_settings.style = style,
            MenuAction::Format(format) => self.menu_format_action(ctx, format),
            MenuAction::DualDialogue => self.toggle_dual_dialogue(),
            MenuAction::AddAlternateDialogue => self.command(Command::AddAlternateDialogue {
                id: self.session.selected,
            }),
            MenuAction::RemoveAlternateDialogue => self.command(Command::RemoveAlternateDialogue {
                id: self.session.selected,
            }),
            MenuAction::SetElement(name) => self.set_selected_element_name(name),
            MenuAction::InsertElement(name) => self.insert_element_after_selection(name),
            MenuAction::PageBreak => self.insert_page_break_after_selection(),
            MenuAction::NewBeat => self.new_beat = true,
            MenuAction::NewScene => self.insert_card_scene(),
            MenuAction::IncludeTitle => self.command(Command::SetTitle {
                title: self.session.document.title_page.clone(),
                include: !self.session.document.include_title_page,
            }),
            MenuAction::Proofing => self.next_proofing_issue(),
            MenuAction::Sprint => self.sprint_open = true,
            MenuAction::Production(action) => self.production_action(action, ctx),
            MenuAction::NumberScenes(locked) => self.command(Command::NumberScenes { locked }),
            MenuAction::About => self.about_dialog = true,
            MenuAction::Toggle(MenuToggle::Inspector)
                if self.view == View::TranscriptionLibrary =>
            {
                self.transcription_library.hide_inspector = self.inspector_is_shown();
            }
            MenuAction::Toggle(MenuToggle::Console) => {
                self.console_open = !self.console_open;
                if self.console_open {
                    ctx.memory_mut(|memory| {
                        memory.request_focus(egui::Id::unique("scrupulous-console-input"))
                    });
                }
            }
            MenuAction::Toggle(toggle) => {
                let value = match toggle {
                    MenuToggle::Inspector => &mut self.show_inspector,
                    MenuToggle::Console => &mut self.console_open,
                    MenuToggle::AiWorkstation => &mut self.show_ai_workstation,
                    MenuToggle::OutlinerToolbar => &mut self.show_outliner_toolbar,
                    MenuToggle::Ruler => &mut self.show_ruler,
                    MenuToggle::Invisibles => &mut self.show_invisibles,
                    MenuToggle::Typewriter => {
                        self.toggle_typewriter();
                        ctx.request_repaint();
                        return;
                    }
                    MenuToggle::FocusMode => {
                        self.toggle_focus_mode();
                        ctx.request_repaint();
                        return;
                    }
                    MenuToggle::Soundscapes => {
                        self.toggle_soundscapes();
                        ctx.request_repaint();
                        return;
                    }
                    MenuToggle::GridSnap => &mut self.board_snap,
                    MenuToggle::Spelling => &mut self.check_spelling,
                    MenuToggle::Grammar => &mut self.check_grammar,
                    MenuToggle::IgnoreUppercase => &mut self.proof_options.ignore_uppercase,
                    MenuToggle::IgnoreNumbers => &mut self.proof_options.ignore_numbers,
                };
                *value = !*value;
            }
        }
        ctx.request_repaint();
    }

    pub(crate) fn menu_format_action(&mut self, ctx: &egui::Context, format: FormatAction) {
        if self.session.document.kind == scrupulous_studio_doc::DocumentKind::PitchDeck {
            self.format_deck_selection(ctx, format);
            return;
        }
        if self.view != View::TitlePage {
            match format {
                FormatAction::Bold => self.format_toggle_marker(ctx, "**"),
                FormatAction::Italic => self.format_toggle_marker(ctx, "*"),
                FormatAction::Underline => self.format_toggle_marker(ctx, "_"),
                FormatAction::Strikethrough => self.format_toggle_marker(ctx, "~~"),
                FormatAction::ChangeCase => self.format_toggle_case(ctx),
            }
            return;
        }
        let field = self.title_field;
        let mut title = self.session.document.title_page.clone();
        let field_id = egui::Id::unique(("title-field", field));
        let range = egui::text_edit::TextEditState::load(ctx, field_id)
            .and_then(|state| state.cursor.char_range())
            .map(|r| {
                (
                    r.primary.index.0.min(r.secondary.index.0),
                    r.primary.index.0.max(r.secondary.index.0),
                )
            })
            .filter(|(a, b)| a < b);
        if let Some((a, b)) = range {
            let (text, a, b) = match format {
                FormatAction::ChangeCase => writing::toggle_selection_case(title.text(field), a, b),
                _ => writing::toggle_inline_marker(
                    title.text(field),
                    a,
                    b,
                    match format {
                        FormatAction::Bold => "**",
                        FormatAction::Italic => "*",
                        FormatAction::Underline => "_",
                        _ => "~~",
                    },
                ),
            };
            *title.text_mut(field) = text;
            if let Some(mut state) = egui::text_edit::TextEditState::load(ctx, field_id) {
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(a),
                        egui::text::CCursor::new(b),
                    )));
                state.store(ctx, field_id);
            }
        } else {
            let mut style = title.format(field);
            match format {
                FormatAction::Bold => style.style.bold = !style.style.bold,
                FormatAction::Italic => style.style.italic = !style.style.italic,
                FormatAction::Underline => style.style.underline = !style.style.underline,
                FormatAction::Strikethrough => style.strikethrough = !style.strikethrough,
                FormatAction::ChangeCase => {
                    style.uppercase = !style.uppercase;
                    if style.uppercase {
                        *title.text_mut(field) = title.text(field).to_uppercase();
                    }
                }
            }
            title.formats.insert(field, style);
        }
        self.command(Command::SetTitle {
            title,
            include: true,
        });
    }

    pub fn menu_sync_hash(&self, ctx: &egui::Context, pending: bool) -> u64 {
        use std::hash::Hasher;
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        hasher.write_u64(self.session.generation);
        hasher.write_u64(self.session.selected);
        hasher.write_u8(self.session.can_undo() as u8);
        hasher.write_u8(self.session.can_redo() as u8);
        hasher.write_u8(self.unsaved() as u8);
        hasher.write_u8(self.has_document() as u8);
        hasher.write_u8(self.view as u8);
        hasher.write_u8(self.split_view as u8);
        hasher.write_u8(self.theme_mode as u8);
        hasher.write_u8(self.card_mode as u8);
        hasher.write_u8(pending as u8);
        hasher.write_u8(self.all_selected as u8);
        hasher.write_u8(self.multi_selection.is_some() as u8);
        hasher.write_u8(self.selected_char_range(ctx).is_some() as u8);
        hasher.write_u8(self.can_format_deck_text() as u8);
        hasher.write_u8(self.script_text_focus(ctx) as u8);
        hasher.write_u8(self.close_dialog.is_some() as u8);
        hasher.write_u8(self.elements_editor.is_some() as u8);
        hasher.write_u8(self.smart_types_editor.is_some() as u8);
        hasher.write_u8(self.themes_open as u8);
        hasher.write_u8(self.library_window.is_some() as u8);
        hasher.write_u8(self.production_dialog.is_some() as u8);
        hasher.write_u8(self.names_database.is_some() as u8);
        hasher.write_u8(self.dictionary.is_some() as u8);
        hasher.write_u8(self.proofreading.is_some() as u8);
        hasher.write_u8(self.pdf_export.is_some() as u8);
        hasher.write_u8(self.appearance_map.is_some() as u8);
        hasher.write_u8(self.rename_character.is_some() as u8);
        hasher.write_u8(self.gender_analysis.is_some() as u8);
        hasher.write_u8(self.typewriter_settings_open as u8);
        hasher.write_u8(self.cursor_settings_open as u8);
        hasher.write_u8(self.more_continues_settings.is_some() as u8);
        hasher.write_u8(self.header_footer_settings.is_some() as u8);
        hasher.write_u8(self.writer_preferences_open as u8);
        hasher.write_u8(self.recovery_path.is_some() as u8);
        hasher.write_u8(self.show_ruler as u8);
        hasher.write_u8(self.show_invisibles as u8);
        hasher.write_u8(self.inspector_is_shown() as u8);
        hasher.write_u8(self.ai_workstation_supported() as u8);
        hasher.write_u8(self.show_ai_workstation as u8);
        hasher.write_u8(self.ai_workstation_input_focused(ctx) as u8);
        hasher.write_u8(self.transcription_library.is_loading() as u8);
        hasher.write_u8(self.transcription_library.can_reload() as u8);
        hasher.write_u8(self.transcription_library.has_results() as u8);
        hasher.write_usize(self.cards_across);
        hasher.write_u8(self.board_snap as u8);
        hasher.write_u8(self.focus_mode_active() as u8);
        hasher.write_u8(self.typewriter.enabled as u8);
        hasher.write_u8(self.typewriter.center_caret as u8);
        hasher.write_u8(self.typewriter.position as u8);
        hasher.write_u8(self.typewriter.marker as u8);
        hasher.write_u8(self.element_picker_active.is_some() as u8);
        hasher.write_usize(self.element_picker_selection);
        hasher.write_u8(self.cursor_settings.style as u8);
        hasher.write_u8(self.current_scene_id().is_some() as u8);
        hasher.write_u8(self.dual_dialogue_target().is_some() as u8);
        if let Some(focused) = ctx.memory(|m| m.focused()) {
            hasher.write_u64(focused.value());
        } else {
            hasher.write_u64(0);
        }
        if let Some(p) = self.session.document.paragraph(self.session.selected) {
            hasher.write_u8(p.kind as u8);
            hasher.write_u8(p.omitted as u8);
            hasher.write_u8(p.dual as u8);
        }
        hasher.write_usize(self.session.document.revisions.len());
        hasher.write_usize(self.session.document.locked_pages.len());
        hasher.finish()
    }
}
