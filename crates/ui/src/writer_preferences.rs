use crate::{
    ControlRects, CursorSettings, ScriptApp,
    icons::{self, Icon},
    inspector::section_header,
    settings_window,
    theme::Palette,
};
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use scrupulous_studio_doc::{
    DefaultSaveFormat, DisplayFontWeights, DocumentKind, NovelFont, ProofreadingTimer,
    ScreenplayCompletionMode, ScreenplayFont, WriterPreferences,
};

const HEADER_HEIGHT: f32 = 56.0;
const TOOLBAR_HEIGHT: f32 = 42.0;
const CONTEXT_HEIGHT: f32 = 28.0;
const FOOTER_HEIGHT: f32 = 52.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) enum PreferencesSection {
    #[default]
    Typing,
    Cursor,
    Punctuation,
    Replacements,
    Proofreading,
    Screenplay,
    SceneHeadings,
    Export,
    Workspace,
    Novel,
    Academic,
    Markup,
}

impl PreferencesSection {
    const ALL: [Self; 12] = [
        Self::Typing,
        Self::Cursor,
        Self::Punctuation,
        Self::Replacements,
        Self::Proofreading,
        Self::Screenplay,
        Self::SceneHeadings,
        Self::Export,
        Self::Workspace,
        Self::Novel,
        Self::Academic,
        Self::Markup,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Typing => "Typing",
            Self::Cursor => "Cursor",
            Self::Punctuation => "Punctuation",
            Self::Replacements => "Replacements",
            Self::Proofreading => "Proofreading",
            Self::Screenplay => "Screenplay",
            Self::SceneHeadings => "Scene Headings",
            Self::Export => "Export",
            Self::Workspace => "Workspace",
            Self::Novel => "Novel",
            Self::Academic => "Academic",
            Self::Markup => "Markup",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::Typing => {
                "Fine-tune corrections, autocompletion, selection, and sentence spacing."
            }
            Self::Cursor => "Choose the cursor style and where this document reopens.",
            Self::Punctuation => "Choose how quotes and paired punctuation behave.",
            Self::Replacements => "Turn your shortcuts into words or phrases as you type.",
            Self::Proofreading => "Choose proofing rules and check formatting before printing.",
            Self::Screenplay => "Set up automatic formatting for screenplay elements.",
            Self::Novel | Self::Academic => "Choose the display font for this writing mode.",
            Self::SceneHeadings => "Choose the appearance and spacing of scene headings.",
            Self::Export => "Choose the default save format and export options.",
            Self::Markup => "Markdown and full Fountain syntax and display options.",
            Self::Workspace => "Manage experimental features and content-based document detection.",
        }
    }

    fn restore_defaults(
        self,
        preferences: &mut WriterPreferences,
        cursor_settings: &mut CursorSettings,
    ) {
        let defaults = WriterPreferences::default();
        match self {
            Self::Typing => {
                preferences.autocorrect = defaults.autocorrect;
                preferences.autocorrect_apostrophe_fixes = defaults.autocorrect_apostrophe_fixes;
                preferences.autocorrect_common_typos = defaults.autocorrect_common_typos;
                preferences.autocapitalize_first_word = defaults.autocapitalize_first_word;
                preferences.autocorrect_double_capitals = defaults.autocorrect_double_capitals;
                preferences.smart_selection = defaults.smart_selection;
                preferences.word_completion_suggestions = defaults.word_completion_suggestions;
                preferences.completion_names = defaults.completion_names;
                preferences.completion_places = defaults.completion_places;
                preferences.completion_acronyms = defaults.completion_acronyms;
                preferences.modern_language = defaults.modern_language;
                preferences.uncensored_words = defaults.uncensored_words;
                preferences.wiktionary_words = defaults.wiktionary_words;
                preferences.sentence_spacing = defaults.sentence_spacing;
            }
            Self::Cursor => {
                *cursor_settings = CursorSettings::default();
                preferences.save_cursor_position = defaults.save_cursor_position;
            }
            Self::Punctuation => {
                preferences.smart_quotes = defaults.smart_quotes;
                preferences.convert_dashes = defaults.convert_dashes;
                preferences.convert_ellipses = defaults.convert_ellipses;
                preferences.auto_pair_parentheses = defaults.auto_pair_parentheses;
                preferences.auto_pair_brackets = defaults.auto_pair_brackets;
                preferences.auto_pair_quotes = defaults.auto_pair_quotes;
            }
            Self::Replacements => preferences.autocorrect_replacements.clear(),
            Self::Markup => preferences.markup = defaults.markup,
            Self::Proofreading => {
                preferences.spell_checking = defaults.spell_checking;
                preferences.grammar_checking = defaults.grammar_checking;
                preferences.proofreading_timer = defaults.proofreading_timer;
                preferences.proofread_punctuation = defaults.proofread_punctuation;
                preferences.proofread_formatting = defaults.proofread_formatting;
                preferences.proofread_grammar = defaults.proofread_grammar;
                preferences.proofread_word_choice = defaults.proofread_word_choice;
                preferences.avoid_contractions_in_action = defaults.avoid_contractions_in_action;
                preferences.ignore_uppercase_words = defaults.ignore_uppercase_words;
                preferences.ignore_words_with_numbers = defaults.ignore_words_with_numbers;
                preferences.flag_repeated_words = defaults.flag_repeated_words;
                preferences.scan_format_errors_before_printing =
                    defaults.scan_format_errors_before_printing;
                preferences.personal_dictionary.clear();
                preferences.ignored_words.clear();
            }
            Self::Novel => {
                preferences.novel_font = defaults.novel_font;
                preferences.novel_font_weights = defaults.novel_font_weights;
            }
            Self::Academic => {
                preferences.academic_font = defaults.academic_font;
                preferences.academic_font_weights = defaults.academic_font_weights;
            }
            Self::Screenplay => {
                preferences.screenplay_completion_mode = defaults.screenplay_completion_mode;
                preferences.screenplay_font = defaults.screenplay_font;
                preferences.screenplay_font_weights = defaults.screenplay_font_weights;
                preferences.auto_format_transitions = defaults.auto_format_transitions;
                preferences.auto_format_shot_headings = defaults.auto_format_shot_headings;
                preferences.auto_format_character_cues = defaults.auto_format_character_cues;
                preferences.automatic_character_continued = defaults.automatic_character_continued;
                preferences.alternative_dialogue = defaults.alternative_dialogue;
            }
            Self::SceneHeadings => {
                preferences.format_scene_headings = defaults.format_scene_headings;
                preferences.bold_scene_headings = defaults.bold_scene_headings;
                preferences.underline_scene_headings = defaults.underline_scene_headings;
                preferences.scene_heading_spacing = defaults.scene_heading_spacing;
            }
            Self::Export => {
                preferences.default_save_format = defaults.default_save_format;
                preferences.show_export_options_before_saving =
                    defaults.show_export_options_before_saving;
            }
            Self::Workspace => {
                preferences.adaptive_document_extension = defaults.adaptive_document_extension;
            }
        }
    }
}

