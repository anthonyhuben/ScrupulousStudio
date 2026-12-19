//! Editable SmartType lists and options, committed together through the command engine.
use crate::{
    icons::Icon,
    inspector::section_header,
    settings_window::{self as settings, SettingsWindow},
    *,
};
use egui::{Pos2, Rect, Stroke, UiBuilder};
use scrupulous_studio_doc::{
    ScreenplayCompletionMode, SmartCategory as Category, SmartOrder, SmartTypes,
};
use std::sync::Arc;

pub(crate) const COMPLETION_VISIBLE_ROWS: usize = 6;
const COMPLETION_ROW_HEIGHT: f32 = 20.0;
const COMPLETION_LIST_HEIGHT: f32 = COMPLETION_ROW_HEIGHT * COMPLETION_VISIBLE_ROWS as f32;

pub(crate) fn scene_heading_accepts_enter(text: &str, settings: &SmartTypes) -> bool {
    !text.trim().is_empty() && !text.contains(settings.time_separator.trim())
}

fn current_word_prefix(text: &str) -> (&str, usize) {
    let prefix = text
        .rsplit_once(|ch: char| !ch.is_alphabetic())
        .map_or(text, |(_, suffix)| suffix);
    (prefix, text.len() - prefix.len())
}

/// End of the sentence containing the caret, including closing punctuation.
pub(crate) fn completion_sentence_end(text: &str, caret: usize) -> usize {
    let caret = caret.min(text.len());
    if caret > 0 && (caret == text.len() || text[caret..].starts_with(char::is_whitespace)) {
        let before = text[..caret].trim_end_matches(['"', '\'', '”', '’', ')', ']']);
        if before.ends_with(['.', '?', '!', '…', '。', '！', '？']) {
            return caret;
        }
    }
    for (offset, ch) in text[caret..].char_indices() {
        let end = caret + offset + ch.len_utf8();
        if ch == '\n' {
            return caret + offset;
        }
        if matches!(ch, '.' | '?' | '!' | '…' | '。' | '！' | '？') {
            let closing = text[end..]
                .chars()
                .take_while(|c| matches!(c, '"' | '\'' | '”' | '’' | ')' | ']'))
                .map(char::len_utf8)
                .sum::<usize>();
            let end = end + closing;
            if end == text.len() || text[end..].starts_with(char::is_whitespace) {
                return end;
            }
        }
    }
    text.len()
}

pub(crate) fn completion_is_sentence(cache: &Option<CompletionCache>, index: usize) -> bool {
    cache
        .as_ref()
        .is_some_and(|cache| index < cache.element_count)
}

pub(crate) struct CompletionCache {
    document: Id,
    generation: u64,
    paragraph: Id,
    kind: Element,
    proof_dictionary_generation: u64,
    smart_type_matching: bool,
    word_completion_suggestions: bool,
    completion_mode: ScreenplayCompletionMode,
    completion_options: scrupulous_suggest::CompletionOptions,
    text: String,
    suggestions: Arc<Vec<String>>,
    has_exact_match: bool,
    history: scrupulous_studio_engine::smart_types::WritingHistory,
    element_count: usize,
}

