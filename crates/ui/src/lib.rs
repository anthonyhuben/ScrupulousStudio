//! Native Scrupulous user interface.
mod about;
mod ai_workstation;
pub use ai_workstation::{
    AI_WORKSTATION_NAME, SceneSnapshot, chat_screenplay_source, eligible_heading, scene_at_cursor,
};
mod appearance;
mod appearances;
mod backups;
mod chrome;
mod clipboard;
pub mod close_dialog;
mod console;
mod dictionary;
mod elements;
mod emoji_picker;
mod gender;
mod header_footer;
mod home;
mod icons;
pub mod inspector;
pub use inspector::InspectorMode;
mod invisibles;
mod menu;
mod more_continues;
mod names;
pub use names::known_character_name;
mod open_peeps;
mod writer_preferences;
pub use menu::{FormatAction, MenuAction, MenuState, MenuToggle};
pub use subtitle_editor::SubtitleTranscriptionCue;
mod editor_state;
mod export_options;
mod pdf_export;
mod pdf_import;
pub use pdf_import::{PdfImportPreview, PdfImportSnapshot, PdfPreviewImage};
mod pdf_import_review;
pub use pdf_import_review::{PdfImportReview, PdfImportReviewAction};
mod planning;
mod production;
mod proof_cache;
mod proofreading;
mod quick_query;
pub use quick_query::QuickQueryProvider;
mod rename;
mod revisions;
mod scene_mapping;
mod settings_window;
pub use revisions::ProductionAction;
mod projects;
pub use projects::is_document_empty;
mod smart_types;
pub mod snapshot;
#[cfg(test)]
mod tests;
mod theme;
pub use close_dialog::{CloseDialogChoice, CloseDialogState};
pub use theme::{
    Appearance, CustomTheme, DocumentTheme, ThemeDetails, ThemeGroup, ThemeMode, ToolbarIconColor,
    UiColor, UiColorSource,
};
mod title_page;
mod typewriter;
pub use typewriter::{TypewriterMarker, TypewriterPosition, TypewriterSettings};
mod soundscape;
pub use scrupulous_soundscapes::{
    MusicalInstrument, MusicalNote, SoundscapeSettings, TypewriterSound,
};
mod table_read;
pub use table_read::{SpeechRequest, SpeechVoice, TableReadSettings};
mod cursor;
mod sprint_timer;
pub use cursor::{CursorBlink, CursorColor, CursorSettings, CursorStyle};
pub mod draft_compare;
pub use draft_compare::DraftCompareDialog;
mod pitch_deck;
mod storyboard;
mod subtitle_editor;
mod transcription_library;
mod writing;

use egui::{Color32, FontId, Frame, Panel, RichText, Vec2};
use scrupulous_studio_doc::{
    Color, DisplayFontWeights, Document, Element, Id, NovelFont, SavedCursorPosition,
    ScreenplayFont,
};
use scrupulous_studio_engine::{Command, Session};
use std::path::PathBuf;

pub const INK: Color32 = Color32::from_rgb(20, 20, 20);
pub const TEAL: Color32 = theme::ACCENT_LIGHT;
pub const MUTED: Color32 = Color32::from_rgb(115, 115, 115);
pub const CANVAS: Color32 = Color32::WHITE;
pub const PAPER: Color32 = Color32::WHITE;
pub const PANEL: Color32 = Color32::from_rgb(239, 239, 239);
const UI_FONT_FAMILY: &str = ScreenplayFont::ScrupulousScreenplaySans.family_name();
const UI_BOLD_FONT_FAMILY: &str = "Scrupulous Screenplay Sans Bold";