impl ScriptApp {
    pub(crate) fn load_writer_preferences_from_session(&mut self) {
        self.element_picker_active = None;
        self.element_picker_rect = None;
        self.element_picker_source_rect = None;
        self.uncensored_confirmation_open = false;
        self.wiktionary_confirmation_open = false;
        self.adaptive_import_confirmation_open = false;
        let preferences = self.session.document.writer_preferences.clone();
        self.check_spelling = preferences.spell_checking;
        self.check_grammar = preferences.grammar_checking;
        self.proof_options.ignore_uppercase = preferences.ignore_uppercase_words;
        self.proof_options.ignore_numbers = preferences.ignore_words_with_numbers;
        self.proof_options.check_repeated_words = preferences.flag_repeated_words;
        self.proof_options.check_punctuation = preferences.proofread_punctuation;
        self.proof_options.check_formatting = preferences.proofread_formatting;
        self.proof_options.check_grammar_rules = preferences.proofread_grammar;
        self.proof_options.check_word_choice = preferences.proofread_word_choice;
        self.proof_options.avoid_contractions_in_action = preferences.avoid_contractions_in_action;
        self.writer_preferences = preferences;
        self.pending_cursor = None;
        self.scroll_to = None;
        if self.writer_preferences.save_cursor_position
            && let Some(saved) = self.session.document.saved_cursor_position
            && let Some(paragraph) = self.session.document.paragraph(saved.paragraph)
        {
            let offset = saved.offset.min(paragraph.text.chars().count());
            self.session.select(saved.paragraph);
            self.pending_cursor = Some((saved.paragraph, offset));
            self.scroll_to = Some(saved.paragraph);
        }
    }

    pub fn open_writer_preferences(&mut self) {
        self.writer_preferences_open = true;
    }

    #[doc(hidden)]
    pub fn writer_preferences_preview_section(&mut self, section: usize) {
        self.open_writer_preferences();
        self.writer_preferences_section = PreferencesSection::ALL
            .get(section)
            .copied()
            .unwrap_or_default();
    }

    #[doc(hidden)]
    pub fn writer_preferences_preview_uncensored_confirmation(&mut self) {
        self.open_writer_preferences();
        self.uncensored_confirmation_open = true;
    }

    pub(crate) fn writer_preferences_window(&mut self, ctx: &egui::Context) {
        if !self.writer_preferences_open {
            self.uncensored_confirmation_open = false;
            self.wiktionary_confirmation_open = false;
            self.adaptive_import_confirmation_open = false;
            return;
        }
        let before = self.writer_preferences.clone();
        let palette = self.palette();
        let accent = self.inspector_accent();
        let dark = self.dark;
        let screen = ctx.content_rect();
        let dialog_width = (screen.width() - 48.0).clamp(280.0, 700.0);
        let toolbar_height = TOOLBAR_HEIGHT;
        let chrome_height = HEADER_HEIGHT + toolbar_height + CONTEXT_HEIGHT + FOOTER_HEIGHT;
        let body_height = (screen.height() - chrome_height - 48.0).clamp(100.0, 560.0);
        let top = ((screen.height() - chrome_height - body_height) / 2.0).max(12.0);
        let preferences = &mut self.writer_preferences;
        let cursor_settings = &mut self.cursor_settings;
        let document_kind = self.session.document.kind;
        let section = &mut self.writer_preferences_section;
        let controls = &mut self.control_rects;
        let mut close = false;
        let modal_id = egui::Id::unique("writer-preferences-window");
        let modal = egui::Modal::new(modal_id)
            .area(
                egui::Modal::default_area(modal_id).anchor(Align2::CENTER_TOP, Vec2::new(0.0, top)),
            )
            .frame(
                egui::Frame::popup(&ctx.style_of(ctx.theme()))
                    .fill(palette.chrome)
                    .inner_margin(0)
                    .stroke(Stroke::new(1.0, palette.line))
                    .corner_radius(0),
            )
            .show(ctx, |ui| {
                ui.set_width(dialog_width);
                ui.set_max_width(dialog_width);
                settings_window::style(ui, palette, accent);
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                close = settings_window::header(
                    ui,
                    "Writer’s Preferences",
                    "Preferences Close",
                    controls,
                    palette,
                );
                preferences_toolbar(ui, section, document_kind, controls, palette, accent);

                let (banner, _) =
                    ui.allocate_exact_size(Vec2::new(dialog_width, CONTEXT_HEIGHT), Sense::hover());
                ui.painter().rect_filled(banner, 0, palette.lane);
                ui.painter().text(
                    banner.left_center() + Vec2::new(20.0, 0.0),
                    Align2::LEFT_CENTER,
                    if *section == PreferencesSection::Workspace {
                        "APPLICATION"
                    } else {
                        "WRITING & EDITING"
                    },
                    FontId::proportional(9.0),
                    accent,
                );
                ui.painter().text(
                    banner.right_center() - Vec2::new(20.0, 0.0),
                    Align2::RIGHT_CENTER,
                    section.label(),
                    FontId::proportional(10.0),
                    palette.muted,
                );
                hairline(ui, banner, palette);

                let (body, _) =
                    ui.allocate_exact_size(Vec2::new(dialog_width, body_height), Sense::hover());
                controls.insert("Preferences Content".into(), body);
                ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt(("writer-preferences-content", *section))
                        .max_height(body_height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            egui::Frame::NONE
                                .inner_margin(egui::Margin::symmetric(20, 14))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
                                    ui.label(
                                        RichText::new(section.label())
                                            .size(17.0)
                                            .strong()
                                            .color(palette.ink),
                                    );
                                    ui.label(
                                        RichText::new(section.description())
                                            .size(11.0)
                                            .color(palette.muted),
                                    );
                                    ui.add_space(4.0);
                                    section_options(
                                        ui,
                                        *section,
                                        document_kind,
                                        preferences,
                                        &mut self.pending_default_save_format,
                                        cursor_settings,
                                        dark,
                                        &mut self.proofreading_word_input,
                                        &mut self.proofreading_ignore_input,
                                        controls,
                                        palette,
                                        accent,
                                    );
                                    if *section == PreferencesSection::Workspace
                                        && self.quick_query_facts.available()
                                    {
                                        let button = ui.button("Quick Query…");
                                        controls
                                            .insert("Preferences Quick Query".into(), button.rect);
                                        if button.clicked() {
                                            self.quick_query_facts.settings_open = true;
                                            close = true;
                                        }
                                    }
                                });
                        });
                });
                window_footer(
                    ui,
                    *section,
                    preferences,
                    cursor_settings,
                    controls,
                    palette,
                );
            });

        self.control_rects
            .insert("Preferences Window".into(), modal.response.rect);
        if !before.uncensored_words && self.writer_preferences.uncensored_words {
            // Keep the preference off until the acknowledgment is accepted.
            self.writer_preferences.uncensored_words = false;
            self.uncensored_confirmation_open = true;
        }
        if !before.wiktionary_words && self.writer_preferences.wiktionary_words {
            // Keep the preference off until the experimental notice is accepted.
            self.writer_preferences.wiktionary_words = false;
            self.wiktionary_confirmation_open = true;
        }
        if !before.adaptive_document_extension
            && self.writer_preferences.adaptive_document_extension
        {
            // Keep adaptive detection off until its limitations are acknowledged.
            self.writer_preferences.adaptive_document_extension = false;
            self.adaptive_import_confirmation_open = true;
        }
        if self.uncensored_confirmation_open
            && let Some(accepted) =
                uncensored_confirmation(ctx, &mut self.control_rects, palette, accent)
        {
            self.uncensored_confirmation_open = false;
            self.writer_preferences.uncensored_words = accepted;
        } else if self.wiktionary_confirmation_open
            && let Some(accepted) =
                wiktionary_confirmation(ctx, &mut self.control_rects, palette, accent)
        {
            self.wiktionary_confirmation_open = false;
            self.writer_preferences.wiktionary_words = accepted;
        } else if self.adaptive_import_confirmation_open
            && let Some(accepted) =
                adaptive_import_confirmation(ctx, &mut self.control_rects, palette, accent)
        {
            self.adaptive_import_confirmation_open = false;
            self.writer_preferences.adaptive_document_extension = accepted;
        }
        let format_confirmation_shown = self.pending_default_save_format.is_some();
        if let Some(format) = self.pending_default_save_format
            && let Some(confirmed) = default_save_format_confirmation(
                ctx,
                &mut self.control_rects,
                palette,
                accent,
                format,
            )
        {
            self.pending_default_save_format = None;
            if confirmed {
                self.writer_preferences.default_save_format = format;
            }
        }
        let confirmation_shown = self.uncensored_confirmation_open
            || self.wiktionary_confirmation_open
            || self.adaptive_import_confirmation_open
            || format_confirmation_shown;
        if self.writer_preferences != before {
            if self.writer_preferences.valid() {
                let preferences = self.writer_preferences.clone();
                self.check_spelling = preferences.spell_checking;
                self.check_grammar = preferences.grammar_checking;
                self.proof_options.ignore_uppercase = preferences.ignore_uppercase_words;
                self.proof_options.ignore_numbers = preferences.ignore_words_with_numbers;
                self.proof_options.check_repeated_words = preferences.flag_repeated_words;
                self.proof_options.check_punctuation = preferences.proofread_punctuation;
                self.proof_options.check_formatting = preferences.proofread_formatting;
                self.proof_options.check_grammar_rules = preferences.proofread_grammar;
                self.proof_options.check_word_choice = preferences.proofread_word_choice;
                self.proof_options.avoid_contractions_in_action =
                    preferences.avoid_contractions_in_action;
                self.session.set_writer_preferences(preferences);
                if let Err(error) = self.sync_current() {
                    self.error = Some(error);
                }
            } else {
                self.writer_preferences = before;
            }
        }
        if close || (!confirmation_shown && modal.should_close()) {
            self.writer_preferences_open = false;
            self.uncensored_confirmation_open = false;
            self.wiktionary_confirmation_open = false;
            self.adaptive_import_confirmation_open = false;
            self.pending_default_save_format = None;
        }
    }
}