pub(crate) struct SmartTypesEditor {
    pub settings: SmartTypes,
    pub category: Category,
    pub tab: usize,
    pub selected: Option<usize>,
    pub value: String,
    filter: String,
    error: Option<String>,
}
impl SmartTypesEditor {
    fn refresh(&mut self) {
        let list = self.settings.list(self.category);
        self.selected = if list.is_empty() {
            None
        } else {
            Some(self.selected.unwrap_or(0).min(list.len() - 1))
        };
        self.value = self
            .selected
            .and_then(|index| list.get(index))
            .cloned()
            .unwrap_or_default();
    }
    fn add_pending(&mut self) {
        if self.selected.is_none() && !self.value.trim().is_empty() {
            let value = self.value.trim().to_uppercase();
            if !self
                .settings
                .list(self.category)
                .iter()
                .any(|item| item.eq_ignore_ascii_case(&value))
            {
                let list = self.settings.list_mut(self.category);
                list.push(value);
                self.selected = Some(list.len() - 1);
                self.refresh();
            } else {
                self.error = Some("That item already exists".into());
            }
        }
    }
}
impl ScriptApp {
    pub(crate) fn completion_suggestions(&mut self, id: Id, text: &str) -> Arc<Vec<String>> {
        let doc = &self.session.document;
        let Some(at) = doc.index(id) else {
            return Arc::new(Vec::new());
        };
        let element = doc.paragraphs[at].kind;
        let smart_types = &doc.smart_types;
        let smart_type_matching = match element {
            Element::Character => smart_types.character_matching,
            Element::SceneHeading => smart_types.scene_matching,
            Element::Transition => smart_types.transition_matching,
            _ => true,
        };
        let proof_dictionary_generation = scrupulous_suggest::dictionary_generation();
        let preferences = &doc.writer_preferences;
        let word_completion_suggestions = preferences.word_completion_suggestions;
        let completion_mode = if self.session.document.kind.is_screenplay() {
            preferences.screenplay_completion_mode
        } else {
            ScreenplayCompletionMode::Words
        };
        let contextual = completion_mode != ScreenplayCompletionMode::Words;
        let completion_options = scrupulous_suggest::CompletionOptions {
            names: preferences.completion_names,
            places: preferences.completion_places,
            acronyms: preferences.completion_acronyms,
            modern_language: preferences.modern_language,
            uncensored: preferences.uncensored_words,
            wiktionary_words: preferences.wiktionary_words,
        };
        if let Some(cache) = &self.completion_cache
            && cache.document == self.active_document
            && cache.generation == self.session.generation
            && cache.paragraph == id
            && cache.kind == element
            && cache.proof_dictionary_generation == proof_dictionary_generation
            && cache.smart_type_matching == smart_type_matching
            && cache.word_completion_suggestions == word_completion_suggestions
            && cache.completion_mode == completion_mode
            && cache.completion_options == completion_options
            && cache.text == text
        {
            return Arc::clone(&cache.suggestions);
        }
        self.completion_selection = 0;
        self.completion_selection_by_keyboard = false;
        self.completion_scroll_target = None;
        self.completion_dismissed = false;
        let prose = matches!(element, Element::Action | Element::Dialogue);
        let (word_prefix, word_start) = current_word_prefix(text);
        let words_enabled = prose
            && word_completion_suggestions
            && completion_mode != ScreenplayCompletionMode::Contextual
            && word_prefix.chars().take(3).count() == 3;
        let previous = self.completion_cache.take();
        if words_enabled {
            let previous_paragraph = previous.as_ref().and_then(|cache| {
                (cache.document == self.active_document).then_some((
                    cache.generation,
                    cache.paragraph,
                    cache.kind,
                    cache.text.as_str(),
                ))
            });
            self.completion_word_index.update(
                self.active_document,
                self.session.generation,
                self.session.last_text_edit,
                doc,
                previous_paragraph,
            );
        }

        // Reuse the indexed prefix while typing in the live paragraph. Undo,
        // edits earlier in the script, and document changes invalidate it.
        let mut history = previous
            .filter(|cache| {
                cache.document == self.active_document
                    && (cache.generation == self.session.generation
                        || (cache.generation.checked_add(1) == Some(self.session.generation)
                            && self.session.last_text_edit
                                == Some((self.session.generation, cache.paragraph))
                            && doc
                                .paragraphs
                                .get(cache.history.indexed_len())
                                .is_some_and(|p| p.id == cache.paragraph)))
            })
            .map(|cache| cache.history)
            .unwrap_or_default();

        let has_fragment = words_enabled
            || scrupulous_switcher::text::completion_fragment(element, text)
                .chars()
                .filter(|c| c.is_alphabetic())
                .take(3)
                .count()
                == 3;
        let use_history = doc.kind.is_screenplay()
            && word_completion_suggestions
            && smart_type_matching
            && has_fragment
            && (contextual || words_enabled)
            && matches!(
                element,
                Element::Action
                    | Element::Dialogue
                    | Element::Parenthetical
                    | Element::Shot
                    | Element::Transition
            );
        let mut patterns = Vec::new();
        let mut suggestions = Vec::new();
        if !prose && smart_type_matching && (!contextual || word_completion_suggestions) {
            suggestions = scrupulous_studio_engine::smart_types::completions(doc, id, text);
        }
        if use_history {
            history.advance(&doc.paragraphs[..at]);
            if contextual {
                suggestions.extend(history.sentences(doc, element, text));
            }
        }
        if word_completion_suggestions
            && smart_type_matching
            && (contextual || (words_enabled && doc.kind.is_screenplay() && word_start > 0))
        {
            let terms = if use_history {
                history.scene_terms(doc, element, text)
            } else {
                Default::default()
            };
            patterns = scrupulous_switcher::text::ranked_completions(element, text, &|ending| {
                ending
                    .split(|ch: char| !ch.is_alphabetic())
                    .filter_map(|word| terms.get(word))
                    .copied()
                    .max()
                    .unwrap_or(0)
            });
            if contextual {
                suggestions.extend(patterns.iter().cloned());
            }
        }
        let mut seen = std::collections::HashSet::new();
        suggestions.retain(|value| seen.insert(scrupulous_switcher::text::completion_key(value)));
        suggestions.truncate(12);
        let element_count = suggestions.len();
        let mut has_exact_match = false;
        if words_enabled {
            let prefix = word_prefix.to_lowercase();
            let before = &text[..word_start];
            let mut words = Vec::new();
            if doc.kind.is_screenplay() {
                words = history.words(doc, element, before, &prefix);
            }
            words.extend(
                preferences
                    .personal_dictionary
                    .iter()
                    .map(|word| word.to_lowercase()),
            );
            // Reuse the next word in matching patterns even in word-only mode.
            for pattern in &patterns {
                if let Some(rest) = pattern.get(word_start..) {
                    let word = rest
                        .split(|c: char| !c.is_alphabetic())
                        .next()
                        .unwrap_or("");
                    words.push(word.to_lowercase());
                }
            }
            words.extend(self.completion_word_index.repeated_words(element, &prefix));
            let start = doc.script_dictionary.partition_point(|word| word < &prefix);
            words.extend(
                doc.script_dictionary[start..]
                    .iter()
                    .take_while(|word| word.starts_with(&prefix))
                    .cloned(),
            );
            if doc.kind.is_screenplay() {
                let preceding = scrupulous_switcher::text::completion_fragment(element, before)
                    .split_whitespace()
                    .next_back()
                    .unwrap_or("")
                    .to_lowercase();
                words.extend(scrupulous_switcher::text::pattern_words(
                    element, &preceding, &prefix,
                ));
            }
            let mut dictionary =
                scrupulous_suggest::completion_words_with_options(&prefix, 48, completion_options);
            dictionary.sort_by_cached_key(|word| word.chars().count());
            words.extend(dictionary);
            for word in words {
                if suggestions.len() >= element_count + 12 {
                    if has_exact_match || element_count > 0 {
                        break;
                    }
                    if word != prefix {
                        continue;
                    }
                }
                if !word.starts_with(&prefix)
                    || self.completion_word_index.is_character_name(&word)
                    || !completion_options.allows(&word)
                {
                    continue;
                }
                if word == prefix {
                    has_exact_match = element_count == 0;
                    continue;
                }
                let value = format!(
                    "{before}{}",
                    scrupulous_suggest::format_completion_word(&word)
                );
                if seen.insert(scrupulous_switcher::text::completion_key(&value)) {
                    suggestions.push(value);
                }
            }
        }
        let suggestions = Arc::new(suggestions);
        self.completion_cache = Some(CompletionCache {
            document: self.active_document,
            generation: self.session.generation,
            paragraph: id,
            kind: element,
            proof_dictionary_generation,
            smart_type_matching,
            word_completion_suggestions,
            completion_mode,
            completion_options,
            text: text.to_owned(),
            suggestions: Arc::clone(&suggestions),
            has_exact_match,
            history,
            element_count,
        });
        suggestions
    }

    pub(crate) fn keyboard_completion(
        &mut self,
        id: Id,
        text: &str,
        enter: bool,
    ) -> Option<String> {
        let suggestions = self.completion_suggestions(id, text);
        // The popup can hide the exact match and highlight a longer suggestion.
        // Let Enter split the block when that selection is automatic.
        if enter
            && self.completion_selection == 0
            && !self.completion_selection_by_keyboard
            && self
                .completion_cache
                .as_ref()
                .is_some_and(|cache| cache.has_exact_match)
        {
            return None;
        }
        suggestions.get(self.completion_selection).cloned()
    }