pub fn color(c: Color) -> Color32 {
    Color32::from_rgb(c.0, c.1, c.2)
}
pub fn doc_color(c: [u8; 3]) -> Color {
    Color(c[0], c[1], c[2])
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SubtitleVideoToolbarState {
    pub project_open: bool,
    pub project_saved: bool,
    pub can_create_screenplay: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubtitleVideoToolbarAction {
    Workspace,
    OpenProject,
    ImportVideo,
    SaveProject,
    CreateScreenplay,
    CloseProject,
}

pub(crate) fn proofing_context(
    document: &scrupulous_studio_doc::Document,
    paragraph: &scrupulous_studio_doc::Paragraph,
) -> scrupulous_suggest::ProofingContext {
    use scrupulous_suggest::{NovelContext, ProofingContext, ScreenplayContext};

    let element = paragraph.kind;

    if document.kind.is_long_form() {
        let named_element = document.element_name(paragraph);
        let context = match named_element {
            "Poetry / Verse" => NovelContext::Verse,
            "Chapter Title" | "Chapter Subtitle" | "Part Heading" => NovelContext::Heading,
            "Scene Break" | "Dedication" | "The End" | "Epigraph" | "Attribution" => {
                NovelContext::Other
            }
            _ => match element {
                Element::SceneHeading => NovelContext::Heading,
                Element::Centered => NovelContext::Other,
                Element::Parenthetical => NovelContext::Other,
                Element::Dialogue => NovelContext::Dialogue,
                _ => NovelContext::Prose,
            },
        };
        return ProofingContext::Novel(context);
    }
    if !document.kind.is_screenplay() {
        return ProofingContext::Screenplay(ScreenplayContext::Action);
    }

    let context = match element {
        Element::Action => ScreenplayContext::Action,
        Element::Dialogue => ScreenplayContext::Dialogue,
        Element::Parenthetical => ScreenplayContext::Parenthetical,
        Element::SceneHeading => ScreenplayContext::SceneHeading,
        Element::Character => ScreenplayContext::CharacterCue,
        Element::Transition => ScreenplayContext::Transition,
        Element::Shot => ScreenplayContext::Shot,
        _ => ScreenplayContext::Other,
    };
    ProofingContext::Screenplay(context)
}
fn styled_font_name(family: &str, bold: bool, italic: bool, weight: u16) -> String {
    let suffix = match (bold, italic) {
        (false, false) => "",
        (true, false) => " Bold",
        (false, true) => " Italic",
        (true, true) => " Bold Italic",
    };
    if weight == DisplayFontWeights::DEFAULT.weight(bold) {
        format!("{family}{suffix}")
    } else {
        format!("{family}{suffix} {weight}")
    }
}

fn family_font(
    family: &str,
    size: f32,
    style: &scrupulous_studio_doc::TextStyle,
    weights: DisplayFontWeights,
) -> FontId {
    FontId::new(
        size,
        egui::FontFamily::Name(
            styled_font_name(family, style.bold, style.italic, weights.weight(style.bold)).into(),
        ),
    )
}

pub fn screenplay_font(
    family: ScreenplayFont,
    size: f32,
    style: &scrupulous_studio_doc::TextStyle,
) -> FontId {
    family_font(
        family.family_name(),
        size,
        style,
        DisplayFontWeights::DEFAULT,
    )
}

pub fn script_font(size: f32, style: &scrupulous_studio_doc::TextStyle) -> FontId {
    screenplay_font(ScreenplayFont::ScrupulousScreenplay, size, style)
}

fn document_display_family(document: &Document) -> &'static str {
    if document.kind.is_novel() {
        document.writer_preferences.novel_font.family_name()
    } else if document.kind.is_academic_writing() {
        document.writer_preferences.academic_font.family_name()
    } else if document.kind.is_screenplay() {
        document.writer_preferences.screenplay_font.family_name()
    } else {
        ScreenplayFont::ScrupulousScreenplay.family_name()
    }
}

fn document_display_weights(document: &Document) -> DisplayFontWeights {
    if document.kind.is_novel() {
        document.writer_preferences.novel_font_weights
    } else if document.kind.is_academic_writing() {
        document.writer_preferences.academic_font_weights
    } else if document.kind.is_screenplay() {
        document.writer_preferences.screenplay_font_weights
    } else {
        DisplayFontWeights::DEFAULT
    }
}

fn document_display_font(
    document: &Document,
    size: f32,
    style: &scrupulous_studio_doc::TextStyle,
) -> FontId {
    family_font(
        document_display_family(document),
        size,
        style,
        document_display_weights(document),
    )
}

pub fn document_font(
    document: &Document,
    size: f32,
    style: &scrupulous_studio_doc::TextStyle,
) -> FontId {
    document_display_font(document, size, style)
}

pub fn novel_font(size: f32, style: &scrupulous_studio_doc::TextStyle) -> FontId {
    family_font(
        NovelFont::ScrupulousNovel.family_name(),
        size,
        style,
        DisplayFontWeights::DEFAULT,
    )
}

pub fn ui_font(size: f32, style: &scrupulous_studio_doc::TextStyle) -> FontId {
    screenplay_font(ScreenplayFont::ScrupulousScreenplaySans, size, style)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Home,
    Projects,
    Schedule,
    Writing,
    Pages,
    SubtitleEditor,
    TranscriptionLibrary,
    Board,
    SceneMapping,
    Cards,
    Reports,
    TitlePage,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub(crate) enum WorkspaceTab {
    TranscriptionLibrary,
    Document(Id),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SplitView {
    None,
    Vertical,
    Horizontal,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum IndexCardMode {
    #[default]
    Script,
    Summary,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileAction {
    New,
    NewNovel,
    NewAcademicWriting,
    NewMultiCamSitcom,
    NewStoryboard,
    NewPitchDeck,
    NewSubtitles,
    OpenTranscriptionFolder,
    ReloadTranscriptionFolder,
    ExportTranscriptionResults,
    AddPitchDeckPhoto(Id),
    SetPitchDeckBackgroundImage(Id),
    Sample,
    Open,
    Save,
    SaveAs,
    CloseDocument,
    Export(&'static str),
    ExportMp4Video,
    ExportRasterPdf(scrupulous_switcher::pdf::RasterPdfMode),
    ExportRasterPdfWithOptions(scrupulous_switcher::pdf::RasterPdfMode),
    ExportPdfWithOptions,
    ExportFormat(scrupulous_switcher::ExportFormat),
    ImportFormat(scrupulous_switcher::ImportFormat),
    ImportStoryboardSvg,
    ExportStoryboardSvg,
    ImportSubtitleVideo,
    AddPdfDebugCorrection,
    Recover,
    Quit,
    SaveProject,
    OpenProject,
    ExportSchedule,
    ExportAppearances(&'static str, bool),
    ExportGenderAnalysis,
    BatchWatermark,
    InsertTitleImage,
    PrintTitlePage,
    BackupVault,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MultiSelection {
    pub anchor_id: Id,
    pub anchor_char: usize,
    pub head_id: Id,
    pub head_char: usize,
}

#[derive(Clone, Copy)]
pub(crate) struct OrderedSelection {
    pub start_id: Id,
    pub start_char: usize,
    pub start_index: usize,
    pub end_id: Id,
    pub end_char: usize,
    pub end_index: usize,
}

impl MultiSelection {
    pub fn ordered(&self, doc: &scrupulous_studio_doc::Document) -> Option<(Id, usize, Id, usize)> {
        let i_a = doc.paragraphs.iter().position(|p| p.id == self.anchor_id)?;
        let i_h = doc.paragraphs.iter().position(|p| p.id == self.head_id)?;
        if i_a < i_h {
            Some((
                self.anchor_id,
                self.anchor_char,
                self.head_id,
                self.head_char,
            ))
        } else if i_a > i_h {
            Some((
                self.head_id,
                self.head_char,
                self.anchor_id,
                self.anchor_char,
            ))
        } else {
            let start_char = self.anchor_char.min(self.head_char);
            let end_char = self.anchor_char.max(self.head_char);
            Some((self.anchor_id, start_char, self.anchor_id, end_char))
        }
    }

    pub(crate) fn ordered_with_indices(
        &self,
        indices: &std::collections::HashMap<Id, usize>,
    ) -> Option<OrderedSelection> {
        let anchor_index = *indices.get(&self.anchor_id)?;
        let head_index = *indices.get(&self.head_id)?;
        if anchor_index < head_index {
            Some(OrderedSelection {
                start_id: self.anchor_id,
                start_char: self.anchor_char,
                start_index: anchor_index,
                end_id: self.head_id,
                end_char: self.head_char,
                end_index: head_index,
            })
        } else if anchor_index > head_index {
            Some(OrderedSelection {
                start_id: self.head_id,
                start_char: self.head_char,
                start_index: head_index,
                end_id: self.anchor_id,
                end_char: self.anchor_char,
                end_index: anchor_index,
            })
        } else {
            let start_char = self.anchor_char.min(self.head_char);
            let end_char = self.anchor_char.max(self.head_char);
            Some(OrderedSelection {
                start_id: self.anchor_id,
                start_char,
                start_index: anchor_index,
                end_id: self.anchor_id,
                end_char,
                end_index: anchor_index,
            })
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct WritingCache {
    pub document_id: Id,
    pub generation: u64,
    pub para_count: usize,
    pub scale_bits: u32,
    pub ppp_bits: u32,
    pub paper_height_bits: u32,
    pub paged: bool,
    pub numbers: std::sync::Arc<std::collections::BTreeMap<Id, String>>,
    pub script_chars: std::sync::Arc<std::collections::HashSet<String>>,
    pub page_groups: std::sync::Arc<Vec<Vec<usize>>>,
    pub paragraph_indices: std::sync::Arc<std::collections::HashMap<Id, usize>>,
    pub height_estimates: std::sync::Arc<Vec<(u64, f32)>>,
    pub tags_by_paragraph: std::sync::Arc<std::collections::HashMap<Id, Vec<String>>>,
}

#[derive(Clone, Default)]
pub struct ControlRects {
    #[cfg(any(test, debug_assertions))]
    pub(crate) inner: std::collections::BTreeMap<String, egui::Rect>,
}

impl ControlRects {
    #[inline]
    pub fn insert(&mut self, key: String, value: egui::Rect) {
        #[cfg(any(test, debug_assertions))]
        self.inner.insert(key, value);
        #[cfg(not(any(test, debug_assertions)))]
        {
            let _ = (key, value);
        }
    }

    #[inline]
    pub fn clear(&mut self) {
        #[cfg(any(test, debug_assertions))]
        self.inner.clear();
    }

    #[inline]
    pub fn contains_key(&self, _key: &str) -> bool {
        #[cfg(any(test, debug_assertions))]
        return self.inner.contains_key(_key);
        #[cfg(not(any(test, debug_assertions)))]
        false
    }

    #[inline]
    pub fn get(&self, _key: &str) -> Option<&egui::Rect> {
        #[cfg(any(test, debug_assertions))]
        return self.inner.get(_key);
        #[cfg(not(any(test, debug_assertions)))]
        None
    }

    #[inline]
    #[cfg(any(test, debug_assertions))]
    pub fn keys(&self) -> std::collections::btree_map::Keys<'_, String, egui::Rect> {
        self.inner.keys()
    }

    #[inline]
    #[cfg(not(any(test, debug_assertions)))]
    pub fn keys(&self) -> std::iter::Empty<&String> {
        std::iter::empty()
    }

    #[inline]
    #[cfg(any(test, debug_assertions))]
    pub fn iter(&self) -> std::collections::btree_map::Iter<'_, String, egui::Rect> {
        self.inner.iter()
    }

    #[inline]
    #[cfg(not(any(test, debug_assertions)))]
    pub fn iter(&self) -> std::iter::Empty<(&String, &egui::Rect)> {
        std::iter::empty()
    }

    #[inline]
    pub fn len(&self) -> usize {
        #[cfg(any(test, debug_assertions))]
        return self.inner.len();
        #[cfg(not(any(test, debug_assertions)))]
        0
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl std::ops::Index<&str> for ControlRects {
    type Output = egui::Rect;
    fn index(&self, key: &str) -> &Self::Output {
        #[cfg(any(test, debug_assertions))]
        return &self.inner[key];
        #[cfg(not(any(test, debug_assertions)))]
        {
            let _ = key;
            const ZERO: egui::Rect = egui::Rect::ZERO;
            &ZERO
        }
    }
}

pub struct ScriptApp {
    storyboard_state: storyboard::StoryboardState,
    transcription_library: transcription_library::LibraryView,
    pitch_deck_state: pitch_deck::PitchDeckState,
    pub session: Session,
    pub library: scrupulous_studio_doc::Library,
    pub saved_library: scrupulous_studio_doc::Library,
    pub library_path: Option<PathBuf>,
    pub active_project: Id,
    pub project_selected: Id,
    pub active_document: Id,
    pub(crate) open_documents: Vec<Id>,
    workspace_epoch: u64,
    pub ai_workstation_available: bool,
    pub show_ai_workstation: bool,
    pub subtitle_transcription_available: bool,
    pub show_subtitle_transcription: bool,
    pub(crate) tab_order: Vec<WorkspaceTab>,
    pub project_name: String,
    pub document_name: String,
    pub new_document_template: scrupulous_studio_doc::DocumentTemplate,
    pub show_archived: bool,
    pub tag_category: String,
    pub tag_item: String,
    pub version_name: String,
    pub view: View,
    pub native_menu: bool,
    window_minimize_handler: Option<fn()>,
    pub mp4_export_available: bool,
    pub file_action: Option<FileAction>,
    pub(crate) elements_editor: Option<elements::ElementsEditor>,
    pub(crate) smart_types_editor: Option<smart_types::SmartTypesEditor>,
    pub(crate) names_database: Option<names::NamesDatabase>,
    pub(crate) dictionary: Option<dictionary::DictionaryThesaurus>,
    pub(crate) dictionary_text_scale: f32,
    pub(crate) appearance_map: Option<appearances::AppearanceMap>,
    pub(crate) rename_character: Option<rename::RenameCharacter>,
    pub(crate) gender_analysis: Option<gender::GenderWindow>,
    pub appearance_patterns: Vec<scrupulous_studio_engine::appearances::Pattern>,
    pub(crate) completion_active: Option<Id>,
    pub(crate) completion_cache: Option<smart_types::CompletionCache>,
    pub(crate) completion_word_index: scrupulous_studio_engine::smart_types::CompletionWordIndex,
    pub(crate) completion_selection: usize,
    pub(crate) completion_selection_by_keyboard: bool,
    pub(crate) completion_scroll_target: Option<usize>,
    pub(crate) completion_dismissed: bool,
    pub(crate) completion_rect: Option<egui::Rect>,
    pub(crate) completion_source_rect: Option<egui::Rect>,
    pub(crate) element_picker_active: Option<(Id, Id)>,
    pub(crate) element_picker_selection: usize,
    pub(crate) element_picker_rect: Option<egui::Rect>,
    pub(crate) element_picker_source_rect: Option<egui::Rect>,
    pub status: String,
    pub error: Option<String>,
    pub dark: bool,
    pub theme_mode: ThemeMode,
    pub document_theme: DocumentTheme,
    pub custom_theme: CustomTheme,
    custom_theme_details: ThemeDetails,
    ui_color: UiColor,
    pub toolbar_icon_color: ToolbarIconColor,
    pub themes_open: bool,
    pub show_outliner_toolbar: bool,
    pub focus_mode: bool,
    pub typewriter: TypewriterSettings,
    pub typewriter_audio_status: Option<String>,
    pub typewriter_settings_open: bool,
    pub(crate) typewriter_cursor: Option<(Id, Id, usize, u64, Vec2, f32)>,
    pub(crate) typewriter_sounds: Vec<TypewriterSound>,
    pub(crate) typing_animation: typewriter::TypingAnimation,
    pub soundscapes: SoundscapeSettings,
    pub(crate) musical_notes: Vec<MusicalNote>,
    pub soundscapes_audio_status: Option<String>,
    pub soundscapes_open: bool,
    pub(crate) table_read: table_read::TableReadState,
    pub typing_occurred: bool,
    pub split_view: SplitView,
    pub timeline_zoom: f32,
    pub outliner_controls_locked: bool,
    pub collaboration_open: bool,
    pub sprint_open: bool,
    sprint_custom_open: bool,
    pub sprint_minutes: u32,
    pub sprint_started: Option<f64>,
    pub sprint_start_words: usize,
    pub sprint_input: String,
    pub sprint_notified: bool,
    pub cursor_settings: CursorSettings,
    pub cursor_settings_open: bool,
    pub writer_preferences: scrupulous_studio_doc::WriterPreferences,
    pub(crate) writer_preferences_open: bool,
    quick_query_facts: quick_query::QuickQueryFacts,
    pub(crate) uncensored_confirmation_open: bool,
    pub(crate) wiktionary_confirmation_open: bool,
    pub(crate) adaptive_import_confirmation_open: bool,
    pub(crate) pending_default_save_format: Option<scrupulous_studio_doc::DefaultSaveFormat>,
    pub(crate) writer_preferences_section: writer_preferences::PreferencesSection,
    pub(crate) pdf_export: Option<pdf_export::PdfExportWindow>,
    pub(crate) pending_pdf_export: Option<(Id, scrupulous_switcher::pdf::PdfExportOptions)>,
    pub(crate) export_options: Option<export_options::ExportOptionsWindow>,
    pub(crate) pending_export_options: Option<(
        Id,
        scrupulous_switcher::ExportFormat,
        scrupulous_switcher::DocumentExportOptions,
    )>,
    pub(crate) print_format_review: Option<pdf_export::PrintFormatReview>,
    pub(crate) skip_format_scan_once: bool,
    pub(crate) more_continues_settings: Option<scrupulous_studio_doc::MoreContinuesSettings>,
    pub(crate) header_footer_settings: Option<scrupulous_studio_doc::HeaderFooterSettings>,
    pub header_footer_tab: usize,
    pub(crate) header_footer_zone: usize,
    pub console_open: bool,
    pub(crate) console_input: String,
    pub(crate) console_output: Vec<String>,
    pub(crate) console_filter: String,
    pub(crate) console_history: Vec<String>,
    pub(crate) console_history_position: Option<usize>,
    pub(crate) console_history_draft: String,
    command_since: Option<f64>,
    applied_dark: Option<bool>,
    applied_theme: Option<ThemeMode>,
    applied_document_theme: Option<DocumentTheme>,
    applied_ui_color: Option<UiColor>,
    pub(crate) control_rects: ControlRects,
    pub show_inspector: bool,
    pub inspector_tab: usize,
    pub inspector_filter: String,
    pub inspector_show_omitted: bool,
    pub inspector_unmapped_only: bool,
    pub inspector_notes_filter: usize,
    pub inspector_cast_sort: usize,
    pub(crate) inspector_cache: Option<inspector::InspectorCache>,
    pub show_ruler: bool,
    pub show_invisibles: bool,
    pub zoom: f32,
    pub page_zoom_locked: bool,
    pub fit_page_width: bool,
    pub scroll_to: Option<Id>,
    pub scroll_align: Option<egui::Align>,
    pub(crate) preferred_cursor_col: Option<usize>,
    pub title_zoom: f32,
    pub title_field: scrupulous_studio_doc::TitleField,
    pub(crate) title_return_view: View,
    pub(crate) title_image_cache: Option<(u64, egui::TextureHandle)>,
    pub(crate) open_peeps_picker: bool,
    pub(crate) open_peeps_search: String,
    pub(crate) open_peeps_kind: usize,
    pub(crate) open_peeps_selection: Option<usize>,
    pub(crate) open_peeps_preview_cache: std::collections::HashMap<usize, egui::TextureHandle>,
    pub about_dialog: bool,
    about_section: usize,
    pub batch_watermark_open: bool,
    pub batch_watermark_custom_enabled: bool,
    pub batch_watermark_custom: String,
    pub batch_watermark_recipients: String,
    pub batch_watermark_random_noise: bool,
    pub batch_watermark_presets: [bool; 4],
    pub(crate) emoji_picker_open: bool,
    pub(crate) emoji_picker_search: String,
    pub(crate) emoji_picker_category: usize,
    pub(crate) emoji_picker_target: Option<egui::Id>,
    pub(crate) pending_emoji_insert: Option<(egui::Id, String)>,
    pub find_open: bool,
    pub query: String,
    pub replacement: String,
    pub match_case: bool,
    pub find_element_filter_enabled: bool,
    pub find_element: Option<String>,
    pub search_index: usize,
    pub note_input: String,
    pub(crate) script_note_target: Option<Id>,
    pub beat_selected: Option<Id>,
    pub card_mode: IndexCardMode,
    pub cards_across: usize,
    pub board_zoom: f32,
    pub scene_mapping_zoom: f32,
    pub(crate) scene_mapping_drag: Option<(Id, egui::Pos2)>,
    pub board_snap: bool,
    pub(crate) card_dragged: Option<Id>,
    pub(crate) production_dialog: Option<revisions::ProductionDialog>,
    pub revision_name: String,
    pub revision_date: String,
    pub revision_color: [u8; 3],
    pub new_beat: bool,
    pub recovery_path: Option<PathBuf>,
    pub(crate) backup_vault_root: Option<PathBuf>,
    pub(crate) backup_vault_window: Option<backups::BackupVaultWindow>,
    pub(crate) backup_restore_request: Option<(PathBuf, PathBuf)>,
    pub(crate) last_space_press: Option<(Id, f64, usize)>,
    pub(crate) active_selection: Option<(Id, usize, usize)>,
    pub(crate) multi_selection: Option<MultiSelection>,
    pub(crate) is_dragging_multi: bool,
    pub(crate) fountain_paste: Option<clipboard::PasteTarget>,
    pub(crate) formatted_paste: Option<scrupulous_switcher::clipboard::DetectedPaste>,
    pub(crate) paste_source: scrupulous_switcher::clipboard::PasteSource,
    pub(crate) clipboard_output: Option<scrupulous_switcher::clipboard::ClipboardText>,
    pub(crate) all_selected: bool,
    pub(crate) writing_heights: Vec<(u64, f32)>,
    pub(crate) writing_cache: Option<WritingCache>,
    pub(crate) proof_cache: proof_cache::ProofCache,
    pub(crate) editor_states: editor_state::EditorStates,
    pub(crate) proofreading_last_edit: Option<f64>,
    pub check_spelling: bool,
    pub check_grammar: bool,
    pub proof_options: scrupulous_suggest::Options,
    pub(crate) proofreading_word_input: String,
    pub(crate) proofreading_ignore_input: String,
    pub(crate) proofreading: Option<proofreading::ProofreadingReview>,
    pub close_dialog: Option<close_dialog::CloseDialogState>,
    pub close_dialog_choice: Option<close_dialog::CloseDialogChoice>,
    pub(crate) draft_compare: Option<DraftCompareDialog>,
    pub(crate) pending_cursor: Option<(Id, usize)>,
}
impl ScriptApp {
    pub fn without_document() -> Self {
        let mut app = Self::new(Session::blank());
        if let Some(project) = app.library.projects.first_mut() {
            project.name = "Screenplays".into();
            project.documents.clear();
        }
        app.saved_library = app.library.clone();
        app.active_project = 0;
        app.active_document = 0;
        app.open_documents.clear();
        app.view = View::Home;
        app.status = "No document open".into();
        app
    }
    pub fn has_document(&self) -> bool {
        self.active_document != 0
    }
    pub fn reset_document_caches(&mut self) {
        self.storyboard_state = storyboard::StoryboardState::default();
        self.pitch_deck_state = pitch_deck::PitchDeckState::default();
        self.editor_states.reset();
        self.completion_cache = None;
        self.completion_word_index =
            scrupulous_studio_engine::smart_types::CompletionWordIndex::default();
        self.completion_selection = 0;
        self.completion_selection_by_keyboard = false;
        self.completion_scroll_target = None;
        self.completion_dismissed = false;
        self.writing_cache = None;
        self.writing_heights = Vec::new();
        self.proof_cache = Default::default();
        self.proofreading_last_edit = None;
        self.inspector_cache = None;
        self.title_image_cache = None;
        self.print_format_review = None;
        self.skip_format_scan_once = false;
    }
    fn show_script_view(&mut self) {
        if !matches!(
            self.view,
            View::Writing | View::Pages | View::SubtitleEditor
        ) {
            self.view = View::Pages;
        }
    }
    pub fn new(mut session: Session) -> Self {
        let writer_preferences = session.document.writer_preferences.clone();
        let saved_cursor = writer_preferences
            .save_cursor_position
            .then_some(session.document.saved_cursor_position)
            .flatten()
            .and_then(|saved| {
                session
                    .document
                    .paragraph(saved.paragraph)
                    .map(|paragraph| {
                        (
                            saved.paragraph,
                            saved.offset.min(paragraph.text.chars().count()),
                        )
                    })
            });
        if let Some((paragraph, _)) = saved_cursor {
            session.select(paragraph);
        }
        let check_spelling = writer_preferences.spell_checking;
        let check_grammar = writer_preferences.grammar_checking;
        let mut proof_options = scrupulous_suggest::Options::default();
        proof_options.ignore_uppercase = writer_preferences.ignore_uppercase_words;
        proof_options.ignore_numbers = writer_preferences.ignore_words_with_numbers;
        proof_options.check_repeated_words = writer_preferences.flag_repeated_words;
        proof_options.check_punctuation = writer_preferences.proofread_punctuation;
        proof_options.check_formatting = writer_preferences.proofread_formatting;
        proof_options.check_grammar_rules = writer_preferences.proofread_grammar;
        proof_options.check_word_choice = writer_preferences.proofread_word_choice;
        proof_options.avoid_contractions_in_action =
            writer_preferences.avoid_contractions_in_action;
        let mut library = scrupulous_studio_doc::Library::from_document(session.document.clone());
        if let Some(d) = library
            .projects
            .first_mut()
            .and_then(|p| p.documents.first_mut())
        {
            d.path = session.path.clone();
        }
        Self {
            library: library.clone(),
            storyboard_state: storyboard::StoryboardState::default(),
            transcription_library: Default::default(),
            pitch_deck_state: pitch_deck::PitchDeckState::default(),
            saved_library: library,
            library_path: None,
            active_project: 1,
            project_selected: 1,
            active_document: 2,
            open_documents: vec![2],
            workspace_epoch: 0,
            ai_workstation_available: false,
            show_ai_workstation: false,
            subtitle_transcription_available: false,
            show_subtitle_transcription: false,
            tab_order: Vec::new(),
            project_name: String::new(),
            document_name: String::new(),
            new_document_template: scrupulous_studio_doc::DocumentTemplate::Screenplay,
            show_archived: false,
            tag_category: "Props".into(),
            tag_item: String::new(),
            version_name: "Draft 1".into(),
            session,
            view: View::Pages,
            native_menu: false,
            window_minimize_handler: None,
            mp4_export_available: false,
            file_action: None,
            elements_editor: None,
            smart_types_editor: None,
            names_database: None,
            dictionary: None,
            dictionary_text_scale: 1.0,
            appearance_map: None,
            rename_character: None,
            gender_analysis: None,
            appearance_patterns: Vec::new(),
            completion_active: None,
            completion_cache: None,
            completion_word_index:
                scrupulous_studio_engine::smart_types::CompletionWordIndex::default(),
            completion_selection: 0,
            completion_selection_by_keyboard: false,
            completion_scroll_target: None,
            completion_dismissed: false,
            completion_rect: None,
            completion_source_rect: None,
            element_picker_active: None,
            element_picker_selection: 0,
            element_picker_rect: None,
            element_picker_source_rect: None,
            status: "Ready to write".into(),
            error: None,
            dark: ThemeMode::default().is_dark(),
            theme_mode: ThemeMode::default(),
            document_theme: DocumentTheme::default(),
            custom_theme: CustomTheme::default(),
            custom_theme_details: ThemeDetails::default(),
            ui_color: UiColor::default(),
            toolbar_icon_color: ToolbarIconColor::default(),
            themes_open: false,
            show_outliner_toolbar: true,
            focus_mode: false,
            typewriter: TypewriterSettings::default(),
            typewriter_audio_status: None,
            typewriter_settings_open: false,
            typewriter_cursor: None,
            typewriter_sounds: Vec::new(),
            typing_animation: typewriter::TypingAnimation::default(),
            soundscapes: SoundscapeSettings::default(),
            musical_notes: Vec::new(),
            soundscapes_audio_status: None,
            soundscapes_open: false,
            table_read: table_read::TableReadState::default(),
            typing_occurred: false,
            split_view: SplitView::None,
            timeline_zoom: 1.0,
            outliner_controls_locked: false,
            collaboration_open: false,
            sprint_open: false,
            sprint_custom_open: false,
            sprint_minutes: 25,
            sprint_started: None,
            sprint_start_words: 0,
            sprint_input: "25".to_string(),
            sprint_notified: false,
            cursor_settings: CursorSettings::default(),
            cursor_settings_open: false,
            writer_preferences,
            writer_preferences_open: false,
            quick_query_facts: Default::default(),
            uncensored_confirmation_open: false,
            wiktionary_confirmation_open: false,
            adaptive_import_confirmation_open: false,
            pending_default_save_format: None,
            writer_preferences_section: writer_preferences::PreferencesSection::default(),
            pdf_export: None,
            pending_pdf_export: None,
            export_options: None,
            pending_export_options: None,
            print_format_review: None,
            skip_format_scan_once: false,
            more_continues_settings: None,
            header_footer_settings: None,
            header_footer_tab: 0,
            header_footer_zone: 2,
            console_open: false,
            console_input: String::new(),
            console_output: Vec::new(),
            console_filter: String::new(),
            console_history: Vec::new(),
            console_history_position: None,
            console_history_draft: String::new(),
            command_since: None,
            applied_dark: None,
            applied_theme: None,
            applied_document_theme: None,
            applied_ui_color: None,
            control_rects: Default::default(),
            show_inspector: true,
            inspector_tab: 0,
            inspector_filter: String::new(),
            inspector_show_omitted: true,
            inspector_unmapped_only: false,
            inspector_notes_filter: 0,
            inspector_cast_sort: 0,
            inspector_cache: None,
            show_ruler: true,
            show_invisibles: false,
            zoom: 0.75,
            page_zoom_locked: false,
            fit_page_width: true,
            scroll_to: saved_cursor.map(|(paragraph, _)| paragraph),
            scroll_align: Some(egui::Align::Center),
            preferred_cursor_col: None,
            title_zoom: 1.0,
            title_field: scrupulous_studio_doc::TitleField::Title,
            title_return_view: View::Pages,
            title_image_cache: None,
            open_peeps_picker: false,
            open_peeps_search: String::new(),
            open_peeps_kind: 0,
            open_peeps_selection: None,
            open_peeps_preview_cache: Default::default(),
            about_dialog: false,
            about_section: 0,
            batch_watermark_open: false,
            batch_watermark_custom_enabled: false,
            batch_watermark_custom: String::new(),
            batch_watermark_recipients: String::new(),
            batch_watermark_random_noise: false,
            batch_watermark_presets: [true, false, false, false],
            emoji_picker_open: false,
            emoji_picker_search: String::new(),
            emoji_picker_category: 0,
            emoji_picker_target: None,
            pending_emoji_insert: None,
            find_open: false,
            query: String::new(),
            replacement: String::new(),
            match_case: false,
            find_element_filter_enabled: false,
            find_element: None,
            search_index: 0,
            note_input: String::new(),
            script_note_target: None,
            beat_selected: None,
            card_mode: IndexCardMode::Script,
            cards_across: 2,
            board_zoom: 1.0,
            scene_mapping_zoom: 1.0,
            scene_mapping_drag: None,
            board_snap: false,
            card_dragged: None,
            production_dialog: None,
            revision_name: "Blue revision".into(),
            revision_date: String::new(),
            revision_color: [75, 133, 204],
            new_beat: false,
            recovery_path: None,
            backup_vault_root: None,
            backup_vault_window: None,
            backup_restore_request: None,
            last_space_press: None,
            active_selection: None,
            multi_selection: None,
            is_dragging_multi: false,
            fountain_paste: None,
            formatted_paste: None,
            paste_source: scrupulous_switcher::clipboard::PasteSource::PlainText,
            clipboard_output: None,
            all_selected: false,
            writing_heights: Vec::new(),
            writing_cache: None,
            proof_cache: Default::default(),
            editor_states: Default::default(),
            proofreading_last_edit: None,
            check_spelling,
            check_grammar,
            proof_options,
            proofreading_word_input: String::new(),
            proofreading_ignore_input: String::new(),
            proofreading: None,
            close_dialog: None,
            close_dialog_choice: None,
            draft_compare: None,
            pending_cursor: saved_cursor,
        }
    }
    pub fn command(&mut self, c: Command) {
        if !self.has_document() {
            return;
        }
        let target_id = match &c {
            Command::SetKind { id, .. } | Command::SetElement { id, .. } => Some(*id),
            Command::Insert { .. } | Command::Split { .. } | Command::SplitToElement { .. } => {
                Some(0)
            }
            _ => None,
        };
        let was_paren = target_id
            .filter(|id| *id != 0)
            .and_then(|id| self.session.document.paragraph(id))
            .is_some_and(|p| p.kind == Element::Parenthetical);
        if let Err(e) = self.session.execute(c) {
            self.error = Some(e.to_string());
        } else {
            self.status = "Edited · recovery saved every 15 seconds".into();
            let check_id = target_id.map(|id| if id == 0 { self.session.selected } else { id });
            if let Some(id) = check_id
                && !was_paren
                && let Some(p) = self.session.document.paragraph(id)
                && p.kind == Element::Parenthetical
            {
                let pos = p.text.chars().count().saturating_sub(1).max(1);
                self.pending_cursor = Some((id, pos));
            }
        }
    }
    pub(crate) fn command_batch(&mut self, commands: Vec<Command>) {
        if !self.has_document() || commands.is_empty() {
            return;
        }
        if let Err(error) = self.session.execute_batch(commands) {
            self.error = Some(error.to_string());
        } else {
            self.status = "Edited · recovery saved every 15 seconds".into();
        }
    }
    pub fn select(&mut self, id: Id) {
        self.typewriter_cursor = None;
        self.session.select(id);
        self.scroll_to = Some(id);
        self.scroll_align = Some(egui::Align::Center);
    }
    pub fn select_nav(&mut self, id: Id) {
        self.typewriter_cursor = None;
        self.session.select(id);
        self.scroll_to = Some(id);
        self.scroll_align = None;
    }
    pub(crate) fn next_editable_paragraph(
        &self,
        current_id: Id,
    ) -> Option<&scrupulous_studio_doc::Paragraph> {
        let paragraphs = &self.session.document.paragraphs;
        let idx = paragraphs.iter().position(|p| p.id == current_id)?;
        paragraphs[idx + 1..]
            .iter()
            .find(|p| p.kind.is_printed() && !p.omitted)
    }
    pub(crate) fn prev_editable_paragraph(
        &self,
        current_id: Id,
    ) -> Option<&scrupulous_studio_doc::Paragraph> {
        let paragraphs = &self.session.document.paragraphs;
        let idx = paragraphs.iter().position(|p| p.id == current_id)?;
        paragraphs[..idx]
            .iter()
            .rev()
            .find(|p| p.kind.is_printed() && !p.omitted)
    }
    pub(crate) fn navigate_paragraph_down(
        &mut self,
        ctx: &egui::Context,
        from_id: Id,
        preferred_col: usize,
        visible_paras: &[(
            Id,
            egui::Rect,
            egui::Pos2,
            std::sync::Arc<egui::Galley>,
            usize,
        )],
    ) {
        self.active_selection = None;
        self.all_selected = false;
        self.multi_selection = None;
        if let Some(next_p) = self.next_editable_paragraph(from_id) {
            let target_char = if let Some((_, _, _, galley, _)) =
                visible_paras.iter().find(|(id, ..)| *id == next_p.id)
            {
                galley
                    .rows
                    .first()
                    .map(|r| preferred_col.min(r.char_count_excluding_newline().0))
                    .unwrap_or(0)
            } else {
                let first_line_len = next_p.text.chars().take_while(|&c| c != '\n').count();
                preferred_col.min(first_line_len)
            };
            let target_id = next_p.id;
            let target_text_id = egui::Id::unique(("paragraph", target_id));
            let mut state =
                egui::text_edit::TextEditState::load(ctx, target_text_id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(target_char),
                )));
            state.store(ctx, target_text_id);
            self.select_nav(target_id);
            ctx.memory_mut(|m| {
                m.request_focus(target_text_id);
                m.move_focus(egui::FocusDirection::None);
            });
            ctx.request_repaint();
        } else {
            let from_text_id = egui::Id::unique(("paragraph", from_id));
            if let Some(p) = self.session.document.paragraph(from_id) {
                let len = p.text.chars().count();
                let mut state =
                    egui::text_edit::TextEditState::load(ctx, from_text_id).unwrap_or_default();
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::one(
                        egui::text::CCursor::new(len),
                    )));
                state.store(ctx, from_text_id);
                ctx.request_repaint();
            }
        }
    }
    pub(crate) fn navigate_paragraph_up(
        &mut self,
        ctx: &egui::Context,
        from_id: Id,
        preferred_col: usize,
        visible_paras: &[(
            Id,
            egui::Rect,
            egui::Pos2,
            std::sync::Arc<egui::Galley>,
            usize,
        )],
    ) {
        self.active_selection = None;
        self.all_selected = false;
        self.multi_selection = None;
        if let Some(prev_p) = self.prev_editable_paragraph(from_id) {
            let target_char = if let Some((_, _, _, galley, _)) =
                visible_paras.iter().find(|(id, ..)| *id == prev_p.id)
            {
                let last_idx = galley.rows.len().saturating_sub(1);
                let mut start = 0;
                let mut target = 0;
                for (r_idx, r) in galley.rows.iter().enumerate() {
                    let count = r.char_count_excluding_newline().0;
                    if r_idx == last_idx {
                        target = start + preferred_col.min(count);
                        break;
                    }
                    start += count + usize::from(r.ends_with_newline);
                }
                target
            } else {
                let chars: Vec<char> = prev_p.text.chars().collect();
                let last_nl = chars.iter().rposition(|&c| c == '\n');
                let start = last_nl.map_or(0, |pos| pos + 1);
                let count = chars.len() - start;
                start + preferred_col.min(count)
            };
            let target_id = prev_p.id;
            let target_text_id = egui::Id::unique(("paragraph", target_id));
            let mut state =
                egui::text_edit::TextEditState::load(ctx, target_text_id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(target_char),
                )));
            state.store(ctx, target_text_id);
            self.select_nav(target_id);
            ctx.memory_mut(|m| {
                m.request_focus(target_text_id);
                m.move_focus(egui::FocusDirection::None);
            });
            ctx.request_repaint();
        } else {
            let from_text_id = egui::Id::unique(("paragraph", from_id));
            let mut state =
                egui::text_edit::TextEditState::load(ctx, from_text_id).unwrap_or_default();
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(0),
                )));
            state.store(ctx, from_text_id);
            ctx.request_repaint();
        }
    }
    #[cfg(test)]
    pub(crate) fn paragraph_selection_range(&self, pid: Id) -> Option<(usize, usize)> {
        if !self.has_document() {
            return None;
        }
        let paragraph = self.session.document.paragraph(pid)?;
        let paragraph_index = self.session.document.index(pid)?;
        let selection = self.multi_selection.and_then(|multi| {
            let (start_id, start_char, end_id, end_char) = multi.ordered(&self.session.document)?;
            Some(OrderedSelection {
                start_id,
                start_char,
                start_index: self.session.document.index(start_id)?,
                end_id,
                end_char,
                end_index: self.session.document.index(end_id)?,
            })
        });
        self.paragraph_selection_range_at(paragraph, paragraph_index, selection)
    }

    pub(crate) fn paragraph_selection_range_at(
        &self,
        paragraph: &scrupulous_studio_doc::Paragraph,
        paragraph_index: usize,
        selection: Option<OrderedSelection>,
    ) -> Option<(usize, usize)> {
        let char_count = paragraph.text.chars().count();
        if self.all_selected {
            return Some((0, char_count));
        }
        if let Some(selection) = selection {
            if selection.start_id == selection.end_id {
                if selection.start_id == paragraph.id && selection.start_char < selection.end_char {
                    return Some((selection.start_char, selection.end_char.min(char_count)));
                }
            } else {
                if paragraph_index == selection.start_index {
                    return Some((selection.start_char.min(char_count), char_count));
                } else if paragraph_index == selection.end_index {
                    return Some((0, selection.end_char.min(char_count)));
                } else if selection.start_index < paragraph_index
                    && paragraph_index < selection.end_index
                {
                    return Some((0, char_count));
                }
            }
        }
        if let Some((sel_id, a, b)) = self.active_selection
            && sel_id == paragraph.id
            && a < b
        {
            return Some((a, b.min(char_count)));
        }
        None
    }
    pub fn select_paragraphs(&mut self, start_id: Id, end_id: Id) {
        let p_start = self.session.document.paragraph(start_id);
        let p_end = self.session.document.paragraph(end_id);
        if let (Some(_), Some(pe)) = (p_start, p_end) {
            self.multi_selection = Some(MultiSelection {
                anchor_id: start_id,
                anchor_char: 0,
                head_id: end_id,
                head_char: pe.text.chars().count(),
            });
            self.active_selection = None;
            self.all_selected = false;
            self.session.select(end_id);
        }
    }
    pub fn delete_multi_selection(&mut self) -> bool {
        let Some(ms) = self.multi_selection.take() else {
            return false;
        };
        let Some((start_id, start_c, end_id, end_c)) = ms.ordered(&self.session.document) else {
            return false;
        };
        let all_paras = &self.session.document.paragraphs;
        let Some(i_start) = all_paras.iter().position(|p| p.id == start_id) else {
            return false;
        };
        let Some(i_end) = all_paras.iter().position(|p| p.id == end_id) else {
            return false;
        };
        if i_start == i_end {
            let p = &all_paras[i_start];
            let mut text = String::new();
            text.extend(p.text.chars().take(start_c));
            text.extend(p.text.chars().skip(end_c));
            self.command(Command::SetText { id: start_id, text });
            self.select(start_id);
            return true;
        }
        let p_start = &all_paras[i_start];
        let p_end = &all_paras[i_end];
        let mut new_text = String::new();
        new_text.extend(p_start.text.chars().take(start_c));
        new_text.extend(p_end.text.chars().skip(end_c));

        let delete_ids: Vec<Id> = all_paras[i_start + 1..=i_end]
            .iter()
            .map(|p| p.id)
            .collect();
        let mut commands = Vec::new();
        commands.push(Command::SetText {
            id: start_id,
            text: new_text,
        });
        for del_id in delete_ids {
            commands.push(Command::Delete { id: del_id });
        }
        let _ = self.session.execute_batch(commands);
        self.select(start_id);
        true
    }

    pub(crate) fn extend_selection_down(&mut self) {
        let doc = &self.session.document;
        if let Some(ms) = &mut self.multi_selection {
            if let Some(idx) = doc.paragraphs.iter().position(|p| p.id == ms.head_id)
                && idx + 1 < doc.paragraphs.len()
            {
                let next_p = &doc.paragraphs[idx + 1];
                ms.head_id = next_p.id;
                ms.head_char = next_p.text.chars().count();
                self.session.select(next_p.id);
            }
        } else {
            let curr_id = self.session.selected;
            if let Some(idx) = doc.paragraphs.iter().position(|p| p.id == curr_id)
                && idx + 1 < doc.paragraphs.len()
            {
                let curr_p = &doc.paragraphs[idx];
                let next_p = &doc.paragraphs[idx + 1];
                self.multi_selection = Some(MultiSelection {
                    anchor_id: curr_p.id,
                    anchor_char: 0,
                    head_id: next_p.id,
                    head_char: next_p.text.chars().count(),
                });
                self.active_selection = None;
                self.all_selected = false;
                self.session.select(next_p.id);
            }
        }
    }

    pub(crate) fn extend_selection_up(&mut self) {
        let doc = &self.session.document;
        if let Some(ms) = &mut self.multi_selection {
            if let Some(idx) = doc.paragraphs.iter().position(|p| p.id == ms.head_id)
                && idx > 0
            {
                let prev_p = &doc.paragraphs[idx - 1];
                ms.head_id = prev_p.id;
                ms.head_char = 0;
                self.session.select(prev_p.id);
            }
        } else {
            let curr_id = self.session.selected;
            if let Some(idx) = doc.paragraphs.iter().position(|p| p.id == curr_id)
                && idx > 0
            {
                let curr_p = &doc.paragraphs[idx];
                let prev_p = &doc.paragraphs[idx - 1];
                self.multi_selection = Some(MultiSelection {
                    anchor_id: curr_p.id,
                    anchor_char: curr_p.text.chars().count(),
                    head_id: prev_p.id,
                    head_char: 0,
                });
                self.active_selection = None;
                self.all_selected = false;
                self.session.select(prev_p.id);
            }
        }
    }

    pub(crate) fn dual_dialogue_target(&self) -> Option<(Id, bool)> {
        if !self.has_document() {
            return None;
        }

        // 1. Check if multi_selection spans across character cue(s)
        if let Some(ms) = self.multi_selection
            && let Some((start_id, _, end_id, _)) = ms.ordered(&self.session.document)
        {
            let paragraphs = &self.session.document.paragraphs;
            if let (Some(i_start), Some(i_end)) = (
                paragraphs.iter().position(|p| p.id == start_id),
                paragraphs.iter().position(|p| p.id == end_id),
            ) && i_start != i_end
            {
                let chars_in_sel: Vec<(usize, &scrupulous_studio_doc::Paragraph)> = paragraphs
                    [i_start..=i_end]
                    .iter()
                    .enumerate()
                    .map(|(offset, p)| (i_start + offset, p))
                    .filter(|(_, p)| p.kind == Element::Character && !p.omitted)
                    .collect();

                if chars_in_sel.len() == 2 {
                    let (_, second) = chars_in_sel[1];
                    return Some((second.id, second.dual));
                } else if chars_in_sel.len() == 1 {
                    let (char_idx, char_p) = chars_in_sel[0];
                    let mut prev_char_opt = None;
                    if i_start < char_idx && char_idx > 0 {
                        let mut idx = char_idx - 1;
                        let mut all_dialogue = true;
                        loop {
                            let p = &paragraphs[idx];
                            if p.kind == Element::Character && !p.omitted {
                                prev_char_opt = Some(p);
                                break;
                            } else if !matches!(p.kind, Element::Dialogue | Element::Parenthetical)
                            {
                                all_dialogue = false;
                                break;
                            }
                            if idx == 0 {
                                break;
                            }
                            idx -= 1;
                        }
                        if !all_dialogue {
                            prev_char_opt = None;
                        }
                    }
                    if prev_char_opt.is_some() {
                        return Some((char_p.id, char_p.dual));
                    }
                    let mut next_idx = char_idx + 1;
                    while next_idx < paragraphs.len()
                        && matches!(
                            paragraphs[next_idx].kind,
                            Element::Dialogue | Element::Parenthetical
                        )
                    {
                        next_idx += 1;
                    }
                    if let Some(next_p) = paragraphs.get(next_idx)
                        && next_p.kind == Element::Character
                        && !next_p.omitted
                    {
                        return Some((next_p.id, next_p.dual));
                    }
                } else if chars_in_sel.is_empty() {
                    let mut idx = i_start;
                    let mut first_char = None;
                    loop {
                        let p = &paragraphs[idx];
                        if p.kind == Element::Character && !p.omitted {
                            first_char = Some(p);
                            break;
                        } else if !matches!(p.kind, Element::Dialogue | Element::Parenthetical) {
                            break;
                        }
                        if idx == 0 {
                            break;
                        }
                        idx -= 1;
                    }
                    if let Some(c1) = first_char
                        && let Some(c1_idx) = paragraphs.iter().position(|p| p.id == c1.id)
                    {
                        let mut next_idx = c1_idx + 1;
                        while next_idx < paragraphs.len()
                            && matches!(
                                paragraphs[next_idx].kind,
                                Element::Dialogue | Element::Parenthetical
                            )
                        {
                            next_idx += 1;
                        }
                        if let Some(c2) = paragraphs.get(next_idx)
                            && c2.kind == Element::Character
                            && !c2.omitted
                        {
                            return Some((c2.id, c2.dual));
                        }
                    }
                }
            }
        }

        // 2. Otherwise fall back to cursor-based detection
        let cur_id = self.session.selected;
        let paragraphs = &self.session.document.paragraphs;
        let cur_idx = paragraphs.iter().position(|p| p.id == cur_id)?;
        let cur_p = &paragraphs[cur_idx];
        if cur_p.omitted {
            return None;
        }

        let cur_kind = cur_p.kind;
        if !matches!(
            cur_kind,
            Element::Character | Element::Dialogue | Element::Parenthetical
        ) {
            return None;
        }

        // Find the character cue for cur_idx by scanning backwards.
        let char_idx = if cur_kind == Element::Character {
            cur_idx
        } else {
            let mut idx = cur_idx;
            loop {
                if idx == 0 {
                    return None;
                }
                idx -= 1;
                let p = &paragraphs[idx];
                if p.omitted {
                    return None;
                }
                match p.kind {
                    Element::Character => break idx,
                    Element::Dialogue | Element::Parenthetical => continue,
                    _ => return None,
                }
            }
        };

        let cur_char = &paragraphs[char_idx];

        // 1. If cur_char is already dual, it is the right column of a dual dialogue block.
        if cur_char.dual {
            return Some((cur_char.id, true));
        }

        // 2. Find the end of cur_char's dialogue block.
        let mut next_idx = char_idx + 1;
        while next_idx < paragraphs.len()
            && matches!(
                paragraphs[next_idx].kind,
                Element::Dialogue | Element::Parenthetical
            )
        {
            if paragraphs[next_idx].omitted {
                break;
            }
            next_idx += 1;
        }

        // Check if cur_char is the left column of an existing dual dialogue block.
        if let Some(next_p) = paragraphs.get(next_idx)
            && next_p.kind == Element::Character
            && !next_p.omitted
            && next_p.dual
        {
            return Some((next_p.id, true));
        }

        // 3. We are not currently dual. Can we form dual dialogue?
        // First check if cur_char can pair with a preceding character cue.
        let mut prev_char_opt = None;
        if char_idx > 0 {
            let mut idx = char_idx - 1;
            let mut valid = true;
            loop {
                let p = &paragraphs[idx];
                if p.omitted {
                    valid = false;
                    break;
                }
                if p.kind == Element::Character {
                    if !p.dual {
                        prev_char_opt = Some(p.id);
                    }
                    break;
                } else if !matches!(p.kind, Element::Dialogue | Element::Parenthetical) {
                    valid = false;
                    break;
                }
                if idx == 0 {
                    break;
                }
                idx -= 1;
            }
            if !valid {
                prev_char_opt = None;
            }
        }

        if prev_char_opt.is_some() {
            return Some((cur_char.id, false));
        }

        // Otherwise check if cur_char can pair with the next character cue.
        if let Some(next_p) = paragraphs.get(next_idx)
            && next_p.kind == Element::Character
            && !next_p.omitted
            && !next_p.dual
        {
            return Some((next_p.id, false));
        }

        None
    }
    pub fn toggle_dual_dialogue(&mut self) {
        if let Some((id, is_dual)) = self.dual_dialogue_target() {
            self.command(Command::DualDialogue {
                id,
                enabled: !is_dual,
            });
        }
    }
    pub(crate) fn document_plain_text(&self) -> String {
        let mut out = String::new();
        for (i, p) in self.session.document.paragraphs.iter().enumerate() {
            if i > 0 {
                let prev_kind = self.session.document.paragraphs[i - 1].kind;
                if prev_kind == Element::Character
                    || (prev_kind == Element::Parenthetical && p.kind == Element::Dialogue)
                {
                    out.push('\n');
                } else {
                    out.push_str("\n\n");
                }
            }
            out.push_str(&p.text);
        }
        out
    }
    pub(crate) fn clear_document(&mut self) {
        let ids: Vec<Id> = self
            .session
            .document
            .paragraphs
            .iter()
            .map(|p| p.id)
            .collect();
        if let Some((first, rest)) = ids.split_first() {
            let mut commands = Vec::new();
            for id in rest.iter().rev() {
                commands.push(Command::Delete { id: *id });
            }
            commands.push(Command::SetText {
                id: *first,
                text: String::new(),
            });
            let _ = self.session.execute_batch(commands);
            self.session.select(*first);
        }
    }
    pub fn open_close_dialog(&mut self, title: &str, current_path: Option<&std::path::Path>) {
        self.close_dialog = Some(close_dialog::CloseDialogState::new(title, current_path));
        self.close_dialog_choice = None;
    }
    pub fn close_close_dialog(&mut self) {
        self.close_dialog = None;
        self.close_dialog_choice = None;
    }
    pub fn show_close_dialog(&mut self, root: &mut egui::Ui) {
        let palette = self.palette();
        let accent = self.inspector_accent();
        if let Some(state) = &mut self.close_dialog
            && let Some(choice) = close_dialog::render_close_dialog(
                root.ctx(),
                state,
                palette,
                accent,
                &mut self.control_rects,
            )
        {
            self.close_dialog_choice = Some(choice);
        }
    }
    pub fn configure(ctx: &egui::Context, dark: bool) {
        let mut fonts = egui::FontDefinitions::default();
        if let Some(mut proportional) = fonts.families.get(&egui::FontFamily::Proportional).cloned()
        {
            fonts
                .families
                .insert(pitch_deck::slide_font_family(), proportional.clone());
            proportional.insert(0, UI_BOLD_FONT_FAMILY.into());
            fonts
                .families
                .insert(pitch_deck::slide_bold_font_family(), proportional);
        }
        for (family, upright, italic) in [
            (
                ScreenplayFont::ScrupulousScreenplay.family_name(),
                scrupulous_studio_fonts::REGULAR,
                scrupulous_studio_fonts::ITALIC,
            ),
            (
                ScreenplayFont::ScrupulousScreenplaySans.family_name(),
                scrupulous_studio_fonts::SANS_REGULAR,
                scrupulous_studio_fonts::SANS_ITALIC,
            ),
            (
                NovelFont::ScrupulousNovel.family_name(),
                scrupulous_studio_fonts::NOVEL_VARIABLE_UPRIGHT,
                scrupulous_studio_fonts::NOVEL_VARIABLE_ITALIC,
            ),
            (
                NovelFont::ScrupulousNovelSans.family_name(),
                scrupulous_studio_fonts::NOVEL_SANS_VARIABLE_UPRIGHT,
                scrupulous_studio_fonts::NOVEL_SANS_VARIABLE_ITALIC,
            ),
            (
                NovelFont::ScrupulousAcademic.family_name(),
                scrupulous_studio_fonts::ACADEMIC_VARIABLE_UPRIGHT,
                scrupulous_studio_fonts::ACADEMIC_VARIABLE_ITALIC,
            ),
        ] {
            for (bytes, italic) in [(upright, false), (italic, true)] {
                for bold in [false, true] {
                    for weight in DisplayFontWeights::range(bold)
                        .step_by(usize::from(DisplayFontWeights::STEP))
                    {
                        let name = styled_font_name(family, bold, italic, weight);
                        let mut data = egui::FontData::from_static(bytes.bytes);
                        data.index = bytes.index;
                        data.tweak.coords = egui::epaint::text::VariationCoords::new([(
                            b"wght",
                            f32::from(weight),
                        )]);
                        fonts
                            .font_data
                            .insert(name.clone(), std::sync::Arc::new(data));
                        fonts
                            .families
                            .insert(egui::FontFamily::Name(name.clone().into()), vec![name]);
                    }
                }
            }
        }
        fonts.font_data.insert(
            "NotoColorEmoji-Regular".into(),
            std::sync::Arc::new(egui::FontData::from_static(
                scrupulous_studio_fonts::EMOJI_COLOR,
            )),
        );
        fonts.families.insert(
            egui::FontFamily::Name("NotoColorEmoji-Regular".into()),
            vec!["NotoColorEmoji-Regular".into()],
        );
        // Custom font families do not inherit egui's default-family fallbacks.
        // Keep each family's text face first so emoji metrics cannot affect text layout.
        for family in fonts.families.values_mut() {
            let emoji_fallbacks = ["NotoEmoji-Regular", "emoji-icon-font"];
            if !family.iter().any(|font| font == "NotoColorEmoji-Regular") {
                let insert_at = family
                    .iter()
                    .position(|font| emoji_fallbacks.contains(&font.as_str()))
                    .unwrap_or(family.len());
                family.insert(insert_at, "NotoColorEmoji-Regular".into());
            }
            for fallback in emoji_fallbacks {
                if !family.iter().any(|font| font == fallback) {
                    family.push(fallback.into());
                }
            }
        }
        fonts.families.insert(
            egui::FontFamily::Name("Noto Emoji".into()),
            vec!["NotoColorEmoji-Regular".into()],
        );
        // Prefer Scrupulous Screenplay Sans for UI text and symbols, with egui's built-in fonts as fallbacks.
        for family in [egui::FontFamily::Monospace, egui::FontFamily::Proportional] {
            fonts
                .families
                .entry(family)
                .or_default()
                .insert(0, UI_FONT_FAMILY.into());
        }
        ctx.set_fonts(fonts);
        Self::apply_theme(
            ctx,
            if dark {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
        );
    }
    pub fn configure_theme(ctx: &egui::Context, mode: ThemeMode) {
        Self::configure(ctx, mode.is_dark());
        Self::apply_theme(ctx, mode);
    }
    pub fn set_theme_mode(&mut self, ctx: &egui::Context, mode: ThemeMode) {
        self.theme_mode = mode;
        if !self.uses_storyboard_appearance() && !self.document_theme.matches_appearance(mode) {
            self.document_theme = DocumentTheme::Default;
        }
        self.dark = mode.is_dark();
        self.apply_current_appearance(ctx);
        ctx.request_repaint();
    }
    fn switch_to_default_theme(&mut self, ctx: &egui::Context, mode: ThemeMode) {
        if !self.uses_storyboard_appearance() {
            self.document_theme = DocumentTheme::Default;
            self.ui_color.source = UiColorSource::Default;
        }
        self.set_theme_mode(ctx, mode);
    }
    pub fn set_document_theme(&mut self, ctx: &egui::Context, document: DocumentTheme) {
        self.document_theme = document;
        let mut mode = self.theme_mode;
        if document.group() == ThemeGroup::Studio {
            self.ui_color.source = UiColorSource::Page;
            if !document.matches_appearance(mode) {
                mode = if mode.has_dark_page() {
                    ThemeMode::Light
                } else {
                    ThemeMode::Dark
                };
            }
        }
        self.set_theme_mode(ctx, mode);
    }
    /// Edits the custom paper, ink and selection colors and switches to the Custom theme so
    /// the change is visible immediately.
    pub fn set_custom_theme(&mut self, ctx: &egui::Context, custom: CustomTheme) {
        self.custom_theme = custom;
        self.document_theme = DocumentTheme::Custom;
        self.set_theme_mode(ctx, self.theme_mode);
    }
    pub fn appearance(&self) -> Appearance {
        Appearance {
            mode: self.theme_mode,
            document: self.document_theme,
            custom: self.custom_theme,
            ui_color: self.ui_color,
            custom_details: self.custom_theme_details,
        }
    }
    fn uses_storyboard_appearance(&self) -> bool {
        self.has_document() && self.session.document.kind.is_visual_workspace()
    }
    fn effective_document_theme(&self) -> DocumentTheme {
        if self.uses_storyboard_appearance() {
            DocumentTheme::Default
        } else {
            self.document_theme
        }
    }
    fn effective_ui_color(&self) -> UiColor {
        if self.uses_storyboard_appearance() {
            UiColor::default()
        } else {
            self.ui_color
        }
    }
    fn document_palette(&self) -> theme::Palette {
        self.theme_palette(self.effective_document_theme())
    }
    fn theme_palette(&self, document: DocumentTheme) -> theme::Palette {
        let mut palette =
            theme::Palette::for_appearance(self.theme_mode, document, &self.custom_theme);
        if document == DocumentTheme::Custom {
            palette.details = self.custom_theme_details;
            palette.paper_muted = palette.paper_detail(palette.details.muted, palette.paper_muted);
        }
        palette
    }
    pub fn set_appearance(&mut self, ctx: &egui::Context, appearance: Appearance) {
        self.custom_theme = appearance.custom;
        self.custom_theme_details = appearance.custom_details;
        self.document_theme = appearance.document;
        self.ui_color = appearance.ui_color;
        self.set_theme_mode(ctx, appearance.mode);
    }
    pub(crate) fn apply_theme(ctx: &egui::Context, mode: ThemeMode) {
        Self::apply_appearance(ctx, mode, theme::Palette::new(mode));
    }
    fn apply_current_appearance(&mut self, ctx: &egui::Context) {
        let ui_color = self.effective_ui_color();
        let palette = self.document_palette().with_ui_color(ui_color);
        Self::apply_appearance(ctx, self.theme_mode, palette);
        self.applied_theme = Some(self.theme_mode);
        self.applied_dark = Some(self.dark);
        self.applied_document_theme = Some(self.effective_document_theme());
        self.applied_ui_color = Some(ui_color);
    }
    fn apply_appearance(ctx: &egui::Context, mode: ThemeMode, p: theme::Palette) {
        let dark = p.chrome_mode(mode).is_dark();
        let theme = if dark {
            egui::Theme::Dark
        } else {
            egui::Theme::Light
        };
        ctx.set_theme(theme);
        let mut v = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        v.numeric_color_space = ctx.style_of(theme).visuals.numeric_color_space;
        v.panel_fill = p.chrome;
        v.window_fill = p.chrome;
        v.extreme_bg_color = if p.follows_page {
            p.lane
        } else {
            theme::Palette::new(mode).canvas
        };
        // Sunken inputs and soft, wide shadows under menus and dialogs, as in the launcher.
        let shadow = egui::epaint::Shadow {
            offset: [0, 8],
            blur: 24,
            spread: 0,
            color: Color32::from_black_alpha(if dark { 140 } else { 36 }),
        };
        v.window_shadow = shadow;
        v.popup_shadow = shadow;
        v.window_stroke = egui::Stroke::new(1.0, strong_line(p.ink));
        v.window_corner_radius = egui::CornerRadius::ZERO;
        // Sunken inputs and zebra rows, square popups and tooltips, as in the launcher.
        let sunken = if p.follows_page {
            v.weak_text_color = Some(p.muted);
            v.hyperlink_color = p.accent;
            v.widgets.noninteractive.bg_fill = p.lane;
            v.widgets.noninteractive.weak_bg_fill = p.lane;
            p.lane
        } else if dark {
            Color32::from_rgb(30, 30, 31)
        } else {
            Color32::from_rgb(240, 239, 237)
        };
        v.text_edit_bg_color = Some(sunken);
        v.faint_bg_color = sunken;
        v.code.bg_color = sunken;
        v.slider_trailing_fill = true;
        v.grid.striped = false;
        v.table.striped = false;
        v.menu_corner_radius = egui::CornerRadius::ZERO;
        let strong = Color32::from_rgba_unmultiplied(p.ink.r(), p.ink.g(), p.ink.b(), 110);
        let base_fill = if p.follows_page {
            p.lane
        } else if dark {
            Color32::from_rgb(58, 59, 61)
        } else {
            Color32::from_rgb(248, 247, 246)
        };
        // Not inverted: egui draws checkbox, radio and menu labels with the same colors,
        // and ink-on-ink text vanishes. A visible ink wash instead.
        let hover_fill = if p.follows_page {
            p.ui_fill(0.14)
        } else {
            base_fill.blend(Color32::from_rgba_unmultiplied(
                p.ink.r(),
                p.ink.g(),
                p.ink.b(),
                36,
            ))
        };
        v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, p.ink);
        v.widgets.noninteractive.corner_radius = egui::CornerRadius::ZERO;
        for (w, fill, stroke, fg) in [
            (&mut v.widgets.inactive, base_fill, p.line, p.ink),
            (&mut v.widgets.hovered, hover_fill, strong, p.ink),
            (&mut v.widgets.active, hover_fill, strong, p.ink),
            (&mut v.widgets.open, hover_fill, strong, p.ink),
        ] {
            w.bg_fill = fill;
            w.weak_bg_fill = fill;
            w.bg_stroke = egui::Stroke::new(1.0, stroke);
            w.fg_stroke = egui::Stroke::new(1.0, fg);
            w.corner_radius = egui::CornerRadius::ZERO;
            w.expansion = 0.0;
        }
        theme::apply_control_accent(&mut v, p);
        ctx.set_visuals(v);
        ctx.style_mut_of(theme, |s| {
            s.spacing.item_spacing = Vec2::new(7.0, 4.0);
            s.spacing.button_padding = Vec2::new(8.0, 4.0);
            s.spacing.slider_width = 80.0;
            // Menus and popups hug their items, with a hairline-and-shadow edge.
            s.spacing.menu_margin = egui::Margin::same(4);
            s.spacing.window_margin = egui::Margin::same(8);
            s.spacing.icon_spacing = 10.0;
            s.spacing.scroll.bar_width = 8.0;
            s.spacing.scroll.floating = false;
            s.spacing.scroll.foreground_color = false;
            s.spacing.scroll.fade.strength = 0.0;
            s.text_styles
                .insert(egui::TextStyle::Body, FontId::proportional(13.0));
            s.text_styles.insert(
                egui::TextStyle::Button,
                FontId::new(11.0, egui::FontFamily::Name(UI_BOLD_FONT_FAMILY.into())),
            );
            s.spacing.interact_size.y = 26.0;
            s.text_styles
                .insert(egui::TextStyle::Small, FontId::proportional(10.0));
            s.text_styles
                .insert(egui::TextStyle::Heading, FontId::proportional(18.0));
        });
    }
    pub fn ui(&mut self, root: &mut egui::Ui) {
        self.ui_with_ai_workstation(root, |_, _| {});
    }

    pub fn ui_with_ai_workstation(
        &mut self,
        root: &mut egui::Ui,
        show_workstation: impl FnOnce(&mut Self, &mut egui::Ui),
    ) {
        self.ui_with_workflows(root, show_workstation, |_, _| {});
    }

    pub fn ui_with_workflows(
        &mut self,
        root: &mut egui::Ui,
        show_workstation: impl FnOnce(&mut Self, &mut egui::Ui),
        show_subtitle_transcription: impl FnOnce(&mut Self, &mut egui::Ui),
    ) {
        let ctx = root.ctx().clone();
        // Zoom shortcuts should scale the screenplay pages, not the entire UI.
        ctx.options_mut(|options| options.zoom_with_keyboard = false);
        self.normalize_pasted_text(&ctx);
        self.dispatch_pending_emoji(&ctx);
        if self.applied_theme != Some(self.theme_mode)
            || self.applied_dark != Some(self.dark)
            || self.applied_document_theme != Some(self.effective_document_theme())
            || self.applied_ui_color != Some(self.effective_ui_color())
        {
            if self.applied_dark != Some(self.dark) && self.applied_theme == Some(self.theme_mode) {
                self.theme_mode = if self.dark {
                    ThemeMode::Dark
                } else {
                    ThemeMode::Light
                };
            }
            self.dark = self.theme_mode.is_dark();
            if !self.uses_storyboard_appearance()
                && !self.document_theme.matches_appearance(self.theme_mode)
            {
                self.document_theme = DocumentTheme::Default;
            }
            self.apply_current_appearance(&ctx);
        }
        self.control_rects.clear();
        self.editor_states.begin_frame(&ctx, self.active_document);
        self.typewriter_sounds.clear();
        self.musical_notes.clear();
        self.paste_source = scrupulous_switcher::clipboard::PasteSource::PlainText;
        if self.view != View::TranscriptionLibrary {
            self.handle_formatted_paste(&ctx);
            self.handle_fountain_paste(&ctx);
            self.handle_smart_paste(&ctx);
            self.handle_clipboard_events(&ctx);
        }
        let before_generation = self.session.generation;
        let sounds = self.typewriter_input(&ctx);
        let notes = self.musical_keys_input(&ctx);
        // IME preedit may already contain the final text, so Commit need not change generation.
        let committed_composition = (!sounds.is_empty() || !notes.is_empty())
            && ctx.memory(|m|m.has_focus(egui::Id::unique(("paragraph",self.session.selected))))
            && ctx.input(|i|i.events.iter().any(|e|matches!(e,egui::Event::Ime(egui::ImeEvent::Commit(text)) if !text.is_empty())));
        if !self.has_document()
            && !matches!(
                self.view,
                View::Home | View::Projects | View::TranscriptionLibrary
            )
        {
            self.view = View::Home;
        }
        if self.view != View::Cards {
            self.card_dragged = None;
        }
        if self.view != View::SceneMapping {
            self.scene_mapping_drag = None;
        }
        self.shortcuts(&ctx);
        if self.focus_mode && !self.focus_mode_active() {
            self.focus_mode = false;
        }
        let p = self.palette();
        let focus_mode = self.focus_mode_active();
        if !focus_mode {
            Panel::top("fd13-toolbar")
                .resizable(false)
                .frame(Frame::NONE.fill(p.chrome))
                .show(root, |ui| self.header(ui));
        }
        let show_tabs = !focus_mode;
        if show_tabs {
            let tab_bar_bg = if p.follows_page {
                p.lane
            } else if self.theme_mode.is_dark() {
                Color32::from_rgb(0x1E, 0x1E, 0x1E)
            } else {
                Color32::from_rgb(0xE8, 0xE8, 0xE8)
            };
            Panel::top("fd13-document-tabs")
                .resizable(false)
                .frame(Frame::NONE.fill(tab_bar_bg))
                .show(root, |ui| self.document_tabs(ui));
        }
        let transcription_library = self.view == View::TranscriptionLibrary;
        let visual_workspace = !transcription_library
            && self.has_document()
            && self.session.document.kind.is_visual_workspace()
            && !matches!(self.view, View::Home | View::Projects);
        if show_tabs
            && self.show_outliner_toolbar
            && !transcription_library
            && !visual_workspace
            && self.has_document()
            && !matches!(
                self.view,
                View::Home | View::Projects | View::TitlePage | View::SubtitleEditor
            )
        {
            Panel::top("fd13-outliner-toolbar")
                .resizable(false)
                .frame(Frame::NONE.fill(p.lane))
                .show(root, |ui| self.outliner_toolbar(ui));
        }
        if transcription_library {
            Panel::bottom("transcription-status")
                .resizable(false)
                .frame(Frame::NONE.fill(p.chrome))
                .show(root, |ui| self.transcription_status_bar(ui));
        } else {
            Panel::bottom("fd13-status")
                .resizable(false)
                .frame(Frame::NONE.fill(p.chrome))
                .show(root, |ui| {
                    if visual_workspace {
                        if self.session.document.kind
                            == scrupulous_studio_doc::DocumentKind::PitchDeck
                        {
                            self.pitch_deck_status(ui);
                        } else {
                            self.storyboard_status(ui);
                        }
                    } else {
                        self.status_bar(ui);
                    }
                });
        }
        if self.find_open
            && !transcription_library
            && self.view != View::TitlePage
            && !visual_workspace
        {
            Panel::bottom("find")
                .resizable(false)
                .frame(Frame::NONE.fill(p.chrome).inner_margin(6))
                .show(root, |ui| self.find_bar(ui));
        }
        if self.console_open {
            Panel::bottom("scrupulous-console")
                .resizable(true)
                .default_size(220.0)
                .frame(Frame::NONE.fill(p.chrome).inner_margin(8))
                .show(root, |ui| self.console_panel(ui));
        }
        if self.inspector_visible() && !visual_workspace {
            let panel = if transcription_library {
                let max_width = (root.available_width() * 0.48).min(480.0);
                Panel::right("transcription-inspector")
                    .resizable(true)
                    .default_size((root.available_width() * 0.42).min(310.0))
                    .size_range(210.0_f32.min(max_width)..=max_width)
            } else {
                Panel::right("fd13-inspector")
                    .resizable(false)
                    .exact_size(300.0)
            };
            panel
                .frame(Frame::NONE.fill(p.chrome))
                .show(root, |ui| self.inspector_panel(ui));
        }
        if self.show_ai_workstation && self.ai_workstation_supported() && !focus_mode {
            let max_width = (root.available_width() * 0.58).min(480.0);
            Panel::left("ai-assisted-workstation")
                .resizable(true)
                .default_size(325.0_f32.min(max_width))
                .size_range(255.0_f32.min(max_width)..=max_width)
                .frame(Frame::NONE.fill(p.chrome).inner_margin(10))
                .show(root, |ui| {
                    let state = self
                        .menu_action_state(MenuAction::Toggle(MenuToggle::AiWorkstation), ui.ctx());
                    if !state.enabled {
                        ui.disable();
                    }
                    show_workstation(self, ui);
                });
        }
        if self.show_subtitle_transcription
            && self.subtitle_transcription_supported()
            && !focus_mode
        {
            let max_width = (root.available_width() * 0.58).min(480.0);
            Panel::left("subtitle-local-transcription")
                .resizable(true)
                .default_size(325.0_f32.min(max_width))
                .size_range(255.0_f32.min(max_width)..=max_width)
                .frame(Frame::NONE.fill(p.chrome).inner_margin(10))
                .show(root, |ui| show_subtitle_transcription(self, ui));
        }
        self.typing_animation.begin_frame(
            &ctx,
            !visual_workspace && self.typewriter_active() && self.typewriter.ink_animation,
            self.active_document,
            self.session.generation,
        );
        let author = !matches!(
            self.view,
            View::Home
                | View::Projects
                | View::Schedule
                | View::TitlePage
                | View::TranscriptionLibrary
        );
        egui::CentralPanel::default()
            .frame(
                Frame::NONE
                    .fill(
                        if matches!(
                            self.view,
                            View::TitlePage | View::Cards | View::Writing | View::SubtitleEditor
                        ) {
                            p.paper
                        } else {
                            p.canvas
                        },
                    )
                    .inner_margin(
                        if matches!(
                            self.view,
                            View::TitlePage
                                | View::Board
                                | View::SceneMapping
                                | View::Cards
                                | View::Writing
                                | View::Pages
                                | View::SubtitleEditor
                        ) {
                            egui::Margin::ZERO
                        } else if author {
                            egui::Margin {
                                left: 6,
                                right: 6,
                                top: 7,
                                bottom: 0,
                            }
                        } else {
                            egui::Margin::same(20)
                        },
                    ),
            )
            .show(root, |ui| {
                if self.elements_editor.is_some()
                    || self.smart_types_editor.is_some()
                    || self.production_dialog.is_some()
                    || self.names_database.is_some()
                    || self.dictionary.is_some()
                    || self.appearance_map.is_some()
                    || self.rename_character.is_some()
                    || self.gender_analysis.is_some()
                    || self.typewriter_settings_open
                    || self.more_continues_settings.is_some()
                    || self.writer_preferences_open
                    || self.pdf_export.is_some()
                    || self.print_format_review.is_some()
                    || self.proofreading.is_some()
                    || self.header_footer_settings.is_some()
                {
                    ui.disable();
                }
                if visual_workspace {
                    if self.session.document.kind == scrupulous_studio_doc::DocumentKind::PitchDeck
                    {
                        self.pitch_deck(ui);
                    } else {
                        self.storyboard(ui);
                    }
                } else {
                    match self.view {
                        View::Home => self.home(ui),
                        View::Projects => self.projects(ui),
                        View::Schedule => self.schedule_view(ui),
                        View::Writing | View::Pages => self.authoring(ui),
                        View::SubtitleEditor => self.subtitle_editor(ui),
                        View::TranscriptionLibrary => self.transcription_library_view(ui),
                        View::Board => self.board(ui),
                        View::SceneMapping => self.scene_mapping(ui),
                        View::Cards => self.cards(ui),
                        View::Reports => self.reports(ui),
                        View::TitlePage => self.title_page(ui),
                    }
                }
            });
        self.dialogs(&ctx);
        self.elements_window(&ctx);
        self.smart_types_window(&ctx);
        self.production_window(&ctx);
        self.themes_window(&ctx);
        self.names_window(&ctx);
        self.dictionary_thesaurus_window(&ctx);
        self.appearances_window(&ctx);
        self.rename_window(&ctx);
        self.gender_window(&ctx);
        self.typewriter_window(&ctx);
        self.table_read_window(&ctx);
        self.cursor_window(&ctx);
        self.more_continues_window(&ctx);
        self.writer_preferences_window(&ctx);
        self.poll_quick_query_facts(&ctx);
        self.quick_query_settings(&ctx);
        self.pdf_export_window(&ctx);
        self.export_options_window(&ctx);
        self.proofreading_window(&ctx);
        self.header_footer_window(&ctx);
        self.draft_compare_window(&ctx);
        self.backup_vault_window(&ctx);
        self.utility_dialogs(&ctx);
        self.script_note_window(&ctx);
        self.quick_elements(&ctx);
        self.emoji_picker_window(&ctx);
        self.show_close_dialog(root);
        if self.file_action.is_some() {
            self.finish_storyboard_drawing();
        }
        let typing_active = self.session.generation != before_generation || committed_composition;
        self.typing_occurred = typing_active;
        self.typing_animation.generation = self.session.generation;
        if typing_active {
            self.typewriter_sounds.extend(sounds);
            self.musical_notes = notes;
        }
        if self.view != View::TranscriptionLibrary {
            self.normalize_copied_text(&ctx);
        }
        self.editor_states.sync(&ctx, self.active_document);
        let keep = [
            self.session.selected,
            self.multi_selection.map_or(0, |s| s.anchor_id),
            self.multi_selection.map_or(0, |s| s.head_id),
            self.active_selection.map_or(0, |s| s.0),
        ];
        self.editor_states.finish_frame(&ctx, &keep);
    }
    fn authoring(&mut self, ui: &mut egui::Ui) {
        self.editor_states.sync(ui.ctx(), self.active_document);
        if self.split_view == SplitView::None {
            self.writing(ui);
            self.remember_editor_cursor_position(ui.ctx());
            return;
        }
        let rect = ui.available_rect_before_wrap();
        let (a, b) = if self.split_view == SplitView::Vertical {
            (
                egui::Rect::from_min_max(
                    rect.min,
                    egui::pos2(rect.center().x - 3.0, rect.bottom()),
                ),
                egui::Rect::from_min_max(egui::pos2(rect.center().x + 3.0, rect.top()), rect.max),
            )
        } else {
            (
                egui::Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.center().y - 3.0)),
                egui::Rect::from_min_max(egui::pos2(rect.left(), rect.center().y + 3.0), rect.max),
            )
        };
        ui.scope_builder(egui::UiBuilder::new().max_rect(a), |ui| {
            ui.set_clip_rect(a.intersect(ui.clip_rect()));
            self.writing(ui);
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(b), |ui| {
            ui.set_clip_rect(b.intersect(ui.clip_rect()));
            self.pages(ui);
        });
        ui.advance_cursor_after_rect(rect);
        self.remember_editor_cursor_position(ui.ctx());
    }

    fn remember_editor_cursor_position(&mut self, ctx: &egui::Context) {
        if !self.has_document()
            || !self
                .session
                .document
                .writer_preferences
                .save_cursor_position
        {
            return;
        }
        let paragraph_id = self.session.selected;
        let Some(paragraph) = self.session.document.paragraph(paragraph_id) else {
            return;
        };
        let text_id = egui::Id::unique(("paragraph", paragraph_id));
        if !ctx.memory(|memory| memory.has_focus(text_id)) {
            return;
        }
        let Some(offset) = egui::text_edit::TextEditState::load(ctx, text_id)
            .and_then(|state| state.cursor.char_range())
            .map(|range| range.primary.index.0.min(paragraph.text.chars().count()))
        else {
            return;
        };
        let position = SavedCursorPosition {
            paragraph: paragraph_id,
            offset,
        };
        if self.session.cursor_position() != Some(position) {
            self.session.set_cursor_position(Some(position));
        }
    }
    fn shortcuts(&mut self, ctx: &egui::Context) {
        if !cfg!(target_arch = "wasm32") {
            let fullscreen_shortcut = if cfg!(target_os = "macos") {
                (!self.native_menu).then_some((
                    egui::Modifiers::CTRL | egui::Modifiers::MAC_CMD,
                    egui::Key::F,
                ))
            } else {
                Some((egui::Modifiers::NONE, egui::Key::F11))
            };
            if fullscreen_shortcut.is_some_and(|(modifiers, key)| {
                ctx.input_mut(|input| input.consume_key(modifiers, key))
            }) {
                self.run_menu_action(MenuAction::Fullscreen, ctx);
                return;
            }
        }
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::CTRL, egui::Key::Backtick)) {
            self.run_menu_action(MenuAction::Toggle(MenuToggle::Console), ctx);
            return;
        }
        self.page_zoom_shortcuts(ctx);
        if self.ai_workstation_input_focused(ctx) {
            return;
        }
        if self.print_format_review.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.print_format_review = None;
            }
            return;
        }
        if self.pdf_export.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.pdf_export = None;
            }
            return;
        }
        if self.export_options.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.export_options = None;
            }
            return;
        }
        if self.proofreading.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.close_proofreading(ctx);
            } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F7)) {
                self.next_proofing_issue();
            }
            return;
        }
        if self.draft_compare.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.draft_compare = None;
            }
            return;
        }
        if self.gender_analysis.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.gender_analysis = None;
            }
            return;
        }
        if self.typewriter_settings_open {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.typewriter_settings_open = false;
            }
            return;
        }
        if self.more_continues_settings.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.more_continues_settings = None;
            }
            return;
        }
        if self.writer_preferences_open {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                if self.uncensored_confirmation_open
                    || self.wiktionary_confirmation_open
                    || self.pending_default_save_format.is_some()
                {
                    self.uncensored_confirmation_open = false;
                    self.wiktionary_confirmation_open = false;
                    self.pending_default_save_format = None;
                } else {
                    self.writer_preferences_open = false;
                }
            }
            return;
        }
        if self.header_footer_settings.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.header_footer_settings = None;
            }
            return;
        }
        if self.rename_character.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.rename_character = None;
            }
            return;
        }
        if self.appearance_map.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.appearance_map = None;
            }
            return;
        }
        if self.names_database.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.close_names_database(ctx);
            }
            return;
        }
        if self.dictionary.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.close_dictionary(ctx);
            }
            return;
        }
        if self.themes_open {
            if !egui::Popup::is_any_open(ctx)
                && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
            {
                self.themes_open = false;
            }
            return;
        }
        if self.elements_editor.is_some()
            || self.smart_types_editor.is_some()
            || self.production_dialog.is_some()
        {
            return;
        }
        if self.view == View::TranscriptionLibrary {
            self.transcription_shortcuts(ctx);
            return;
        }
        let command = egui::Modifiers::COMMAND;
        if self.session.document.kind.is_visual_workspace() {
            if self.session.document.kind == scrupulous_studio_doc::DocumentKind::Storyboard {
                self.storyboard_shortcuts(ctx);
            } else if self.session.document.kind == scrupulous_studio_doc::DocumentKind::PitchDeck {
                self.pitch_deck_shortcuts(ctx);
            }
            return;
        }
        if self.has_document() {
            for (modifiers, key, action) in [
                (command, egui::Key::CloseBracket, ProductionAction::Mark),
                (command, egui::Key::OpenBracket, ProductionAction::Clear),
                (
                    command | egui::Modifiers::SHIFT,
                    egui::Key::R,
                    ProductionAction::Next,
                ),
                (
                    command | egui::Modifiers::SHIFT,
                    egui::Key::J,
                    ProductionAction::EditSceneNumber,
                ),
            ] {
                if ctx.input_mut(|i| i.consume_key(modifiers, key)) {
                    self.run_menu_action(MenuAction::Production(action), ctx);
                    return;
                }
            }
        }
        let planning_view = matches!(self.view, View::Cards | View::Board | View::SceneMapping);
        if planning_view {
            self.all_selected = false;
            self.active_selection = None;
            self.multi_selection = None;
        }
        if self.has_document()
            && ctx.input_mut(|i| i.consume_key(command | egui::Modifiers::SHIFT, egui::Key::S))
        {
            self.file_action = Some(FileAction::SaveAs);
        } else if self.has_document() && ctx.input_mut(|i| i.consume_key(command, egui::Key::S)) {
            self.file_action = Some(FileAction::Save);
        }
        if ctx.input_mut(|i| i.consume_key(command, egui::Key::O)) {
            self.file_action = Some(FileAction::Open);
        }
        if ctx.input_mut(|i| i.consume_key(command | egui::Modifiers::SHIFT, egui::Key::N)) {
            self.file_action = Some(FileAction::NewNovel);
        } else if ctx.input_mut(|i| i.consume_key(command, egui::Key::N)) {
            self.file_action = Some(FileAction::New);
        }
        if self.has_document() && ctx.input_mut(|i| i.consume_key(command, egui::Key::W)) {
            self.run_menu_action(MenuAction::File(FileAction::CloseDocument), ctx);
            return;
        }
        if ctx.input_mut(|i| i.consume_key(command, egui::Key::Q)) {
            self.file_action = Some(FileAction::Quit);
        }
        if !self.has_document() {
            if self.unsaved() && ctx.input_mut(|i| i.consume_key(command, egui::Key::S)) {
                self.file_action = Some(FileAction::SaveProject);
            }
            return;
        }
        if self.writer_preferences.alternative_dialogue
            && matches!(self.view, View::Writing | View::Pages)
            && (ctx.input_mut(|input| {
                input.consume_key(command | egui::Modifiers::SHIFT, egui::Key::Period)
            }) || ctx.input_mut(|input| {
                input.consume_key(egui::Modifiers::CTRL | egui::Modifiers::ALT, egui::Key::L)
            }))
        {
            self.run_menu_action(MenuAction::AddAlternateDialogue, ctx);
            return;
        }
        if ctx.input_mut(|i| i.consume_key(command, egui::Key::P)) {
            self.file_action = Some(FileAction::Export("pdf"));
        }
        if ctx.input_mut(|i| i.consume_key(command | egui::Modifiers::ALT, egui::Key::E)) {
            self.open_elements_editor();
        }
        if ctx.input_mut(|i| i.consume_key(command | egui::Modifiers::SHIFT, egui::Key::T)) {
            self.run_menu_action(MenuAction::Toggle(MenuToggle::Typewriter), ctx);
        }
        if matches!(self.view, View::Writing | View::Pages)
            && ctx.input_mut(|i| i.consume_key(command | egui::Modifiers::SHIFT, egui::Key::F))
        {
            self.run_menu_action(MenuAction::Toggle(MenuToggle::FocusMode), ctx);
        }
        if ctx.input_mut(|i| i.consume_key(command, egui::Key::J)) {
            self.run_menu_action(MenuAction::Toggle(MenuToggle::Invisibles), ctx);
        }
        if ctx.input_mut(|i| i.consume_key(command | egui::Modifiers::SHIFT, egui::Key::D)) {
            self.open_dictionary(ctx, None);
        }
        if matches!(self.view, View::Writing | View::Pages)
            && ctx.input_mut(|i| i.consume_key(command, egui::Key::D))
        {
            self.toggle_dual_dialogue();
        }
        if matches!(self.view, View::Writing | View::Pages)
            && ctx.input_mut(|i| i.consume_key(command, egui::Key::B))
        {
            self.format_toggle_marker(ctx, "**");
        }
        if matches!(self.view, View::Writing | View::Pages)
            && ctx.input_mut(|i| i.consume_key(command, egui::Key::I))
        {
            self.format_toggle_marker(ctx, "*");
        }
        if matches!(self.view, View::Writing | View::Pages)
            && ctx.input_mut(|i| i.consume_key(command, egui::Key::U))
        {
            self.format_toggle_marker(ctx, "_");
        }
        if self.script_text_focus(ctx) && ctx.input_mut(|i| i.consume_key(command, egui::Key::A)) {
            self.select_all(ctx);
        }
        if self.all_selected {
            if ctx.input_mut(|i| i.consume_key(command, egui::Key::C)) {
                self.run_menu_action(MenuAction::Copy, ctx);
            }
            if ctx.input_mut(|i| i.consume_key(command, egui::Key::X)) {
                self.run_menu_action(MenuAction::Cut, ctx);
            }
            if ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
            }) {
                self.clear_document();
                self.all_selected = false;
                self.active_selection = None;
                self.multi_selection = None;
                ctx.request_repaint();
            }
            if ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)
            }) {
                self.all_selected = false;
                self.active_selection = None;
                self.multi_selection = None;
                ctx.request_repaint();
            }
        }
        if self.multi_selection.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::ArrowDown)) {
                self.extend_selection_down();
                ctx.request_repaint();
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::ArrowUp)) {
                self.extend_selection_up();
                ctx.request_repaint();
            }
            if ctx.input_mut(|i| i.consume_key(command, egui::Key::C)) {
                self.run_menu_action(MenuAction::Copy, ctx);
            }
            if ctx.input_mut(|i| i.consume_key(command, egui::Key::X)) {
                self.run_menu_action(MenuAction::Cut, ctx);
            }
            if ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
            }) {
                self.delete_multi_selection();
                ctx.request_repaint();
            }
            if ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)
                    || i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)
            }) {
                self.multi_selection = None;
                ctx.request_repaint();
            }
        }
        let completion_has_focus = self.completion_active == Some(self.session.selected)
            && self.completion_rect.is_some()
            && ctx.memory(|m| m.has_focus(egui::Id::unique(("paragraph", self.session.selected))));
        if self.script_text_focus(ctx)
            && !completion_has_focus
            && ctx
                .input(|i| i.key_pressed(egui::Key::ArrowDown) || i.key_pressed(egui::Key::ArrowUp))
        {
            ctx.memory_mut(|m| m.move_focus(egui::FocusDirection::None));
        }
        if self.script_text_focus(ctx)
            && ctx.memory(|m| m.focused()).is_none()
            && !self.all_selected
            && self.multi_selection.is_none()
            && ctx.input(|i| i.modifiers.is_none())
        {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)) {
                let target = if self
                    .session
                    .document
                    .paragraph(self.session.selected)
                    .is_some()
                {
                    self.next_editable_paragraph(self.session.selected)
                        .map(|p| p.id)
                } else {
                    self.session
                        .document
                        .paragraphs
                        .iter()
                        .find(|p| p.kind.is_printed() && !p.omitted)
                        .map(|p| p.id)
                };
                if let Some(target_id) = target {
                    let target_text_id = egui::Id::unique(("paragraph", target_id));
                    let mut state = egui::text_edit::TextEditState::load(ctx, target_text_id)
                        .unwrap_or_default();
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::one(
                            egui::text::CCursor::new(0),
                        )));
                    state.store(ctx, target_text_id);
                    self.select_nav(target_id);
                    ctx.memory_mut(|m| {
                        m.request_focus(target_text_id);
                        m.move_focus(egui::FocusDirection::None);
                    });
                    ctx.request_repaint();
                }
            } else if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)) {
                let target = if self
                    .session
                    .document
                    .paragraph(self.session.selected)
                    .is_some()
                {
                    self.prev_editable_paragraph(self.session.selected)
                        .map(|p| p.id)
                } else {
                    self.session
                        .document
                        .paragraphs
                        .iter()
                        .rev()
                        .find(|p| p.kind.is_printed() && !p.omitted)
                        .map(|p| p.id)
                };
                if let Some(target_id) = target {
                    let p = self.session.document.paragraph(target_id);
                    let len = p.map_or(0, |p| p.text.chars().count());
                    let target_text_id = egui::Id::unique(("paragraph", target_id));
                    let mut state = egui::text_edit::TextEditState::load(ctx, target_text_id)
                        .unwrap_or_default();
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::one(
                            egui::text::CCursor::new(len),
                        )));
                    state.store(ctx, target_text_id);
                    self.select_nav(target_id);
                    ctx.memory_mut(|m| {
                        m.request_focus(target_text_id);
                        m.move_focus(egui::FocusDirection::None);
                    });
                    ctx.request_repaint();
                }
            }
        }
        let modifiers = if cfg!(target_os = "macos") {
            command | egui::Modifiers::CTRL
        } else {
            command | egui::Modifiers::ALT
        };
        for (digit, key) in [
            egui::Key::Num0,
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
            egui::Key::Num7,
            egui::Key::Num8,
            egui::Key::Num9,
        ]
        .into_iter()
        .enumerate()
        {
            if (ctx.input_mut(|i| i.consume_key(command, key))
                || ctx.input_mut(|i| i.consume_key(modifiers, key)))
                && matches!(self.view, View::Writing | View::Pages)
            {
                let name = self
                    .session
                    .document
                    .element_definitions
                    .iter()
                    .find(|def| def.shortcut == Some(digit as u8))
                    .map(|def| def.name.clone())
                    .or_else(|| match digit {
                        1 => Some("Scene Heading".into()),
                        2 => Some("Action".into()),
                        3 => Some("Character".into()),
                        4 => Some("Parenthetical".into()),
                        5 => Some("Dialogue".into()),
                        6 => Some("Transition".into()),
                        7 => Some("Shot".into()),
                        8 => Some("Cast List".into()),
                        9 => Some("New Act".into()),
                        0 => Some("General".into()),
                        _ => None,
                    });
                if let Some(name) = name {
                    self.command(Command::SetElement {
                        id: self.session.selected,
                        name,
                    });
                }
            }
        }
        if ctx.input_mut(|i| i.consume_key(command, egui::Key::F)) && self.view != View::TitlePage {
            self.find_open = true;
        }
        if ctx.input_mut(|i| i.consume_key(command, egui::Key::G)) && self.find_open {
            let hits = self.find_hit_ids();
            if let Some(id) = hits.get(self.search_index % hits.len().max(1)) {
                self.select(*id);
                self.show_script_view();
                self.search_index += 1;
            } else if !self.query.is_empty() {
                self.status = "No matches".into();
            }
        }
        if ctx.input_mut(|i| {
            i.consume_key(command | egui::Modifiers::SHIFT, egui::Key::Z)
                || i.consume_key(command, egui::Key::Y)
        }) {
            self.session.redo();
        } else if ctx.input_mut(|i| i.consume_key(command, egui::Key::Z)) {
            self.session.undo();
        }
        if self.focus_mode_active()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.focus_mode = false;
            ctx.request_repaint();
        }
        if self.typewriter_active()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.toggle_typewriter();
        }
        if self.view == View::TitlePage
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.view = self.title_return_view;
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F7)) {
            self.next_proofing_issue();
        }
    }

    fn page_zoom_shortcuts(&mut self, ctx: &egui::Context) {
        if !matches!(self.view, View::Writing | View::Pages) {
            return;
        }

        let command = egui::Modifiers::COMMAND;
        let zoom_in = ctx.input_mut(|input| {
            input.consume_shortcut(&egui::KeyboardShortcut::new(command, egui::Key::Plus))
                || input.consume_shortcut(&egui::KeyboardShortcut::new(command, egui::Key::Equals))
        });
        let zoom_out = ctx.input_mut(|input| {
            input.consume_shortcut(&egui::KeyboardShortcut::new(command, egui::Key::Minus))
        });
        let reset = ctx.input_mut(|input| {
            input.consume_shortcut(&egui::KeyboardShortcut::new(command, egui::Key::Num0))
        });

        if self.page_zoom_locked {
            return;
        }

        if zoom_in {
            self.zoom = ((self.zoom + 0.1) * 10.0).round().clamp(6.0, 50.0) / 10.0;
            self.fit_page_width = false;
        } else if zoom_out {
            self.zoom = ((self.zoom - 0.1) * 10.0).round().clamp(6.0, 50.0) / 10.0;
            self.fit_page_width = false;
        } else if reset {
            self.zoom = 1.0;
            self.fit_page_width = false;
        }
    }
    fn find_bar(&mut self, ui: &mut egui::Ui) {
        if self.find_element_filter_enabled
            && self.find_element.as_ref().is_none_or(|selected| {
                !self
                    .session
                    .document
                    .element_definitions
                    .iter()
                    .any(|definition| &definition.name == selected)
            })
        {
            self.find_element = self.preferred_find_element();
        }
        ui.horizontal(|ui| {
            ui.label("Find");
            ui.add(egui::TextEdit::singleline(&mut self.query).desired_width(110.0));
            ui.label("Replace");
            ui.add(egui::TextEdit::singleline(&mut self.replacement).desired_width(110.0));
            ui.checkbox(&mut self.match_case, "Match case");
            let filter = ui.checkbox(&mut self.find_element_filter_enabled, "Limit to element");
            if filter.changed() && self.find_element_filter_enabled {
                self.find_element = self.preferred_find_element();
            }
            if self.find_element_filter_enabled {
                let selected_text = self.find_element.as_deref().unwrap_or("Action");
                egui::ComboBox::from_id_salt("find-element-filter")
                    .width(130.0)
                    .selected_text(selected_text)
                    .show_ui(ui, |ui| {
                        for definition in &self.session.document.element_definitions {
                            ui.selectable_value(
                                &mut self.find_element,
                                Some(definition.name.clone()),
                                &definition.name,
                            );
                        }
                    });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Close").clicked() {
                    self.find_open = false;
                }
                if ui.button("Replace All").clicked() {
                    self.command(Command::ReplaceAll {
                        query: self.query.clone(),
                        replacement: self.replacement.clone(),
                        match_case: self.match_case,
                        element_name: self
                            .find_element_filter_enabled
                            .then(|| self.find_element.clone())
                            .flatten(),
                    });
                }
                if ui.button("Next").clicked() {
                    let hits = self.find_hit_ids();
                    if let Some(id) = hits.get(self.search_index % hits.len().max(1)) {
                        self.select(*id);
                        self.show_script_view();
                        self.search_index += 1;
                    } else {
                        self.status = "No matches".into();
                    }
                }
            });
        });
    }

    fn preferred_find_element(&self) -> Option<String> {
        let definitions = &self.session.document.element_definitions;
        let preferred = if self.session.document.kind.is_long_form() {
            "Body Text"
        } else {
            "Action"
        };
        definitions
            .iter()
            .find(|definition| definition.name == preferred)
            .or_else(|| definitions.first())
            .map(|definition| definition.name.clone())
    }

    fn find_hit_ids(&self) -> Vec<Id> {
        let document = &self.session.document;
        let element_name = self
            .find_element_filter_enabled
            .then_some(self.find_element.as_deref())
            .flatten();
        document
            .paragraphs
            .iter()
            .filter(|paragraph| {
                element_name.is_none_or(|name| document.element_name(paragraph) == name)
                    && !scrupulous_studio_engine::find(
                        &paragraph.text,
                        &self.query,
                        self.match_case,
                    )
                    .is_empty()
            })
            .map(|paragraph| paragraph.id)
            .collect()
    }
    fn utility_dialogs(&mut self, ctx: &egui::Context) {
        if self.collaboration_open {
            let mut open = true;
            egui::Window::new("Collaboration")
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("Review your screenplay using script comments.");
                    ui.label(
                        "Share a saved Scrupulous file to include local notes and production data.",
                    );
                    ui.label("Live online collaboration is not connected.");
                });
            self.collaboration_open &= open;
        }
        self.update_sprint_timer(ctx);
        self.render_soundscape_popover(ctx);
    }
    fn quick_elements(&mut self, ctx: &egui::Context) {
        if self.appearance_map.is_some()
            || self.gender_analysis.is_some()
            || self.rename_character.is_some()
            || self.typewriter_settings_open
            || self.cursor_settings_open
            || self.names_database.is_some()
            || self.dictionary.is_some()
            || self.elements_editor.is_some()
            || self.smart_types_editor.is_some()
            || self.production_dialog.is_some()
            || self.themes_open
            || self.close_dialog.is_some()
            || self.draft_compare.is_some()
        {
            self.command_since = None;
            return;
        }
        let now = ctx.input(|i| i.time);
        let held = ctx.input(|i| i.modifiers.command);
        if !held {
            if self.command_since.take().is_some_and(|t| now - t >= 0.35)
                && matches!(self.view, View::Writing | View::Pages)
            {
                ctx.memory_mut(|m| {
                    m.request_focus(egui::Id::unique(("paragraph", self.session.selected)))
                });
            }
            return;
        }
        let start = *self.command_since.get_or_insert(now);
        if now - start < 0.35
            || !matches!(self.view, View::Writing | View::Pages)
            || self.file_action.is_some()
        {
            return;
        }
        egui::Window::new("Elements")
            .id(egui::Id::unique("quick-elements"))
            .anchor(egui::Align2::CENTER_TOP, [0.0, 72.0])
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                if let Some(p) = self.session.document.paragraph(self.session.selected) {
                    let id = p.id;
                    let current = p.kind;
                    for kind in Element::EDITABLE {
                        if ui.selectable_label(current == kind, kind.label()).clicked() {
                            self.command(Command::SetKind { id, kind });
                        }
                    }
                }
            });
    }
    fn dialogs(&mut self, ctx: &egui::Context) {
        self.about_window(ctx);
        if self.batch_watermark_open {
            let mut open = true;
            let mut request_close = false;
            egui::Window::new("Batch Watermark")
                .open(&mut open)
                .resizable(false)
                .show(ctx, |ui| {
                    ui.label("Generate a set of watermarked PDFs:");
                    for (selected, label) in self.batch_watermark_presets.iter_mut().zip([
                        "CONFIDENTIAL",
                        "DRAFT",
                        "FOR REVIEW",
                        "NOT FOR DISTRIBUTION",
                    ]) {
                        ui.checkbox(selected, label);
                    }
                    ui.checkbox(&mut self.batch_watermark_custom_enabled, "Custom watermark");
                    if self.batch_watermark_custom_enabled {
                        ui.text_edit_singleline(&mut self.batch_watermark_custom);
                    } else {
                        ui.add_enabled(
                            false,
                            egui::TextEdit::singleline(&mut self.batch_watermark_custom)
                                .hint_text("Custom watermark text"),
                        );
                    }
                    ui.add_space(6.0);
                    ui.label("Optional: create a personalized copy for each recipient");
                    ui.add(
                        egui::TextEdit::multiline(&mut self.batch_watermark_recipients)
                            .desired_rows(3)
                            .hint_text("One name per line"),
                    );
                    ui.checkbox(
                        &mut self.batch_watermark_random_noise,
                        "Use random noise fill",
                    );
                    ui.horizontal(|ui| {
                        if ui.button("Generate PDFs").clicked() {
                            if self
                                .batch_watermark_presets
                                .iter()
                                .any(|selected| *selected)
                                || (self.batch_watermark_custom_enabled
                                    && !self.batch_watermark_custom.trim().is_empty())
                                || !self.batch_watermark_recipients.trim().is_empty()
                            {
                                self.file_action = Some(FileAction::BatchWatermark);
                                request_close = true;
                            }
                        }
                        if ui.button("Cancel").clicked() {
                            self.batch_watermark_open = false;
                        }
                    });
                });
            self.batch_watermark_open = open && !request_close;
        }
    }
}

/// A stronger hairline: `ink` at about 43 % opacity.
fn strong_line(ink: Color32) -> Color32 {
    Color32::from_rgba_unmultiplied(ink.r(), ink.g(), ink.b(), 110)
}