fn uncensored_confirmation(
    ctx: &egui::Context,
    controls: &mut ControlRects,
    palette: Palette,
    accent: Color32,
) -> Option<bool> {
    let mut choice = None;
    let width = (ctx.content_rect().width() - 80.0).clamp(180.0, 440.0);
    let modal = egui::Modal::new(egui::Id::unique("uncensored-completion-confirmation"))
        .frame(
            egui::Frame::popup(&ctx.style_of(ctx.theme()))
                .fill(palette.chrome)
                .stroke(Stroke::new(1.0, palette.line))
                .inner_margin(20)
                .corner_radius(0),
        )
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.set_max_width(width);
            settings_window::style(ui, palette, accent);
            ui.label(
                RichText::new("Enable Uncensored Suggestions?")
                    .size(16.0)
                    .strong(),
            );
            ui.add_space(10.0);
            ui.label(
                "I acknowledge that I am over 18 years old and mature enough to read explicit language.",
            );
            ui.add_space(16.0);
            ui.horizontal_wrapped(|ui| {
                let cancel = ui.button("Cancel");
                controls.insert("Preferences Uncensored Cancel".into(), cancel.rect);
                if cancel.clicked() {
                    choice = Some(false);
                }
                let accept = ui.button("Accept and Enable");
                controls.insert("Preferences Uncensored Accept".into(), accept.rect);
                if accept.clicked() {
                    choice = Some(true);
                }
            });
        });
    controls.insert(
        "Preferences Uncensored Confirmation".into(),
        modal.response.rect,
    );
    choice.or_else(|| modal.should_close().then_some(false))
}

fn wiktionary_confirmation(
    ctx: &egui::Context,
    controls: &mut ControlRects,
    palette: Palette,
    accent: Color32,
) -> Option<bool> {
    let mut choice = None;
    let width = (ctx.content_rect().width() - 80.0).clamp(180.0, 440.0);
    let modal = egui::Modal::new(egui::Id::unique("wiktionary-completion-confirmation"))
        .frame(
            egui::Frame::popup(&ctx.style_of(ctx.theme()))
                .fill(palette.chrome)
                .stroke(Stroke::new(1.0, palette.line))
                .inner_margin(20)
                .corner_radius(0),
        )
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.set_max_width(width);
            settings_window::style(ui, palette, accent);
            ui.label(
                RichText::new("Enable Experimental Wiktionary Suggestions?")
                    .size(16.0)
                    .strong(),
            );
            ui.add_space(10.0);
            ui.label(
                "This list contains more than 677,000 English Wiktionary headwords, including rare, archaic, regional, technical, offensive, explicit, and nonstandard terms. It is experimental and may suggest words that are unsuitable for general writing.",
            );
            ui.add_space(16.0);
            ui.horizontal_wrapped(|ui| {
                let cancel = ui.button("Cancel");
                controls.insert("Preferences Wiktionary Cancel".into(), cancel.rect);
                if cancel.clicked() {
                    choice = Some(false);
                }
                let accept = ui.button("Accept and Enable");
                controls.insert("Preferences Wiktionary Accept".into(), accept.rect);
                if accept.clicked() {
                    choice = Some(true);
                }
            });
        });
    controls.insert(
        "Preferences Wiktionary Confirmation".into(),
        modal.response.rect,
    );
    choice.or_else(|| modal.should_close().then_some(false))
}

fn default_save_format_confirmation(
    ctx: &egui::Context,
    controls: &mut ControlRects,
    palette: Palette,
    accent: Color32,
    format: DefaultSaveFormat,
) -> Option<bool> {
    let mut choice = None;
    let width = (ctx.content_rect().width() - 80.0).clamp(260.0, 520.0);
    let modal = egui::Modal::new(egui::Id::unique("default-save-format-confirmation"))
        .frame(
            egui::Frame::popup(&ctx.style_of(ctx.theme()))
                .fill(palette.chrome)
                .stroke(Stroke::new(1.0, palette.line))
                .inner_margin(20)
                .corner_radius(0),
        )
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.set_max_width(width);
            settings_window::style(ui, palette, accent);
            ui.label(
                RichText::new("Use a compatibility format by default?")
                    .size(16.0)
                    .strong(),
            );
            ui.add_space(10.0);
            ui.label(format!(
                "{} does not preserve every Scrupulous feature. FDX may rely on private metadata that other apps can remove; Open Screenwriting Format XML omits project data and several advanced screenplay features. Keep a .scrupulous-project copy when you need the complete workspace.",
                format.label()
            ));
            ui.add_space(16.0);
            ui.horizontal_wrapped(|ui| {
                let cancel = ui.button("Keep .scrupulous-project");
                controls.insert("Preferences Save Format Warning Cancel".into(), cancel.rect);
                if cancel.clicked() {
                    choice = Some(false);
                }
                let accept = ui.button(format!("Use {} by default", format.label()));
                controls.insert("Preferences Save Format Warning Accept".into(), accept.rect);
                if accept.clicked() {
                    choice = Some(true);
                }
            });
        });
    controls.insert(
        "Preferences Save Format Warning".into(),
        modal.response.rect,
    );
    choice.or_else(|| modal.should_close().then_some(false))
}

fn hairline(ui: &egui::Ui, rect: Rect, palette: Palette) {
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        Stroke::new(1.0, palette.line),
    );
}