    pub(crate) fn completion_ui(
        &mut self,
        ui: &egui::Ui,
        id: Id,
        rect: Rect,
        text: &str,
        focused: bool,
        cursor: Option<Rect>,
    ) -> Option<String> {
        if focused {
            if self.completion_active != Some(id) {
                self.completion_selection = 0;
                self.completion_selection_by_keyboard = false;
                self.completion_scroll_target = None;
                self.completion_dismissed = false;
            }
            self.completion_active = Some(id);
            self.completion_source_rect = Some(rect);
        }
        if self.completion_active != Some(id)
            || self.elements_editor.is_some()
            || self.smart_types_editor.is_some()
            || self.names_database.is_some()
            || self.dictionary.is_some()
            || self.appearance_map.is_some()
            || self.rename_character.is_some()
            || self.typewriter_settings_open
            || self.element_picker_active.is_some()
        {
            return None;
        }
        let dictionary_matches = self.completion_suggestions(id, text);
        if self.completion_dismissed {
            self.completion_rect = None;
            self.completion_scroll_target = None;
            return None;
        }
        if !self.session.document.smart_types.show_window && dictionary_matches.is_empty() {
            self.completion_rect = None;
            self.completion_selection = 0;
            self.completion_selection_by_keyboard = false;
            self.completion_scroll_target = None;
            return None;
        }
        let suggestions = dictionary_matches;
        let kind = self.session.document.paragraph(id).map(|p| p.kind);
        if suggestions.is_empty()
            || text.trim().is_empty()
                && !matches!(kind, Some(Element::Character | Element::SceneHeading))
        {
            self.completion_rect = None;
            self.completion_selection = 0;
            self.completion_selection_by_keyboard = false;
            self.completion_scroll_target = None;
            return None;
        }
        let element_count = self
            .completion_cache
            .as_ref()
            .map_or(0, |cache| cache.element_count);
        let sentence_start = match kind {
            Some(kind @ (Element::Action | Element::Dialogue)) => {
                text.len() - scrupulous_switcher::text::completion_fragment(kind, text).len()
            }
            _ => 0,
        };
        let word_start = current_word_prefix(text).1;
        let p = self.palette();
        let auto_position = self.session.document.smart_types.auto_position;
        let window_color = color(self.session.document.smart_types.color);
        let font = document_display_font(
            &self.session.document,
            12.0,
            &scrupulous_studio_doc::TextStyle::default(),
        );
        self.completion_selection = self.completion_selection.min(suggestions.len() - 1);
        if let Some(caret) = cursor {
            let candidate = &suggestions[self.completion_selection];
            let typed = text.to_lowercase();
            if candidate.to_lowercase().starts_with(&typed) {
                let suffix: String = candidate.chars().skip(text.chars().count()).collect();
                if !suffix.is_empty() {
                    ui.painter().text(
                        caret.left_center(),
                        egui::Align2::LEFT_CENTER,
                        suffix,
                        font.clone(),
                        p.paper_muted.gamma_multiply(0.8),
                    );
                }
            }
        }
        let scroll_target = self.completion_scroll_target.take();
        let pos = if auto_position {
            rect.left_bottom() + Vec2::new(0.0, 3.0)
        } else {
            egui::pos2(ui.ctx().content_rect().right() - 335.0, 176.0)
        };
        let mut chosen = None;
        let result = egui::Area::new(egui::Id::unique(("smart-completion", id)))
            .order(egui::Order::Tooltip)
            .fixed_pos(pos)
            .constrain(true)
            .show(ui.ctx(), |ui| {
                Frame::NONE
                    .fill(p.paper)
                    .stroke(Stroke::new(1.5, window_color))
                    .corner_radius(0)
                    .inner_margin(6)
                    .show(ui, |ui| {
                        ui.set_min_width(290.0);
                        ui.set_max_width(320.0);
                        let (header, _) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 16.0),
                            egui::Sense::hover(),
                        );
                        let painter = ui.painter();
                        let title = painter.layout_no_wrap(
                            "SmartType".into(),
                            FontId::proportional(10.0),
                            p.paper_muted,
                        );
                        painter.galley(
                            Pos2::new(header.left(), header.center().y - title.size().y * 0.5),
                            title.clone(),
                            p.paper_muted,
                        );
                        let mut key_x = header.left() + title.size().x + 8.0;
                        let keys: &[&str] = match kind {
                            Some(Element::SceneHeading)
                                if cursor.is_some()
                                    && scene_heading_accepts_enter(
                                        text,
                                        &self.session.document.smart_types,
                                    ) =>
                            {
                                &["↑", "↓", "PgUp", "PgDn", "Tab", "Enter", "Esc"]
                            }
                            Some(Element::SceneHeading) => {
                                &["↑", "↓", "PgUp", "PgDn", "Tab", "Esc"]
                            }
                            _ => &["↑", "↓", "PgUp", "PgDn", "Tab", "Enter", "End", "Esc"],
                        };
                        for key in keys {
                            key_x += crate::chrome::paint_keycap(
                                painter,
                                key_x,
                                header.center().y,
                                key,
                                p,
                            ) + 4.0;
                        }
                        let mut list = egui::ScrollArea::vertical()
                            .id_salt(("smart-completion-list", id))
                            .max_height(COMPLETION_LIST_HEIGHT)
                            .auto_shrink([false, true]);
                        if let Some(index) = scroll_target {
                            let max_offset = (suggestions.len() as f32 * COMPLETION_ROW_HEIGHT
                                - COMPLETION_LIST_HEIGHT)
                                .max(0.0);
                            let offset = ((index as f32 + 0.5) * COMPLETION_ROW_HEIGHT
                                - COMPLETION_LIST_HEIGHT * 0.5)
                                .clamp(0.0, max_offset);
                            list = list.vertical_scroll_offset(offset);
                        }
                        list.show_rows(ui, COMPLETION_ROW_HEIGHT, suggestions.len(), |ui, rows| {
                            for index in rows {
                                let value = &suggestions[index];
                                let display_start = if index < element_count {
                                    sentence_start
                                } else {
                                    word_start
                                };
                                let (row, response) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), COMPLETION_ROW_HEIGHT),
                                    egui::Sense::click(),
                                );
                                if response.hovered() && !self.completion_selection_by_keyboard {
                                    self.completion_selection = index;
                                    self.completion_selection_by_keyboard = false;
                                    self.completion_scroll_target = None;
                                }
                                let selected = index == self.completion_selection;
                                if selected || response.hovered() {
                                    ui.painter().rect_filled(
                                        row,
                                        2.0,
                                        if selected {
                                            p.paper_selection()
                                        } else {
                                            p.paper_selection().gamma_multiply(0.4)
                                        },
                                    );
                                }
                                if selected {
                                    ui.painter().rect_stroke(
                                        row,
                                        2.0,
                                        Stroke::new(1.0, p.paper_ink.gamma_multiply(0.24)),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                let display = value.get(display_start..).unwrap_or(value);
                                let display = if index < element_count {
                                    &display[..completion_sentence_end(display, 0)]
                                } else {
                                    display
                                };
                                ui.painter().text(
                                    row.left_center() + Vec2::new(5.0, 0.0),
                                    egui::Align2::LEFT_CENTER,
                                    display,
                                    font.clone(),
                                    p.paper_ink,
                                );
                                if response.clicked() {
                                    self.completion_selection = index;
                                    chosen = Some(value.clone());
                                }
                            }
                        });
                    });
            });
        self.completion_rect = Some(result.response.rect);
        chosen
    }
    pub fn open_smart_types_editor(&mut self) {
        self.elements_editor = None;
        let mut editor = SmartTypesEditor {
            settings: self.session.document.smart_types.clone(),
            category: Category::Characters,
            tab: 0,
            selected: None,
            value: String::new(),
            filter: String::new(),
            error: None,
        };
        editor.refresh();
        self.smart_types_editor = Some(editor);
    }
    pub fn smart_types_preview_tab(&mut self, options: bool) {
        self.open_smart_types_editor();
        if let Some(editor) = &mut self.smart_types_editor {
            editor.tab = usize::from(options);
            editor.category = Category::Transitions;
            editor.refresh();
        }
    }
    pub(crate) fn smart_types_window(&mut self, ctx: &egui::Context) {
        let Some(mut editor) = self.smart_types_editor.take() else {
            return;
        };
        let palette = self.palette();
        let accent = self.inspector_accent();
        let layout = SettingsWindow::new(ctx, 760.0, 420.0);
        let mut apply = false;
        let mut cancel = false;
        let modal = layout
            .modal(ctx, "smart-types-editor", palette)
            .show(ctx, |ui| {
                layout.begin(ui, palette, accent);
                cancel = settings::header(
                    ui,
                    "SmartType Settings",
                    "Smart Types Close",
                    &mut self.control_rects,
                    palette,
                );
                settings::tabs(
                    ui,
                    &[(Icon::OutlineList, "Lists"), (Icon::Inspector, "Options")],
                    &mut editor.tab,
                    "Smart Types",
                    &mut self.control_rects,
                    palette,
                    accent,
                );
                settings::context(
                    ui,
                    "SMARTTYPE",
                    if editor.tab == 0 {
                        "Completion lists"
                    } else {
                        "Completion options"
                    },
                    palette,
                    accent,
                );
                let body = layout.body(ui);
                self.control_rects
                    .insert("Smart Types Content".into(), body);
                ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(body));
                    settings::error(ui, editor.error.as_deref());
                    let content = ui.available_rect_before_wrap();
                    if editor.tab == 0 && layout.width >= 620.0 {
                        let sidebar = Rect::from_min_max(
                            content.min,
                            egui::pos2(content.left() + 166.0, content.bottom()),
                        );
                        ui.painter().rect_filled(sidebar, 0, palette.lane);
                        ui.painter().vline(
                            sidebar.right(),
                            sidebar.y_range(),
                            Stroke::new(1.0, palette.line),
                        );
                        ui.scope_builder(UiBuilder::new().max_rect(sidebar), |ui| {
                            settings::scroll(ui, "smart-type-categories", |ui| {
                                ui.label(
                                    RichText::new("LISTS")
                                        .size(10.0)
                                        .strong()
                                        .color(palette.muted),
                                );
                                ui.add_space(6.0);
                                let mut category = editor.category;
                                for item in Category::ALL {
                                    let response = settings::list_item(
                                        ui,
                                        item.label(),
                                        item == category,
                                        palette,
                                        accent,
                                    );
                                    self.control_rects.insert(
                                        format!("Smart Types Category {}", item.label()),
                                        response.rect,
                                    );
                                    if response.clicked() {
                                        category = item;
                                    }
                                }
                                change_category(&mut editor, category);
                            });
                        });
                        let detail = Rect::from_min_max(
                            egui::pos2(sidebar.right(), content.top()),
                            content.max,
                        );
                        ui.scope_builder(UiBuilder::new().max_rect(detail), |ui| {
                            settings::scroll(
                                ui,
                                ("smart-type-list-detail", editor.category.label()),
                                |ui| {
                                    smart_list(
                                        ui,
                                        &mut editor,
                                        &self.session.document,
                                        &mut self.control_rects,
                                        (detail.height() - 230.0).clamp(84.0, 200.0),
                                        palette,
                                        accent,
                                    );
                                },
                            );
                        });
                    } else {
                        settings::scroll(
                            ui,
                            ("smart-type-content", editor.tab, editor.category.label()),
                            |ui| {
                                if editor.tab == 0 {
                                    settings::field(ui, "List", palette, |ui| {
                                        let mut category = editor.category;
                                        let response =
                                            egui::ComboBox::from_id_salt("smart-list-category")
                                                .width(ui.available_width())
                                                .selected_text(category.label())
                                                .show_ui(ui, |ui| {
                                                    for item in Category::ALL {
                                                        ui.selectable_value(
                                                            &mut category,
                                                            item,
                                                            item.label(),
                                                        );
                                                    }
                                                })
                                                .response;
                                        self.control_rects
                                            .insert("Smart Types Category".into(), response.rect);
                                        change_category(&mut editor, category);
                                    });
                                    ui.add_space(8.0);
                                    smart_list(
                                        ui,
                                        &mut editor,
                                        &self.session.document,
                                        &mut self.control_rects,
                                        140.0,
                                        palette,
                                        accent,
                                    );
                                } else {
                                    smart_options(
                                        ui,
                                        &mut editor.settings,
                                        &mut self.control_rects,
                                        palette,
                                        accent,
                                    );
                                }
                            },
                        );
                    }
                });
                let actions =
                    settings::footer(ui, "Smart Types", &mut self.control_rects, palette, accent);
                cancel |= actions.0;
                apply = actions.1;
            });
        self.control_rects
            .insert("Smart Types Window".into(), modal.response.rect);
        cancel |= modal.should_close();
        if apply {
            editor.error = None;
            editor.add_pending();
            if editor.error.is_some() {
                self.smart_types_editor = Some(editor);
                return;
            }
            match self.session.execute(Command::SetSmartTypes {
                settings: editor.settings.clone(),
            }) {
                Ok(()) => {
                    self.status = "SmartType settings applied".into();
                    return;
                }
                Err(error) => editor.error = Some(error.to_string()),
            }
        }
        if !cancel {
            self.smart_types_editor = Some(editor);
        }
    }
}