fn preferences_toolbar(
    ui: &mut egui::Ui,
    section: &mut PreferencesSection,
    document_kind: DocumentKind,
    controls: &mut ControlRects,
    palette: Palette,
    accent: Color32,
) {
    let show_novel = document_kind.is_novel();
    let show_academic = document_kind.is_academic_writing();
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), TOOLBAR_HEIGHT),
        Sense::hover(),
    );
    if !show_novel && *section == PreferencesSection::Novel {
        *section = if show_academic {
            PreferencesSection::Academic
        } else {
            PreferencesSection::Screenplay
        };
    }
    if !show_academic && *section == PreferencesSection::Academic {
        *section = if show_novel {
            PreferencesSection::Novel
        } else {
            PreferencesSection::Screenplay
        };
    }
    let items = PreferencesSection::ALL.into_iter().filter(|&item| {
        (show_novel || item != PreferencesSection::Novel)
            && (show_academic || item != PreferencesSection::Academic)
    });
    let width = rect.width() / items.clone().count() as f32;
    for (index, item) in items.enumerate() {
        let item_rect = Rect::from_min_size(
            rect.min + Vec2::new(index as f32 * width, 0.0),
            Vec2::new(width, TOOLBAR_HEIGHT),
        );
        let response = ui.interact(
            item_rect,
            ui.scope_id().with(("preferences-section", item)),
            Sense::click(),
        );
        if response.clicked() {
            *section = item;
        }
        let selected = *section == item;
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, selected, item.label())
        });
        if selected || response.hovered() {
            ui.painter()
                .rect_filled(item_rect.shrink2(Vec2::new(4.0, 5.0)), 0, palette.lane);
        }
        let ink = if selected {
            accent
        } else if response.hovered() {
            palette.ink
        } else {
            palette.muted
        };
        draw_section_icon(
            ui.painter(),
            Rect::from_center_size(item_rect.center(), Vec2::splat(18.0)),
            item,
            ink,
            palette.chrome,
        );
        if selected {
            ui.painter().circle_filled(
                Pos2::new(item_rect.center().x, item_rect.bottom() - 3.5),
                2.0,
                accent,
            );
        }
        if response.has_focus() {
            ui.painter().rect_stroke(
                item_rect.shrink(3.0),
                0,
                Stroke::new(1.0, accent),
                StrokeKind::Inside,
            );
        }
        controls.insert(
            format!("Preferences Section {}", item.label()),
            response.rect,
        );
        response.on_hover_text(format!("{}\n{}", item.label(), item.description()));
    }
    hairline(ui, rect, palette);
}

fn draw_section_icon(
    painter: &egui::Painter,
    rect: Rect,
    section: PreferencesSection,
    color: Color32,
    background: Color32,
) {
    match section {
        PreferencesSection::Typing => {
            icons::draw_symbol(painter, rect, icons::Symbol::Keyboard, color);
        }
        PreferencesSection::Punctuation => {
            icons::draw_symbol(painter, rect, icons::Symbol::Quotes, color);
        }
        PreferencesSection::Replacements => {
            icons::draw_symbol(painter, rect, icons::Symbol::Replacements, color);
        }
        PreferencesSection::Proofreading => {
            icons::draw(painter, rect, Icon::PageView, color, background)
        }
        PreferencesSection::Screenplay => {
            icons::draw(painter, rect, Icon::ScriptPage, color, background)
        }
        PreferencesSection::Novel => icons::draw(painter, rect, Icon::BookOpen, color, background),
        PreferencesSection::Academic => {
            icons::draw(painter, rect, Icon::Documents, color, background)
        }
        PreferencesSection::SceneHeadings => {
            icons::draw(painter, rect, Icon::Title, color, background)
        }
        PreferencesSection::Export => icons::draw(painter, rect, Icon::Export, color, background),
        PreferencesSection::Workspace => {
            icons::draw(painter, rect, Icon::ProjectFile, color, background)
        }
        PreferencesSection::Markup => {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "{ }",
                FontId::monospace(15.0),
                color,
            );
        }
        PreferencesSection::Cursor => {
            icons::draw_symbol(painter, rect, icons::Symbol::Cursor, color);
        }
    }
}

fn window_footer(
    ui: &mut egui::Ui,
    section: PreferencesSection,
    preferences: &mut WriterPreferences,
    cursor_settings: &mut CursorSettings,
    controls: &mut ControlRects,
    palette: Palette,
) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), FOOTER_HEIGHT),
        Sense::hover(),
    );
    ui.painter()
        .hline(rect.x_range(), rect.top(), Stroke::new(1.0, palette.line));
    let button_rect = Rect::from_min_size(
        Pos2::new(rect.right() - 154.0, rect.center().y - 14.0),
        Vec2::new(134.0, 28.0),
    );
    let response = ui
        .put(
            button_rect,
            egui::Button::new("Restore Defaults").corner_radius(0),
        )
        .on_hover_text(format!("Restore defaults for {}", section.label()));
    controls.insert("Preferences Restore Defaults".into(), response.rect);
    if response.clicked() {
        section.restore_defaults(preferences, cursor_settings);
    }
}

fn font_weight_controls(
    ui: &mut egui::Ui,
    weights: &mut DisplayFontWeights,
    controls: &mut ControlRects,
    palette: Palette,
    accent: Color32,
) {
    section_header(ui, "Display Font Weight", None, palette, accent);
    for (label, value, bold) in [
        ("Regular weight", &mut weights.regular, false),
        ("Bold weight", &mut weights.bold, true),
    ] {
        let range = DisplayFontWeights::range(bold);
        let limits = format!("{}–{}", range.start(), range.end());
        let response = ui
            .add(
                egui::Slider::new(value, range)
                    .step_by(f64::from(DisplayFontWeights::STEP))
                    .text(label),
            )
            .on_hover_text(limits);
        controls.insert(format!("Preferences {label}"), response.rect);
    }
}

#[allow(clippy::too_many_arguments)]
fn checkbox(
    ui: &mut egui::Ui,
    controls: &mut ControlRects,
    value: &mut bool,
    key: &str,
    title: &str,
    description: &str,
    palette: Palette,
) {
    let width = ui.available_width();
    ui.push_id(key, |ui| {
        ui.horizontal_top(|ui| {
            let text = ui.allocate_ui_with_layout(
                Vec2::new((width - 40.0).max(100.0), 0.0),
                egui::Layout::top_down(egui::Align::Min),
                |ui| {
                    ui.set_width((width - 40.0).max(100.0));
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(title).size(12.0).color(palette.ink));
                    ui.label(RichText::new(description).size(10.5).color(palette.muted));
                },
            );
            let label = ui.interact(
                text.response.rect,
                ui.scope_id().with("label"),
                Sense::click(),
            );
            let mut toggle = ui.add(egui::Checkbox::without_text(value));
            toggle.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *value, title)
            });
            if label.clicked() {
                *value = !*value;
                toggle.mark_changed();
            }
            controls.insert(format!("Preferences {key}"), toggle.rect);
        });
    });
    ui.add_space(3.0);
}

fn spacing_control(
    ui: &mut egui::Ui,
    controls: &mut ControlRects,
    value: &mut u8,
    name: &str,
    scene_lines: bool,
    palette: Palette,
    accent: Color32,
) {
    let labels = if scene_lines {
        ["One line", "Two lines"]
    } else {
        ["One space", "Two spaces"]
    };
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width().min(320.0), 28.0),
        Sense::hover(),
    );
    ui.painter().rect_filled(rect, 0, palette.lane);
    ui.painter()
        .rect_stroke(rect, 0, Stroke::new(1.0, palette.line), StrokeKind::Inside);
    for (index, label) in labels.into_iter().enumerate() {
        let number = index as u8 + 1;
        let segment = Rect::from_min_size(
            rect.min + Vec2::new(index as f32 * rect.width() / 2.0, 0.0),
            Vec2::new(rect.width() / 2.0, rect.height()),
        );
        let response = ui.interact(segment, ui.scope_id().with((name, number)), Sense::click());
        if response.clicked() {
            *value = number;
        }
        let selected = *value == number;
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, label)
        });
        if selected || response.hovered() {
            ui.painter().rect_filled(
                segment.shrink(1.0),
                0,
                if selected { accent } else { palette.chrome },
            );
        }
        if response.has_focus() {
            ui.painter().rect_stroke(
                segment.expand(2.0),
                0,
                Stroke::new(1.0, accent),
                StrokeKind::Inside,
            );
        }
        ui.painter().text(
            segment.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(11.0),
            if selected {
                palette.chrome
            } else {
                palette.muted
            },
        );
        controls.insert(format!("Preferences {name} {number}"), response.rect);
    }
}

fn markup_reference(
    ui: &mut egui::Ui,
    title: &str,
    rows: &[(&str, &str)],
    palette: Palette,
    accent: Color32,
) {
    ui.add_space(8.0);
    section_header(ui, title, None, palette, accent);
    for (label, example) in rows {
        ui.label(RichText::new(*label).strong().color(palette.ink));
        ui.label(RichText::new(*example).monospace().color(palette.muted));
    }
}

fn section_options(
    ui: &mut egui::Ui,
    section: PreferencesSection,
    document_kind: DocumentKind,
    preferences: &mut WriterPreferences,
    pending_default_save_format: &mut Option<DefaultSaveFormat>,
    cursor_settings: &mut CursorSettings,
    dark: bool,
    word_input: &mut String,
    ignore_input: &mut String,
    controls: &mut ControlRects,
    palette: Palette,
    accent: Color32,
) {
    match section {
        PreferencesSection::Markup => {
            section_header(ui, "Inline formatting", None, palette, accent);
            let markup = &mut preferences.markup;
            for (setting, name, example) in [
                (&mut markup.bold, "Bold", "**bold**"),
                (&mut markup.italic, "Italic", "*italic*"),
                (&mut markup.underline, "Underline", "_underline_"),
                (&mut markup.highlight, "Highlight", "+highlight+"),
                (
                    &mut markup.strikethrough,
                    "Strikethrough",
                    "~~strikethrough~~",
                ),
                (
                    &mut markup.links,
                    "Links",
                    "[Text](URL) or [Text][Name] with [Name]: URL",
                ),
                (&mut markup.term_lists, "Term lists", "Key :: Value"),
            ] {
                checkbox(ui, controls, setting, name, name, example, palette);
            }
            ui.add_space(8.0);
            section_header(ui, "PDF preview and export", None, palette, accent);
            for (setting, name, example) in [
                (
                    &mut markup.includes,
                    "Included files",
                    "{{INCLUDE: path/to/file.md}}",
                ),
                (
                    &mut markup.table_of_contents,
                    "Table of contents",
                    "{{TOC}} or {{TOC: # ###}}",
                ),
                (
                    &mut markup.running_text,
                    "Headers and footers",
                    "{{HEADER: Title | Draft | %p}}",
                ),
            ] {
                checkbox(ui, controls, setting, name, name, example, palette);
            }
            markup_reference(
                ui,
                "PDF commands",
                &[
                    ("Footer", "{{FOOTER: Title}}"),
                    (
                        "Header and footer tokens",
                        "%p current page · %pp page count · %# section · %none off",
                    ),
                    (
                        "Alignment",
                        "One slot defaults to right for headers and center for footers. Use left | right or left | center | right.",
                    ),
                    ("Page numbering", "{{PAGENUMBER: 3}}"),
                    ("Series", "{{SERIES: 3}}, then {{SERIES}}"),
                ],
                palette,
                accent,
            );
            markup_reference(
                ui,
                "Screenplay",
                &[
                    (
                        "Scene heading",
                        "INT. ROOM - DAY, EXT. MEADOW - MORNING #3#, or .FORCED HEADING",
                    ),
                    (
                        "Character and dual dialogue",
                        "CHARACTER, @ŻONA, or CHARACTER ^",
                    ),
                    (
                        "Dialogue and parenthetical",
                        "Dialogue follows a cue or (parenthetical).",
                    ),
                    ("Transition", "CUT TO: or DISSOLVE >"),
                    ("Lyrics and forced action", "~Lyrics, !Action"),
                ],
                palette,
                accent,
            );
            markup_reference(
                ui,
                "Document structure",
                &[
                    ("Heading levels", "# Heading through ###### Heading"),
                    (
                        "Blockquote, centered, right aligned",
                        "> Quote, > Centered <, Right aligned >",
                    ),
                    ("Notes and synopsis", "[[Note]], = Synopsis"),
                    ("Page break and boneyard", "===, /* hidden text */"),
                    ("Lists", "* item, - item, 1. item"),
                    (
                        "Table",
                        "| Heading | Heading |\n| --- | --- |\n| Cell | Cell |",
                    ),
                ],
                palette,
                accent,
            );
        }
        PreferencesSection::Workspace => {
            checkbox(
                ui,
                controls,
                &mut preferences.adaptive_document_extension,
                "Adaptive Document Extension",
                "Scan documents with unknown extensions",
                "Identify supported content when a file extension is missing, unfamiliar, or misleading. Recognizes PDFs and image-page ZIP archives by page signatures, scans PNG, JPEG, WebP, BMP, and GIF images, and imports every page of multipage TIFF scans. It also detects supported text and markup. Long scans show cancellable progress.",
                palette,
            );
            ui.label(
                RichText::new("Some files may not be detected correctly. Mixed-format files may import only the elements Scrupulous can recognize.")
                    .size(10.0)
                    .color(palette.muted),
            );
        }
        PreferencesSection::Typing => {
            section_header(ui, "Corrections", None, palette, accent);
            checkbox(
                ui,
                controls,
                &mut preferences.autocorrect,
                "Autocorrect (i to I)",
                "Autocorrect",
                "Capitalize “I” and its contractions, such as \"I'm\" and \"I've.\"",
                palette,
            );
            checkbox(
                ui,
                controls,
                &mut preferences.autocorrect_apostrophe_fixes,
                "Autocorrect apostrophe fixes",
                "Fix missing apostrophes",
                "Add apostrophes to contractions, such as “dont” to “don't”, after compatible subjects.",
                palette,
            );
            checkbox(
                ui,
                controls,
                &mut preferences.autocorrect_common_typos,
                "Autocorrect common typos",
                "Correct common typos",
                "Correct common spelling mistakes, such as “teh” to “the”, as you type.",
                palette,
            );
            checkbox(
                ui,
                controls,
                &mut preferences.autocapitalize_first_word,
                "Autocapitalize first word",
                "Capitalize the first word",
                "Start each new sentence with a capital letter.",
                palette,
            );
            checkbox(
                ui,
                controls,
                &mut preferences.autocorrect_double_capitals,
                "Autocorrect DOuble CApitals",
                "Correct double capitals",
                "Turn accidental DOuble CApitals into normal capitalization.",
                palette,
            );

            section_header(ui, "Selection", None, palette, accent);
            checkbox(
                ui,
                controls,
                &mut preferences.smart_selection,
                "Smart Selection",
                "Smart selection",
                "Select a whole word with a double-click.",
                palette,
            );

            section_header(ui, "Autocompletion", None, palette, accent);
            checkbox(
                ui,
                controls,
                &mut preferences.word_completion_suggestions,
                "Word Completion Suggestions",
                "Autocompletion suggestions",
                "Show completion suggestions as you type.",
                palette,
            );
            ui.add_enabled_ui(preferences.word_completion_suggestions, |ui| {
                ui.indent("word-completion-options", |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (value, title, description) in [
                            (
                                &mut preferences.completion_names,
                                "Names",
                                "Include personal names in word suggestions.",
                            ),
                            (
                                &mut preferences.completion_places,
                                "Places",
                                "Include place names in word suggestions.",
                            ),
                            (
                                &mut preferences.completion_acronyms,
                                "Acronyms",
                                "Include acronyms in ALL CAPS in word suggestions.",
                            ),
                            (
                                &mut preferences.modern_language,
                                "Modern Language",
                                "Include words from the standard supplemental word list in suggestions.",
                            ),
                            (
                                &mut preferences.uncensored_words,
                                "Uncensored",
                                "Include words from the uncensored word list in suggestions.",
                            ),
                            (
                                &mut preferences.wiktionary_words,
                                "Wiktionary Words",
                                "Include words from the experimental Wiktionary word list in suggestions.",
                            ),
                        ] {
                            let response = ui.checkbox(value, title).on_hover_text(description);
                            controls
                                .insert(format!("Preferences Completion {title}"), response.rect);
                        }
                    });
                });
            });

            section_header(ui, "Sentence spacing", None, palette, accent);
            spacing_control(
                ui,
                controls,
                &mut preferences.sentence_spacing,
                "Sentence spacing",
                false,
                palette,
                accent,
            );
        }
        PreferencesSection::Cursor => {
            crate::cursor::cursor_preview_card(ui, cursor_settings, palette, dark);
            crate::cursor::cursor_options(ui, cursor_settings, controls);
            section_header(ui, "Document", None, palette, accent);
            checkbox(
                ui,
                controls,
                &mut preferences.save_cursor_position,
                "Save cursor position in document",
                "Save cursor position in document",
                "Reopen this document at the last text insertion point.",
                palette,
            );
        }
        PreferencesSection::Punctuation => {
            section_header(ui, "Typography", None, palette, accent);
            checkbox(
                ui,
                controls,
                &mut preferences.smart_quotes,
                "Smart Quotes",
                "Smart quotes",
                "Use typographic quotes as you type, and smart apostrophes when importing, copying, pasting, or exporting text.",
                palette,
            );
            if document_kind.is_screenplay() || document_kind.is_long_form() {
                let (dash_title, dash_description, ellipsis_title, ellipsis_description) =
                    if document_kind.is_long_form() {
                        (
                            "Double hyphens → em dash",
                            "Convert -- to — as you type.",
                            "Three periods → ellipsis",
                            "Convert ... to … as you type.",
                        )
                    } else {
                        (
                            "Em dash → double hyphens",
                            "Convert — to -- as you type.",
                            "Ellipsis → three periods",
                            "Convert … to ... as you type.",
                        )
                    };
                checkbox(
                    ui,
                    controls,
                    &mut preferences.convert_dashes,
                    "Convert dashes",
                    dash_title,
                    dash_description,
                    palette,
                );
                checkbox(
                    ui,
                    controls,
                    &mut preferences.convert_ellipses,
                    "Convert ellipses",
                    ellipsis_title,
                    ellipsis_description,
                    palette,
                );
            }

            section_header(ui, "Automatic pairs", None, palette, accent);
            checkbox(
                ui,
                controls,
                &mut preferences.auto_pair_parentheses,
                "Automatically pair parentheses",
                "Parentheses",
                "Insert a closing parenthesis when you type (.",
                palette,
            );
            checkbox(
                ui,
                controls,
                &mut preferences.auto_pair_brackets,
                "Automatically pair brackets",
                "Brackets",
                "Insert a closing bracket when you type [.",
                palette,
            );
            checkbox(
                ui,
                controls,
                &mut preferences.auto_pair_quotes,
                "Automatically pair quotes",
                "Quotation marks",
                "Insert a matching closing quotation mark.",
                palette,
            );
        }
        PreferencesSection::Replacements => {
            replacements(ui, preferences, controls, palette, accent)
        }
        PreferencesSection::Proofreading => {
            section_header(ui, "Checks", None, palette, accent);
            checkbox(
                ui,
                controls,
                &mut preferences.spell_checking,
                "Spell Checking",
                "Spelling",
                "Include possible spelling mistakes in proofreading.",
                palette,
            );
            checkbox(
                ui,
                controls,
                &mut preferences.grammar_checking,
                "Grammar Checking",
                "Grammar",
                "Include common grammar issues in proofreading.",
                palette,
            );

            section_header(ui, "Proofreading Timer", None, palette, accent);
            for (timer, label, description) in [
                (
                    ProofreadingTimer::Immediately,
                    "Immediately",
                    "Show marks as soon as they are found.",
                ),
                (
                    ProofreadingTimer::AfterPause,
                    "After a typing pause",
                    "Show marks after one second without typing.",
                ),
                (
                    ProofreadingTimer::ManualReview,
                    "Only during manual review",
                    "Hide inline marks; use Spelling & Grammar to review suggestions.",
                ),
            ] {
                let response = ui.radio_value(&mut preferences.proofreading_timer, timer, label);
                controls.insert(
                    format!("Preferences Proofreading Timer {label}"),
                    response.rect,
                );
                ui.label(RichText::new(description).size(10.5).color(palette.muted));
                ui.add_space(3.0);
            }

            section_header(ui, "Rule groups", None, palette, accent);
            checkbox(
                ui,
                controls,
                &mut preferences.proofread_punctuation,
                "Proofreading Punctuation rules",
                "Punctuation & spacing",
                "Check punctuation, quotation, and spacing mechanics.",
                palette,
            );
            checkbox(
                ui,
                controls,
                &mut preferences.proofread_formatting,
                "Proofreading Formatting rules",
                "Capitalization & screenplay format",
                "Check sentence capitalization and screenplay element formatting.",
                palette,
            );
            checkbox(
                ui,
                controls,
                &mut preferences.proofread_grammar,
                "Proofreading Grammar rules",
                "Grammar & agreement",
                "Check grammar, sentence structure, and agreement.",
                palette,
            );
            checkbox(
                ui,
                controls,
                &mut preferences.proofread_word_choice,
                "Proofreading Word choice rules",
                "Word choice & usage",
                "Check commonly confused words and usage patterns.",
                palette,
            );
            checkbox(
                ui,
                controls,
                &mut preferences.avoid_contractions_in_action,
                "Avoid contractions in Action blocks",
                "Avoid contractions in Action blocks",
                "Flag contractions such as can’t, didn’t, won’t, isn’t, and ain’t in Action text.",
                palette,
            );
            checkbox(
                ui,
                controls,
                &mut preferences.flag_repeated_words,
                "Proofreading Repeated words",
                "Flag repeated words",
                "Catch accidental repetition, such as “the the”.",
                palette,
            );

            section_header(ui, "Exceptions", None, palette, accent);
            checkbox(
                ui,
                controls,
                &mut preferences.ignore_uppercase_words,
                "Ignore uppercase words",
                "Ignore uppercase words",
                "Skip names, acronyms, and other words written in all caps.",
                palette,
            );
            checkbox(
                ui,
                controls,
                &mut preferences.ignore_words_with_numbers,
                "Ignore words with numbers",
                "Ignore words with numbers",
                "Skip alphanumeric words such as B12 or 3rd.",
                palette,
            );
            word_list(
                ui,
                controls,
                "Personal dictionary",
                "Add names and project terms for spellcheck; matching entries skip built-in typo and apostrophe fixes.",
                word_input,
                &mut preferences.personal_dictionary,
                "personal",
                palette,
                accent,
            );
            word_list(
                ui,
                controls,
                "Ignored words",
                "Skip these words in spellcheck for this document.",
                ignore_input,
                &mut preferences.ignored_words,
                "ignored",
                palette,
                accent,
            );

            section_header(ui, "Before printing", None, palette, accent);
            checkbox(
                ui,
                controls,
                &mut preferences.scan_format_errors_before_printing,
                "Scan for format errors before printing",
                "Scan before printing",
                "Look for suspicious screenplay formatting such as “ .”, “INT ”, and “EXT ” before PDF export.",
                palette,
            );
        }
        PreferencesSection::Novel | PreferencesSection::Academic => {
            let academic = section == PreferencesSection::Academic;
            let (font_choice, weights) = if academic {
                (
                    &mut preferences.academic_font,
                    &mut preferences.academic_font_weights,
                )
            } else {
                (
                    &mut preferences.novel_font,
                    &mut preferences.novel_font_weights,
                )
            };
            section_header(
                ui,
                if academic {
                    "Academic Writing Display Font"
                } else {
                    "Novel Display Font"
                },
                None,
                palette,
                accent,
            );
            let response = egui::ComboBox::from_id_salt(if academic {
                "academic-font-family"
            } else {
                "novel-font-family"
            })
            .width(220.0)
            .selected_text(font_choice.family_name())
            .show_ui(ui, |ui| {
                for option_font in [
                    NovelFont::ScrupulousNovel,
                    NovelFont::ScrupulousNovelSans,
                    NovelFont::ScrupulousAcademic,
                ] {
                    let option =
                        ui.selectable_value(font_choice, option_font, option_font.family_name());
                    controls.insert(
                        format!(
                            "Preferences {} Font {}",
                            if academic { "Academic" } else { "Novel" },
                            option_font.family_name()
                        ),
                        option.rect,
                    );
                }
            })
            .response;
            controls.insert(
                if academic {
                    "Preferences Academic Display Font".into()
                } else {
                    "Preferences Novel Display Font".into()
                },
                response.rect,
            );
            font_weight_controls(ui, weights, controls, palette, accent);
        }
        PreferencesSection::Screenplay => {
            ui.horizontal_wrapped(|ui| {
                ui.label("Autocompletion");
                for (mode, label, description) in [
                    (
                        ScreenplayCompletionMode::Contextual,
                        "Contextual sentences",
                        "Suggest phrases for the current screenplay element.",
                    ),
                    (
                        ScreenplayCompletionMode::Words,
                        "Words (3+ letters)",
                        "Suggest individual words from dictionaries and the script.",
                    ),
                    (
                        ScreenplayCompletionMode::Both,
                        "Both",
                        "Show element-specific suggestions first, followed by word suggestions.",
                    ),
                ] {
                    let response = ui
                        .radio_value(&mut preferences.screenplay_completion_mode, mode, label)
                        .on_hover_text(description);
                    controls.insert(
                        format!("Preferences Screenplay Completion {label}"),
                        response.rect,
                    );
                }
            });
            if document_kind.is_screenplay() {
                section_header(
                    ui,
                    "Editor Font for Screenwriting Mode",
                    None,
                    palette,
                    accent,
                );
                let response = egui::ComboBox::from_id_salt("screenplay-font-family")
                    .width(250.0)
                    .selected_text(preferences.screenplay_font.family_name())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut preferences.screenplay_font,
                            ScreenplayFont::ScrupulousScreenplay,
                            ScreenplayFont::ScrupulousScreenplay.family_name(),
                        );
                        ui.selectable_value(
                            &mut preferences.screenplay_font,
                            ScreenplayFont::ScrupulousScreenplaySans,
                            ScreenplayFont::ScrupulousScreenplaySans.family_name(),
                        );
                    })
                    .response;
                controls.insert(
                    "Preferences Editor Font for Screenwriting Mode".into(),
                    response.rect,
                );
                font_weight_controls(
                    ui,
                    &mut preferences.screenplay_font_weights,
                    controls,
                    palette,
                    accent,
                );
            }
            section_header(ui, "Automatic formatting", None, palette, accent);
            checkbox(
                ui,
                controls,
                &mut preferences.auto_format_transitions,
                "Automatically format transitions (CUT TO:, FADE OUT.)",
                "Transitions",
                "Recognize transitions such as CUT TO: and FADE OUT.",
                palette,
            );
            checkbox(
                ui,
                controls,
                &mut preferences.auto_format_shot_headings,
                "Auto-format shot headings",
                "Shot headings",
                "Recognize shot headings as you type.",
                palette,
            );
            checkbox(
                ui,
                controls,
                &mut preferences.auto_format_character_cues,
                "Auto-format character cues on Enter",
                "Character cues",
                "Format character names when you press Enter.",
                palette,
            );

            section_header(ui, "Dialogue", None, palette, accent);
            checkbox(
                ui,
                controls,
                &mut preferences.alternative_dialogue,
                "Alternative Dialogue",
                "Alternative Dialogue",
                "Show controls to add, switch between, and remove alternate takes.",
                palette,
            );
            checkbox(
                ui,
                controls,
                &mut preferences.automatic_character_continued,
                "Automatic (CONT’D)s across action in the same scene",
                "Automatic (CONT’D)",
                "Mark dialogue continued across action in the same scene.",
                palette,
            );
        }
        PreferencesSection::SceneHeadings => {
            section_header(ui, "Automatic formatting", None, palette, accent);
            checkbox(
                ui,
                controls,
                &mut preferences.format_scene_headings,
                "Format scene headings as you type",
                "Recognize scene headings",
                "Format scene headings as you type them.",
                palette,
            );

            section_header(ui, "Appearance", None, palette, accent);
            checkbox(
                ui,
                controls,
                &mut preferences.bold_scene_headings,
                "Bold Scene Headings",
                "Bold headings",
                "Give scene headings a stronger visual weight.",
                palette,
            );
            checkbox(
                ui,
                controls,
                &mut preferences.underline_scene_headings,
                "Underline Scene Headings",
                "Underline headings",
                "Add an underline to each scene heading.",
                palette,
            );

            section_header(ui, "Space before headings", None, palette, accent);
            spacing_control(
                ui,
                controls,
                &mut preferences.scene_heading_spacing,
                "Scene heading spacing",
                true,
                palette,
                accent,
            );
        }
        PreferencesSection::Export => {
            section_header(ui, "Export settings", None, palette, accent);
            ui.horizontal(|ui| {
                ui.label("Default save format");
                let mut selected = preferences.default_save_format;
                let response = egui::ComboBox::from_id_salt("default-save-format")
                    .selected_text(selected.label())
                    .show_ui(ui, |ui| {
                        for format in [
                            DefaultSaveFormat::ScrupulousStudioProject,
                            DefaultSaveFormat::FinalDraft,
                            DefaultSaveFormat::OpenScreenplay,
                        ] {
                            ui.selectable_value(&mut selected, format, format.label());
                        }
                    });
                controls.insert(
                    "Preferences Default Save Format".into(),
                    response.response.rect,
                );
                if selected != preferences.default_save_format {
                    if selected.requires_compatibility_warning() {
                        *pending_default_save_format = Some(selected);
                    } else {
                        preferences.default_save_format = selected;
                    }
                }
            });
            ui.label(
                RichText::new("Scrupulous Project is the default. Choosing FDX or Open Screenwriting Format will show a feature preservation warning.")
                    .size(10.0)
                    .color(palette.muted),
            );
            ui.add_space(8.0);
            checkbox(
                ui,
                controls,
                &mut preferences.show_export_options_before_saving,
                "Show export options before saving",
                "Export Options",
                "Open format-specific settings before choosing where to save an export. PDF uses its detailed export controls.",
                palette,
            );
        }
    }
}