fn change_category(editor: &mut SmartTypesEditor, category: Category) {
    if editor.category != category {
        editor.category = category;
        editor.selected = None;
        editor.filter.clear();
        editor.error = None;
        editor.refresh();
    }
}

#[allow(clippy::too_many_arguments)]
fn smart_list(
    ui: &mut egui::Ui,
    editor: &mut SmartTypesEditor,
    document: &scrupulous_studio_doc::Document,
    controls: &mut ControlRects,
    list_height: f32,
    palette: theme::Palette,
    accent: Color32,
) {
    let description = match editor.category {
        Category::Characters => "Character names offered while writing dialogue.",
        Category::Extensions => "Extensions such as (V.O.) and (O.S.) for character cues.",
        Category::SceneIntros => "Prefixes such as INT. and EXT. for scene headings.",
        Category::Locations => "Locations offered while writing scene headings.",
        Category::Times => "Times of day offered at the end of scene headings.",
        Category::Transitions => "Transitions such as CUT TO: and FADE OUT.",
    };
    settings::heading(ui, editor.category.label(), description, palette);
    let response = ui.add_sized(
        [ui.available_width(), 28.0],
        egui::TextEdit::singleline(&mut editor.filter)
            .hint_text("Filter list…")
            .char_limit(256),
    );
    controls.insert("Smart Types Filter".into(), response.rect);
    let filter = editor.filter.trim().to_lowercase();
    let visible: Vec<_> = editor
        .settings
        .list(editor.category)
        .iter()
        .enumerate()
        .filter_map(|(index, value)| {
            (filter.is_empty() || value.to_lowercase().contains(&filter)).then_some(index)
        })
        .collect();
    let total = editor.settings.list(editor.category).len();
    section_header(
        ui,
        "Entries",
        Some(&format!("{} / {total}", visible.len())),
        palette,
        accent,
    );
    let mut picked = None;
    egui::Frame::NONE
        .fill(palette.lane)
        .stroke(Stroke::new(1.0, palette.line))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            egui::ScrollArea::vertical()
                .id_salt(("smart-types-list", editor.category.label()))
                .max_height(list_height)
                .min_scrolled_height(list_height)
                .auto_shrink([false, false])
                .show_rows(ui, 28.0, visible.len(), |ui, range| {
                    for &index in &visible[range] {
                        let response = settings::list_item(
                            ui,
                            &editor.settings.list(editor.category)[index],
                            editor.selected == Some(index),
                            palette,
                            accent,
                        );
                        controls.insert(format!("Smart Item {index}"), response.rect);
                        if response.clicked() {
                            picked = Some(index);
                        }
                    }
                });
            if visible.is_empty() {
                // Overlay the empty state without changing the list viewport height.
                let rect = ui.min_rect();
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    if total == 0 {
                        "No entries yet"
                    } else {
                        "No matching entries"
                    },
                    FontId::proportional(11.0),
                    palette.muted,
                );
            }
        });
    if let Some(index) = picked {
        editor.selected = Some(index);
        editor.refresh();
        editor.error = None;
    }
    ui.add_space(8.0);
    settings::field(
        ui,
        if editor.selected.is_some() {
            "Selected item"
        } else {
            "New item"
        },
        palette,
        |ui| {
            let input = ui.add_sized(
                [ui.available_width(), 28.0],
                egui::TextEdit::singleline(&mut editor.value)
                    .id(egui::Id::unique("smart-type-item"))
                    .char_limit(256)
                    .hint_text("Enter a completion…"),
            );
            controls.insert("Smart Type Item".into(), input.rect);
            if input.changed() {
                editor.error = None;
                if let Some(index) = editor.selected
                    && let Some(value) = editor.settings.list_mut(editor.category).get_mut(index)
                {
                    *value = editor.value.clone();
                }
            }
            if input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                editor.add_pending();
            }
        },
    );
    let columns = if ui.available_width() < 420.0 { 2 } else { 4 };
    let button_width = (ui.available_width() - 8.0 * (columns - 1) as f32) / columns as f32;
    let mut action = None;
    let labels = [
        if editor.selected.is_none() {
            "Add Item"
        } else {
            "New Item"
        },
        "Rebuild",
        "Alphabetize",
        "Delete",
    ];
    for row in (0..4).step_by(columns) {
        ui.horizontal(|ui| {
            for (index, label) in labels.iter().enumerate().skip(row).take(columns) {
                let enabled = match index {
                    0 => editor.selected.is_some() || !editor.value.trim().is_empty(),
                    2 => total > 1,
                    3 => editor.selected.is_some(),
                    _ => true,
                };
                let response = ui
                    .add_enabled_ui(enabled, |ui| {
                        ui.add_sized([button_width, 28.0], egui::Button::new(*label))
                    })
                    .inner;
                controls.insert(
                    format!(
                        "Smart Types {}",
                        ["New", "Rebuild", "Alphabetize", "Delete"][index]
                    ),
                    response.rect,
                );
                if response.clicked() {
                    action = Some(index);
                }
            }
        });
    }
    if let Some(action) = action {
        editor.error = None;
        match action {
            0 => {
                if editor.selected.is_none() && !editor.value.trim().is_empty() {
                    editor.add_pending();
                    editor.filter.clear();
                } else {
                    editor.selected = None;
                    editor.value.clear();
                    ui.ctx().memory_mut(|memory| {
                        memory.request_focus(egui::Id::unique("smart-type-item"))
                    });
                }
            }
            1 => {
                *editor.settings.list_mut(editor.category) =
                    scrupulous_studio_engine::smart_types::rebuild_list(
                        document,
                        &editor.settings,
                        editor.category,
                    );
                editor.selected = None;
                editor.filter.clear();
                editor.refresh();
            }
            2 => {
                editor
                    .settings
                    .list_mut(editor.category)
                    .sort_by_key(|item| item.to_uppercase());
                editor.selected = editor
                    .settings
                    .list(editor.category)
                    .iter()
                    .position(|item| item == &editor.value);
                editor.refresh();
            }
            _ => {
                if let Some(index) = editor.selected {
                    editor.settings.list_mut(editor.category).remove(index);
                    editor.refresh();
                }
            }
        }
    }
    if matches!(editor.category, Category::SceneIntros | Category::Times) {
        section_header(ui, "Scene heading separator", None, palette, accent);
        let separator = if editor.category == Category::SceneIntros {
            &mut editor.settings.intro_separator
        } else {
            &mut editor.settings.time_separator
        };
        settings::field(
            ui,
            "Text inserted after this part of the heading",
            palette,
            |ui| {
                let response = ui.add_sized(
                    [ui.available_width().min(180.0), 28.0],
                    egui::TextEdit::singleline(separator).char_limit(16),
                );
                controls.insert("Smart Types Separator".into(), response.rect);
            },
        );
    }
}