fn adaptive_import_confirmation(
    ctx: &egui::Context,
    controls: &mut ControlRects,
    palette: Palette,
    accent: Color32,
) -> Option<bool> {
    let mut choice = None;
    let width = (ctx.content_rect().width() - 80.0).clamp(220.0, 480.0);
    let modal = egui::Modal::new(egui::Id::unique("adaptive-import-confirmation"))
        .frame(
            egui::Frame::popup(&ctx.style_of(ctx.theme()))
                .fill(palette.chrome)
                .stroke(Stroke::new(1.0, palette.line))
                .inner_margin(20)
                .corner_radius(0),
        )
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.set_max_width(width);
            settings_window::style(ui, palette, accent);
            ui.label(
                RichText::new("Enable scanning for unknown extensions?")
                    .size(16.0)
                    .strong(),
            );
            ui.add_space(10.0);
            ui.label("Scrupulous will inspect file contents to recognize supported document formats and scan images, even when extensions are missing or misleading. Image pages inside ZIP archives are detected by their contents, even when their filenames have no extension. Every page of multipage TIFF scans is imported. Some files may not be detected correctly, and mixed-format files may import only the elements Scrupulous can recognize.");
            ui.add_space(16.0);
            ui.horizontal_wrapped(|ui| {
                let cancel = ui.button("Cancel");
                controls.insert("Preferences Adaptive Import Cancel".into(), cancel.rect);
                if cancel.clicked() {
                    choice = Some(false);
                }
                let accept = ui.button("Accept and Enable");
                controls.insert("Preferences Adaptive Import Accept".into(), accept.rect);
                if accept.clicked() {
                    choice = Some(true);
                }
            });
        });
    controls.insert(
        "Preferences Adaptive Import Confirmation".into(),
        modal.response.rect,
    );
    choice.or_else(|| modal.should_close().then_some(false))
}

fn word_list(
    ui: &mut egui::Ui,
    controls: &mut ControlRects,
    label: &str,
    description: &str,
    input: &mut String,
    words: &mut Vec<String>,
    id: &str,
    palette: Palette,
    accent: Color32,
) {
    ui.add_space(4.0);
    section_header(
        ui,
        label,
        Some(&format!("{} / 500", words.len())),
        palette,
        accent,
    );
    ui.label(RichText::new(description).size(10.0).color(palette.muted));
    ui.horizontal(|ui| {
        let field = ui.add_sized(
            [(ui.available_width() - 72.0).max(80.0), 28.0],
            egui::TextEdit::singleline(input)
                .id(egui::Id::unique(("proofreading-word-input", id)))
                .hint_text("Add a word")
                .desired_width(f32::INFINITY),
        );
        controls.insert(format!("Preferences {id} word input"), field.rect);
        let valid = scrupulous_suggest::custom_word(input).is_some();
        let add = ui.add_enabled(
            valid && words.len() < 500,
            egui::Button::new(RichText::new("Add").color(accent)).corner_radius(0),
        );
        controls.insert(format!("Preferences Add {id} word"), add.rect);
        if add.clicked() {
            let word = input.trim().to_string();
            if !words.iter().any(|existing| same_word(existing, &word)) {
                words.push(word);
                words.sort_by_key(|entry| entry.to_lowercase());
            }
            input.clear();
        }
    });

    let mut remove = None;
    ui.horizontal_wrapped(|ui| {
        for (index, word) in words.iter().enumerate() {
            let response = ui.button(format!("{word}  ×"));
            controls.insert(
                format!("Preferences Remove {id} word {index}"),
                response.rect,
            );
            if response.clicked() {
                remove = Some(index);
            }
        }
    });
    if let Some(index) = remove {
        words.remove(index);
    }
}