fn smart_options(
    ui: &mut egui::Ui,
    options: &mut SmartTypes,
    controls: &mut ControlRects,
    palette: theme::Palette,
    accent: Color32,
) {
    settings::heading(
        ui,
        "Completion options",
        "Choose which suggestions appear and how they are presented.",
        palette,
    );
    if ui.available_width() >= 600.0 {
        ui.columns(2, |columns| {
            matching_options(&mut columns[0], options, controls, palette, accent);
            presentation_options(&mut columns[1], options, controls, palette, accent);
        });
    } else {
        matching_options(ui, options, controls, palette, accent);
        presentation_options(ui, options, controls, palette, accent);
    }
}

fn matching_options(
    ui: &mut egui::Ui,
    options: &mut SmartTypes,
    controls: &mut ControlRects,
    palette: theme::Palette,
    accent: Color32,
) {
    section_header(ui, "Matching", None, palette, accent);
    for (label, key, value) in [
        (
            "Scene headings",
            "Scene Matching",
            &mut options.scene_matching,
        ),
        (
            "Transitions",
            "Transition Matching",
            &mut options.transition_matching,
        ),
        (
            "Character names",
            "Character Matching",
            &mut options.character_matching,
        ),
        (
            "Guess the next character name",
            "Auto Guess",
            &mut options.auto_guess_character,
        ),
        (
            "Use Tab for character extensions",
            "Tab Extensions",
            &mut options.tab_extensions,
        ),
    ] {
        settings::checkbox(ui, value, label, &format!("Smart Types {key}"), controls);
    }
}