fn same_word(left: &str, right: &str) -> bool {
    left.to_lowercase() == right.to_lowercase()
}

fn replacements(
    ui: &mut egui::Ui,
    preferences: &mut WriterPreferences,
    controls: &mut ControlRects,
    palette: Palette,
    accent: Color32,
) {
    if !preferences.autocorrect {
        egui::Frame::NONE
            .fill(palette.lane)
            .stroke(Stroke::new(1.0, palette.line))
            .inner_margin(10)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("Enable Autocorrect in Typing to use your replacements.")
                        .size(11.0)
                        .color(palette.muted),
                );
            });
        ui.add_space(6.0);
    }
    let count = preferences.autocorrect_replacements.len();
    section_header(
        ui,
        "Your shortcuts",
        Some(&format!("{count} / 40")),
        palette,
        accent,
    );
    let response = ui.add_enabled(
        count < 40,
        egui::Button::new(RichText::new("+ Add replacement").color(accent)).corner_radius(0),
    );
    controls.insert("Preferences Add replacement".into(), response.rect);
    if response.clicked() {
        preferences
            .autocorrect_replacements
            .push(Default::default());
    }
    ui.add_space(8.0);
    if preferences.autocorrect_replacements.is_empty() {
        egui::Frame::NONE
            .fill(palette.lane)
            .stroke(Stroke::new(1.0, palette.line))
            .inner_margin(20)
            .show(ui, |ui| {
                ui.set_width((ui.available_width()).max(100.0));
                ui.vertical_centered(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                    draw_section_icon(
                        ui.painter(),
                        rect.shrink(4.0),
                        PreferencesSection::Replacements,
                        accent,
                        palette.lane,
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("No replacements yet")
                            .size(12.0)
                            .strong()
                            .color(palette.ink),
                    );
                    ui.label(
                        RichText::new("Add a shortcut and the word or phrase it expands into.")
                            .size(11.0)
                            .color(palette.muted),
                    );
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("omw  expands to  on my way")
                            .size(11.0)
                            .color(accent),
                    );
                });
            });
        return;
    }
    let mut remove = None;
    for (index, replacement) in preferences.autocorrect_replacements.iter_mut().enumerate() {
        ui.push_id(index, |ui| {
            egui::Frame::NONE
                .fill(palette.lane)
                .stroke(Stroke::new(1.0, palette.line))
                .inner_margin(10)
                .show(ui, |ui| {
                    let stacked = ui.available_width() < 400.0;
                    let field_width = if stacked {
                        ui.available_width()
                    } else {
                        (ui.available_width() - 56.0) / 2.0
                    };
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(field_width);
                            ui.label(RichText::new("SHORTCUT").size(9.0).color(palette.muted));
                            let response = ui.add_sized(
                                [field_width, 28.0],
                                egui::TextEdit::singleline(&mut replacement.shortcut)
                                    .hint_text("e.g. omw")
                                    .char_limit(64),
                            );
                            controls.insert(format!("Preferences Shortcut {index}"), response.rect);
                        });
                        if !stacked {
                            ui.vertical(|ui| {
                                ui.set_width(field_width);
                                ui.label(
                                    RichText::new("EXPANDS TO").size(9.0).color(palette.muted),
                                );
                                let response = ui.add_sized(
                                    [field_width, 28.0],
                                    egui::TextEdit::singleline(&mut replacement.replacement)
                                        .hint_text("e.g. on my way")
                                        .char_limit(128),
                                );
                                controls.insert(
                                    format!("Preferences Replacement {index}"),
                                    response.rect,
                                );
                            });
                            let response = ui
                                .add_sized(
                                    [24.0, 28.0],
                                    egui::Button::new(
                                        RichText::new("×").color(Color32::TRANSPARENT),
                                    )
                                    .corner_radius(0),
                                )
                                .on_hover_text("Remove replacement");
                            icons::draw(
                                ui.painter(),
                                Rect::from_center_size(response.rect.center(), Vec2::splat(12.0)),
                                Icon::Close,
                                ui.style().interact(&response).fg_stroke.color,
                                palette.chrome,
                            );
                            controls.insert(
                                format!("Preferences Remove replacement {index}"),
                                response.rect,
                            );
                            if response.clicked() {
                                remove = Some(index);
                            }
                        }
                    });
                    if stacked {
                        ui.label(RichText::new("EXPANDS TO").size(9.0).color(palette.muted));
                        let response = ui.add_sized(
                            [field_width, 28.0],
                            egui::TextEdit::singleline(&mut replacement.replacement)
                                .hint_text("e.g. on my way")
                                .char_limit(128),
                        );
                        controls.insert(format!("Preferences Replacement {index}"), response.rect);
                        let response = ui.small_button("Remove");
                        controls.insert(
                            format!("Preferences Remove replacement {index}"),
                            response.rect,
                        );
                        if response.clicked() {
                            remove = Some(index);
                        }
                    }
                });
        });
        ui.add_space(4.0);
    }
    if let Some(index) = remove {
        preferences.autocorrect_replacements.remove(index);
    }
}