fn presentation_options(
    ui: &mut egui::Ui,
    options: &mut SmartTypes,
    controls: &mut ControlRects,
    palette: theme::Palette,
    accent: Color32,
) {
    section_header(ui, "Suggestion window", None, palette, accent);
    settings::checkbox(
        ui,
        &mut options.show_window,
        "Show SmartType window",
        "Smart Types Show Window",
        controls,
    );
    settings::checkbox(
        ui,
        &mut options.auto_position,
        "Position the window near the text",
        "Smart Types Auto Position",
        controls,
    );
    section_header(ui, "List order", None, palette, accent);
    let response = egui::ComboBox::from_id_salt("smart-type-order")
        .width(ui.available_width().min(280.0))
        .selected_text(if options.order == SmartOrder::Custom {
            "Custom"
        } else {
            "Alphabetical"
        })
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut options.order, SmartOrder::Custom, "Custom");
            ui.selectable_value(&mut options.order, SmartOrder::Alphabetical, "Alphabetical");
        })
        .response;
    controls.insert("Smart Types Order".into(), response.rect);
    settings::checkbox(
        ui,
        &mut options.sort_characters_by_dialogues,
        "Sort characters by number of dialogues",
        "Smart Types Sort Characters",
        controls,
    );
    section_header(ui, "Window color", None, palette, accent);
    let mut rgb = [options.color.0, options.color.1, options.color.2];
    ui.horizontal(|ui| {
        let response = ui.color_edit_button_srgb(&mut rgb);
        controls.insert("Smart Types Color".into(), response.rect);
        ui.label(
            RichText::new(format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2]))
                .size(11.0)
                .color(palette.muted),
        );
    });
    options.color = doc_color(rgb);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod cache_tests {
    use super::*;
    use scrupulous_studio_doc::{Document, Paragraph};

    fn app() -> ScriptApp {
        ScriptApp::new(
            Session::new(Document {
                paragraphs: vec![
                    Paragraph::new(1, Element::Character, "MIRA"),
                    Paragraph::new(2, Element::Character, "LEE"),
                ],
                next_id: 3,
                ..Default::default()
            })
            .unwrap(),
        )
    }

    #[test]
    fn completions_reuse_results_and_refresh_after_edits_settings_and_undo() {
        let mut app = app();
        let first = app.completion_suggestions(1, "LE");
        assert!(first.contains(&"LEE".to_owned()));
        assert!(Arc::ptr_eq(&first, &app.completion_suggestions(1, "LE")));
        app.command(Command::SetText {
            id: 2,
            text: "LEAH".into(),
        });
        let edited = app.completion_suggestions(1, "LE");
        assert!(!Arc::ptr_eq(&first, &edited));
        assert!(edited.contains(&"LEAH".to_owned()));
        assert!(!edited.contains(&"LEE".to_owned()));
        assert!(app.session.undo());
        assert_eq!(app.completion_suggestions(1, "LE"), first);
        app.session.document.smart_types.character_matching = false;
        assert!(app.completion_suggestions(1, "LE").is_empty());
        app.reset_document_caches();
        assert!(app.completion_cache.is_none());
    }

    #[test]
    fn contextual_mode_is_element_specific_and_invalidates_cached_words() {
        let mut app = app();
        app.session.document.paragraphs[0].kind = Element::Action;
        app.session
            .document
            .writer_preferences
            .screenplay_completion_mode = ScreenplayCompletionMode::Words;
        let words = app.completion_suggestions(1, "She opens the do");
        app.session
            .document
            .writer_preferences
            .screenplay_completion_mode = ScreenplayCompletionMode::Contextual;
        let sentences = app.completion_suggestions(1, "She opens the do");
        assert!(!Arc::ptr_eq(&words, &sentences));
        assert!(sentences.contains(&"She opens the door.".to_owned()));
        assert!(Arc::ptr_eq(
            &sentences,
            &app.completion_suggestions(1, "She opens the do")
        ));
        app.session.document.paragraphs[0].kind = Element::Dialogue;
        assert!(app.completion_suggestions(1, "She opens the do").is_empty());
        app.session
            .document
            .writer_preferences
            .word_completion_suggestions = false;
        assert!(app.completion_suggestions(1, "How can I he").is_empty());
        app.session
            .document
            .writer_preferences
            .word_completion_suggestions = true;
        assert!(
            app.completion_suggestions(1, "How can I he")
                .contains(&"How can I help?".to_owned())
        );
        app.session.document.kind = scrupulous_studio_doc::DocumentKind::Novel;
        assert!(
            !app.completion_suggestions(1, "How can I he")
                .contains(&"How can I help?".to_owned())
        );
    }

    fn screenplay(lines: &[(Element, &str)]) -> ScriptApp {
        let document = Document {
            paragraphs: lines
                .iter()
                .enumerate()
                .map(|(i, &(kind, text))| Paragraph::new(i as Id + 1, kind, text))
                .collect(),
            next_id: lines.len() as Id + 1,
            ..Default::default()
        };
        ScriptApp::new(Session::new(document).unwrap())
    }

    #[test]
    fn prior_dialogue_tracks_the_speaker_across_cue_extensions_and_directions() {
        let mut app = screenplay(&[
            (Element::SceneHeading, "EXT. PIER - DAY"),
            (Element::Character, "MIRA (V.O.)"),
            (Element::Dialogue, "Wait. We’ll meet at the lighthouse!"),
            (Element::Character, "LEE"),
            (Element::Dialogue, "We'll meet at the gate."),
            (Element::Action, "We'll meet at the station."),
            (Element::Character, "MIRA"),
            (Element::Parenthetical, "(softly)"),
            (Element::Dialogue, ""),
            (Element::Dialogue, "We'll meet at the jetty."),
        ]);
        let suggestions = app.completion_suggestions(9, "Okay.  We'll  meet at the ");
        assert_eq!(suggestions[0], "Okay.  We'll  meet at the lighthouse!");
        assert_eq!(suggestions[1], "Okay.  We'll  meet at the gate.");
        assert!(
            !suggestions
                .iter()
                .any(|line| line.contains("station") || line.contains("jetty"))
        );
        app.command(Command::SetText {
            id: 3,
            text: "We'll meet at the arcade.".into(),
        });
        assert_eq!(
            app.completion_suggestions(9, "We'll meet at the ")[0],
            "We'll meet at the arcade."
        );
        assert!(app.session.undo());
        assert_eq!(
            app.completion_suggestions(9, "We'll meet at the ")[0],
            "We'll meet at the lighthouse!"
        );
    }

    #[test]
    fn scene_terms_rank_patterns_and_stop_at_the_next_heading() {
        let mut app = screenplay(&[
            (Element::SceneHeading, "INT. OFFICE - DAY"),
            (Element::Action, "A letter slides across the desk."),
            (Element::Action, ""),
            (Element::SceneHeading, "INT. HALL - NIGHT"),
            (Element::Dialogue, "I left my phone here."),
            (Element::Action, ""),
        ]);
        assert_eq!(
            app.completion_suggestions(3, "She picks up the ")[0],
            "She picks up the letter."
        );
        assert_eq!(
            app.completion_suggestions(6, "She picks up the ")[0],
            "She picks up the phone."
        );
        assert_eq!(
            app.completion_suggestions(3, "She picks up the ")[0],
            "She picks up the letter."
        );
    }

    #[test]
    fn word_ranking_uses_matching_context_scene_and_element_before_length() {
        let mut app = screenplay(&[
            (Element::SceneHeading, "EXT. BEACH - DAY"),
            (Element::Action, "A landmark. Another landmark."),
            (Element::SceneHeading, "INT. OFFICE - DAY"),
            (Element::Action, "She packs the lantern."),
            (Element::Action, "The landscape changes."),
            (Element::Dialogue, "What language?"),
            (Element::Action, ""),
        ]);
        app.session
            .document
            .writer_preferences
            .screenplay_completion_mode = ScreenplayCompletionMode::Words;
        let words = app.completion_suggestions(7, "He packs the lan");
        assert_eq!(words[0].to_lowercase(), "he packs the lantern");
        let words = app.completion_suggestions(7, "A distant lan");
        assert_eq!(words[0].to_lowercase(), "a distant landscape");
        let words = app.completion_suggestions(7, "A landslide. A distant lan");
        assert_eq!(words[0].to_lowercase(), "a landslide. a distant landslide");
        assert!(app.completion_suggestions(7, "He packs the la").is_empty());
    }

    #[test]
    fn recent_cues_and_parentheticals_follow_scene_and_speaker() {
        let mut app = screenplay(&[
            (Element::Character, "MILES"),
            (Element::SceneHeading, "INT. CAFE - DAY"),
            (Element::Character, "MIRA (V.O.)"),
            (Element::Parenthetical, "(behind the counter)"),
            (Element::Dialogue, "Wait."),
            (Element::Character, "MILES"),
            (Element::Parenthetical, "(behind the curtains)"),
            (Element::Dialogue, "Sure."),
            (Element::Character, "MIRA"),
            (Element::Parenthetical, ""),
        ]);
        assert_eq!(app.completion_suggestions(6, "MI")[0], "MIRA");
        assert_eq!(
            app.completion_suggestions(10, "(behind the c)")[0],
            "(behind the counter)"
        );
        app.session.document.smart_types.character_matching = false;
        assert!(app.completion_suggestions(6, "ACADEMIC ADV").is_empty());
    }

    #[test]
    fn combined_mode_prioritizes_element_suggestions_and_keeps_words() {
        let mut app = app();
        app.session.document.paragraphs[0].kind = Element::Action;
        app.session.document.script_dictionary = vec!["doorway".into()];
        app.session
            .document
            .writer_preferences
            .screenplay_completion_mode = ScreenplayCompletionMode::Contextual;
        let contextual = app.completion_suggestions(1, "She opens the doo");
        assert!(contextual.contains(&"She opens the door.".to_owned()));

        app.session
            .document
            .writer_preferences
            .screenplay_completion_mode = ScreenplayCompletionMode::Both;
        let both = app.completion_suggestions(1, "She opens the doo");
        assert!(!Arc::ptr_eq(&contextual, &both));
        assert_eq!(&both[..contextual.len()], contextual.as_slice());
        let word = both
            .iter()
            .position(|value| value == "She opens the doorway");
        assert!(word.is_some_and(|index| index >= contextual.len()));

        app.session
            .document
            .writer_preferences
            .screenplay_completion_mode = ScreenplayCompletionMode::Words;
        let words = app.completion_suggestions(1, "She opens the doo");
        assert!(words.contains(&"She opens the doorway".to_owned()));
        assert!(!words.contains(&"She opens the door.".to_owned()));
    }

    #[test]
    fn inactive_editors_and_modal_windows_do_not_build_suggestions() {
        let mut app = app();
        app.completion_active = Some(1);
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            assert!(
                app.completion_ui(ui, 2, Rect::NOTHING, "LE", false, None)
                    .is_none()
            );
            assert!(app.completion_cache.is_none());
            app.typewriter_settings_open = true;
            assert!(
                app.completion_ui(ui, 1, Rect::NOTHING, "LE", true, None)
                    .is_none()
            );
            assert!(app.completion_cache.is_none());
        });
        output.textures_delta.clear();
    }

    #[test]
    fn completion_word_casing_survives_all_sources_and_insertion() {
        for source in ["bundled", "repeated", "script", "personal"] {
            let repeated = if source == "repeated" {
                "abigail abigail abbeville abbeville radar radar doomscroll doomscroll"
            } else {
                ""
            };
            let mut document = Document {
                paragraphs: vec![
                    Paragraph::new(1, Element::Action, repeated),
                    Paragraph::new(2, Element::Dialogue, repeated),
                ],
                next_id: 3,
                ..Default::default()
            };
            let words = vec![
                "abbeville".into(),
                "abigail".into(),
                "doomscroll".into(),
                "radar".into(),
            ];
            match source {
                "script" => document.script_dictionary = words,
                "personal" => document.writer_preferences.personal_dictionary = words,
                _ => {}
            }
            document.writer_preferences.screenplay_completion_mode =
                ScreenplayCompletionMode::Words;
            let mut app = ScriptApp::new(Session::new(document).unwrap());
            for (id, kind) in [(1, Element::Action), (2, Element::Dialogue)] {
                for (prefix, word) in [
                    ("abig", "Abigail"),
                    ("abbev", "Abbeville"),
                    ("rada", "RADAR"),
                    ("doomsc", "doomscroll"),
                ] {
                    for prefix in [prefix.to_owned(), prefix.to_uppercase()] {
                        let text = format!("They chose {prefix}");
                        let expected = format!("They chose {word}");
                        let suggestions = app.completion_suggestions(id, &text);
                        assert!(
                            suggestions.contains(&expected),
                            "{source} {kind:?}: {suggestions:?}"
                        );
                        assert_eq!(
                            suggestions
                                .iter()
                                .filter(|value| value.eq_ignore_ascii_case(&expected))
                                .count(),
                            1,
                            "{source} {kind:?}: duplicate completion"
                        );
                        assert_eq!(
                            crate::writing::format_completion_text(kind, &expected),
                            expected
                        );
                        for enabled in [false, true] {
                            let preferences = &mut app.session.document.writer_preferences;
                            match word {
                                "Abigail" => preferences.completion_names = enabled,
                                "Abbeville" => preferences.completion_places = enabled,
                                "RADAR" => preferences.completion_acronyms = enabled,
                                "doomscroll" => preferences.modern_language = enabled,
                                _ => unreachable!(),
                            }
                            let updated = app.completion_suggestions(id, &text);
                            assert_eq!(
                                updated
                                    .iter()
                                    .any(|value| value.eq_ignore_ascii_case(&expected)),
                                enabled,
                                "{source} {word}: category toggle did not refresh suggestions"
                            );
                            if enabled {
                                assert!(updated.contains(&expected));
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn word_completion_preferences_filter_all_sources_and_refresh_cached_results() {
        let mut document = Document {
            paragraphs: vec![
                Paragraph::new(1, Element::Action, "cockwombles cockwombles"),
                Paragraph::new(2, Element::Dialogue, "cockwombles cockwombles"),
                Paragraph::new(3, Element::Character, "MIRA"),
                Paragraph::new(4, Element::Character, "LEE"),
            ],
            script_dictionary: vec!["cockwombler".into()],
            next_id: 5,
            ..Default::default()
        };
        document.writer_preferences.screenplay_completion_mode = ScreenplayCompletionMode::Words;
        document.writer_preferences.personal_dictionary = vec!["cockwomble".into()];
        let mut app = ScriptApp::new(Session::new(document).unwrap());

        for id in [1, 2] {
            assert!(app.completion_suggestions(id, "A cockwom").is_empty());
            app.session.document.writer_preferences.uncensored_words = true;
            let included = app.completion_suggestions(id, "A cockwom");
            for word in ["cockwomble", "cockwombler", "cockwombles"] {
                assert!(included.contains(&format!("A {word}")), "{included:?}");
            }
            assert!(Arc::ptr_eq(
                &included,
                &app.completion_suggestions(id, "A cockwom")
            ));
            app.session.document.writer_preferences.uncensored_words = false;
            assert!(app.completion_suggestions(id, "A cockwom").is_empty());

            let standard = app.completion_suggestions(id, "A time");
            assert!(!standard.is_empty());
            app.session
                .document
                .writer_preferences
                .word_completion_suggestions = false;
            assert!(app.completion_suggestions(id, "A time").is_empty());
            app.session.document.writer_preferences.uncensored_words = true;
            assert!(app.completion_suggestions(id, "A cockwom").is_empty());
            assert!(app.completion_suggestions(3, "LE").contains(&"LEE".into()));
            app.session
                .document
                .writer_preferences
                .word_completion_suggestions = true;
            app.session.document.writer_preferences.uncensored_words = false;
            assert_eq!(app.completion_suggestions(id, "A time"), standard);
        }
    }
}
