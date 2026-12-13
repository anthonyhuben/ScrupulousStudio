use crate::*;
use egui::{Pos2, Stroke, TextWrapMode, vec2};
use scrupulous_suggest::{Issue, IssueKind};
use std::ops::Range;

pub(super) fn document_context_menu_frame(ui: &egui::Ui, palette: theme::Palette) -> Frame {
    Frame::popup(ui.style())
        .fill(palette.chrome)
        .stroke(Stroke::new(1.0, palette.line))
        .corner_radius(egui::CornerRadius::same(8))
        .inner_margin(egui::Margin::same(5))
}

pub(super) fn style_document_context_menu(ui: &mut egui::Ui, palette: theme::Palette) {
    let style = ui.style_mut();
    style.override_font_id = Some(egui::FontId::proportional(13.0));
    style.spacing.item_spacing = vec2(0.0, 1.0);
    style.spacing.button_padding = vec2(9.0, 4.0);
    style.spacing.menu_margin = egui::Margin::same(5);
    style.spacing.menu_width = 168.0;
    style.spacing.interact_size.y = 25.0;
    style.visuals.window_fill = palette.chrome;
    style.visuals.window_stroke = Stroke::new(1.0, palette.line);
    style.visuals.menu_corner_radius = egui::CornerRadius::same(8);
    style.visuals.widgets.noninteractive.fg_stroke.color = palette.ink;
    style.visuals.widgets.noninteractive.bg_stroke.color = palette.line;
    style.visuals.widgets.inactive.fg_stroke.color = palette.ink;
    style.visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
    style.visuals.widgets.inactive.bg_stroke = Stroke::NONE;
    for (widget, tint) in [
        (&mut style.visuals.widgets.hovered, 0.17),
        (&mut style.visuals.widgets.active, 0.25),
        (&mut style.visuals.widgets.open, 0.17),
    ] {
        let fill = palette.chrome.lerp_to_gamma(palette.accent, tint);
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::NONE;
        widget.fg_stroke.color = palette.ink;
        widget.corner_radius = egui::CornerRadius::same(5);
    }
}

#[derive(Clone)]
struct ContextTarget {
    menu: egui::Id,
    document: Id,
    keyboard_editor: Option<egui::Id>,
    text: std::sync::Arc<str>,
    anchor: Pos2,
    cursor: usize,
    selection: Option<(usize, usize)>,
    document_selection: bool,
}

fn context_state_id() -> egui::Id {
    egui::Id::unique("editor-context-state")
}

pub(super) fn editor_menu_id(response: &egui::Response) -> egui::Id {
    response.id.with("document-context-menu")
}

impl ContextTarget {
    fn has_selection(&self) -> bool {
        self.document_selection || self.selection.is_some()
    }

    fn word_and_issue<'a>(
        &self,
        text: &'a str,
        issues: &'a [Issue],
    ) -> (Option<Range<usize>>, Option<&'a Issue>) {
        if self.document_selection {
            return (None, None);
        }
        let cursor = byte_at_character(text, self.cursor);
        if let Some((start, end)) = self.selection {
            let start = byte_at_character(text, start);
            let end = byte_at_character(text, end);
            let word = text.get(start..end).and_then(|selected| {
                let trimmed_start = start + selected.len() - selected.trim_start().len();
                let trimmed_end = start + selected.trim_end().len();
                (trimmed_start < trimmed_end).then_some(trimmed_start..trimmed_end)
            });
            let issue = issues
                .iter()
                .find(|issue| issue.start <= cursor && cursor < issue.end)
                .filter(|issue| issue.start < end && start < issue.end)
                .or_else(|| {
                    issues
                        .iter()
                        .find(|issue| issue.start < end && start < issue.end)
                });
            (word, issue)
        } else {
            let word = scrupulous_suggest::words(text)
                .into_iter()
                .find(|&(start, end)| start <= cursor && cursor <= end)
                .map(|(start, end)| start..end);
            let issue = issues
                .iter()
                .find(|issue| issue.start <= cursor && cursor < issue.end)
                .or_else(|| issues.iter().find(|issue| issue.end == cursor));
            (word, issue)
        }
    }
}

fn byte_at_character(text: &str, cursor: usize) -> usize {
    text.char_indices()
        .nth(cursor)
        .map_or(text.len(), |(byte, _)| byte)
}

fn set_editor_selection(ctx: &egui::Context, paragraph: Id, start: usize, end: usize) {
    let id = egui::Id::unique(("paragraph", paragraph));
    let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::two(
            egui::text::CCursor::new(start),
            egui::text::CCursor::new(end),
        )));
    state.store(ctx, id);
    ctx.memory_mut(|memory| memory.request_focus(id));
}

fn cached_words(
    ctx: &egui::Context,
    key: egui::Id,
    word: &str,
    compute: impl FnOnce() -> Vec<String>,
) -> Vec<String> {
    if let Some((previous, words)) = ctx.data(|data| data.get_temp::<(String, Vec<String>)>(key))
        && previous == word
    {
        return words;
    }
    let words = compute();
    ctx.data_mut(|data| data.insert_temp(key, (word.to_owned(), words.clone())));
    words
}

impl ScriptApp {
    pub(super) fn editor_context_menu(
        &mut self,
        ui: &mut egui::Ui,
        paragraph: Id,
        text: &str,
        output: &egui::text_edit::TextEditOutput,
        issues: &[Issue],
        painted_selection: Option<(usize, usize)>,
    ) {
        let response = &output.response;
        let popup_id = editor_menu_id(response);
        let state_id = context_state_id();
        let pointer = response
            .secondary_clicked()
            .then(|| response.interact_pointer_pos())
            .flatten();
        let keyboard = response.has_focus()
            && ui.input_mut(|input| {
                input.consume_key(egui::Modifiers::NONE, egui::Key::Menu)
                    || input.consume_key(egui::Modifiers::SHIFT, egui::Key::F10)
            });
        if !response.enabled()
            || (pointer.is_none() && !keyboard && !egui::Popup::is_id_open(ui.ctx(), popup_id))
        {
            return;
        }

        if pointer.is_some() || keyboard {
            let caret = output.cursor_range.map_or_else(
                || egui::text::CCursor::new(text.chars().count()),
                |range| range.primary,
            );
            let cursor = pointer.map_or(caret, |position| {
                output.galley.cursor_from_pos(
                    position - output.galley_pos + vec2(output.galley.rect.left(), 0.0),
                )
            });
            let cursor_index = cursor.index.0;
            let selection = self
                .selected_char_range(ui.ctx())
                .filter(|&(id, _, _)| id == paragraph)
                .map(|(_, start, end)| (start, end));
            let includes_cursor = |(start, end)| start <= cursor_index && cursor_index <= end;
            let document_selection = self.all_selected
                || (self.multi_selection.is_some()
                    && (keyboard || painted_selection.is_some_and(includes_cursor)));
            let selection = selection.filter(|&range| {
                !document_selection
                    && self.multi_selection.is_none()
                    && (keyboard || includes_cursor(range))
            });
            if !document_selection && selection.is_none() {
                self.all_selected = false;
                self.multi_selection = None;
                self.active_selection = None;
                self.session.select(paragraph);
                set_editor_selection(ui.ctx(), paragraph, cursor_index, cursor_index);
            }
            let anchor = pointer.unwrap_or_else(|| {
                let caret = output.galley.pos_from_cursor(cursor).left_bottom();
                output.galley_pos + caret.to_vec2() - vec2(output.galley.rect.left(), 0.0)
            });
            let target = ContextTarget {
                menu: popup_id,
                document: self.active_document,
                keyboard_editor: keyboard.then_some(response.id),
                text: text.into(),
                anchor,
                cursor: cursor_index,
                selection,
                document_selection,
            };
            ui.ctx().data_mut(|data| {
                data.insert_temp(state_id, target);
                data.insert_temp(state_id.with("focus-first"), keyboard);
                data.remove::<(String, Vec<String>)>(state_id.with("spelling"));
                data.remove::<(String, Vec<String>)>(state_id.with("synonyms"));
            });
            if keyboard {
                egui::Popup::open_id(ui.ctx(), popup_id);
            }
        }

        let Some(target) = ui
            .ctx()
            .data(|data| data.get_temp::<ContextTarget>(state_id))
        else {
            return;
        };
        if target.menu != popup_id
            || target.document != self.active_document
            || target.text.as_ref() != text
        {
            egui::Popup::close_id(ui.ctx(), popup_id);
            return;
        }
        let palette = self.palette();
        let screen = ui.ctx().content_rect();
        let width = (screen.width() - 24.0).clamp(120.0, 252.0);
        let escaped = ui.input(|input| input.key_pressed(egui::Key::Escape));
        egui::Popup::context_menu(response)
            // Proofing tooltips use the default response popup ID.
            .id(popup_id)
            .at_position(target.anchor)
            .frame(document_context_menu_frame(ui, palette))
            .width(width)
            .show(|ui| {
                style_document_context_menu(ui, palette);
                egui::ScrollArea::vertical()
                    .max_height((screen.height() - 24.0).max(60.0))
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.set_width(width);
                        let (word, issue) = target.word_and_issue(text, issues);
                        if let Some(issue) = issue {
                            self.context_proofing(ui, paragraph, text, issue);
                        }
                        self.context_edit(ui, paragraph, target.has_selection());
                        if let Some(range) = word
                            && let Some(term) = text.get(range.clone())
                        {
                            ui.separator();
                            if self.context_item(
                                ui,
                                "Look Up",
                                &format!("Look Up “{term}”"),
                                "",
                                true,
                            ) {
                                let start = text[..range.start].chars().count();
                                let end = start + term.chars().count();
                                self.session.select(paragraph);
                                self.active_selection = Some((paragraph, start, end));
                                set_editor_selection(ui.ctx(), paragraph, start, end);
                                self.open_dictionary(ui.ctx(), Some(term));
                            }
                            ui.menu_button("Synonyms", |ui| {
                                let synonyms =
                                    cached_words(ui.ctx(), state_id.with("synonyms"), term, || {
                                        scrupulous_suggest::WordNet::get()
                                            .lookup(term)
                                            .map(|result| {
                                                result.all_synonyms().into_iter().take(8).collect()
                                            })
                                            .unwrap_or_default()
                                    });
                                if synonyms.is_empty() {
                                    ui.label("No synonyms found");
                                }
                                for synonym in synonyms {
                                    if self.context_item(
                                        ui,
                                        &format!("Synonym {synonym}"),
                                        &synonym,
                                        "",
                                        true,
                                    ) {
                                        self.context_replace(
                                            ui.ctx(),
                                            paragraph,
                                            text,
                                            range.clone(),
                                            &synonym,
                                            true,
                                        );
                                    }
                                }
                            });
                        }
                        ui.separator();
                        self.context_structure(ui, paragraph, target.has_selection());
                    });
            });
        if escaped {
            response.request_focus();
        }
    }

    fn context_item(
        &mut self,
        ui: &mut egui::Ui,
        id: &str,
        label: &str,
        shortcut: &str,
        enabled: bool,
    ) -> bool {
        let button = egui::Button::new(label)
            .wrap_mode(TextWrapMode::Truncate)
            .shortcut_text(shortcut);
        let response = ui.add_enabled(enabled, button);
        self.control_rects
            .insert(format!("Context Menu {id}"), response.rect);
        if response.enabled()
            && !ui.is_sizing_pass()
            && ui.ctx().data_mut(|data| {
                data.remove_temp::<bool>(context_state_id().with("focus-first"))
                    .unwrap_or(false)
            })
        {
            response.request_focus();
        }
        if response.clicked() {
            ui.close();
            if let Some(editor) = ui.ctx().data(|data| {
                data.get_temp::<ContextTarget>(context_state_id())
                    .and_then(|target| target.keyboard_editor)
            }) {
                ui.ctx().memory_mut(|memory| memory.request_focus(editor));
            }
            true
        } else {
            false
        }
    }

    fn context_edit(&mut self, ui: &mut egui::Ui, paragraph: Id, selected: bool) {
        let mac = cfg!(target_os = "macos");
        let cmd = if mac { "⌘" } else { "Ctrl+" };
        for (label, key, action) in [
            ("Undo", format!("{cmd}Z"), MenuAction::Undo),
            (
                "Redo",
                if mac {
                    "⇧⌘Z".to_owned()
                } else {
                    "Ctrl+Y".to_owned()
                },
                MenuAction::Redo,
            ),
        ] {
            if self.context_item(
                ui,
                label,
                label,
                &key,
                self.menu_action_state(action, ui.ctx()).enabled,
            ) {
                self.run_menu_action(action, ui.ctx());
            }
        }
        ui.separator();
        for (label, key) in [("Cut", "X"), ("Copy", "C")] {
            if self.context_item(ui, label, label, &format!("{cmd}{key}"), selected) {
                let copied = self.copy_formatted_text(ui.ctx()) || {
                    let selection =
                        self.selected_char_range(ui.ctx())
                            .and_then(|(id, start, end)| {
                                let text = &self.session.document.paragraph(id)?.text;
                                text.get(
                                    byte_at_character(text, start)..byte_at_character(text, end),
                                )
                            });
                    if let Some(selection) = selection {
                        ui.ctx().copy_text(selection.to_owned());
                    }
                    selection.is_some()
                };
                if label == "Cut" && copied {
                    self.delete_context_selection(ui.ctx());
                }
            }
        }
        if self.context_item(ui, "Paste", "Paste", &format!("{cmd}V"), true) {
            let editor = egui::Id::unique((
                "paragraph",
                if selected {
                    self.session.selected
                } else {
                    paragraph
                },
            ));
            ui.ctx().memory_mut(|memory| memory.request_focus(editor));
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
        if selected {
            ui.menu_button("Copy As", |ui| {
                if self.session.document.kind.is_screenplay()
                    && self.context_item(ui, "Copy Fountain", "Fountain Text", "", true)
                {
                    self.copy_screenplay_text(ui.ctx(), false);
                }
                if self.context_item(ui, "Copy Plain Text", "Plain Text", "", true) {
                    self.copy_screenplay_text(ui.ctx(), true);
                }
            });
            if self.context_item(ui, "Delete", "Delete Selection", "", true) {
                self.delete_context_selection(ui.ctx());
            }
        }
        if self.context_item(ui, "Select All", "Select All", &format!("{cmd}A"), true) {
            self.select_all(ui.ctx());
        }
    }

    fn context_structure(&mut self, ui: &mut egui::Ui, paragraph: Id, selected: bool) {
        if selected {
            let format = ui.menu_button("Format", |ui| {
                let cmd = if cfg!(target_os = "macos") {
                    "⌘"
                } else {
                    "Ctrl+"
                };
                for (label, key, action) in [
                    ("Bold", format!("{cmd}B"), FormatAction::Bold),
                    ("Italic", format!("{cmd}I"), FormatAction::Italic),
                    ("Underline", format!("{cmd}U"), FormatAction::Underline),
                    ("Strikethrough", String::new(), FormatAction::Strikethrough),
                    ("Change Case", String::new(), FormatAction::ChangeCase),
                ] {
                    if self.context_item(ui, label, label, &key, true) {
                        self.menu_format_action(ui.ctx(), action);
                    }
                }
            });
            self.control_rects
                .insert("Context Menu Format".into(), format.response.rect);
        }
        let element = ui.menu_button("Change Element", |ui| {
            let document = &self.session.document;
            let current = document
                .paragraph(paragraph)
                .map(|p| document.element_name(p).to_owned());
            let elements: Vec<_> = document
                .element_definitions
                .iter()
                .map(|def| def.name.clone())
                .collect();
            for name in elements {
                let label = if current.as_deref() == Some(&name) {
                    format!("✓  {name}")
                } else {
                    name.clone()
                };
                let shortcut = self
                    .menu_element_shortcut(&name)
                    .map(|key| {
                        format!(
                            "{}{key}",
                            if cfg!(target_os = "macos") {
                                "⌘"
                            } else {
                                "Ctrl+"
                            }
                        )
                    })
                    .unwrap_or_default();
                if self.context_item(ui, &format!("Element {name}"), &label, &shortcut, true) {
                    self.set_selected_element_name(&name);
                }
            }
        });
        self.control_rects
            .insert("Context Menu Change Element".into(), element.response.rect);
        let insert = ui.menu_button("Insert", |ui| {
            if self.context_item(ui, "Insert ScriptNote", "ScriptNote…", "", true) {
                self.note_input.clear();
                self.script_note_target = Some(paragraph);
            }
            if self.session.document.kind.is_screenplay()
                && self.context_item(
                    ui,
                    "Insert Non-Speaking Character",
                    "Non-Speaking Character",
                    "",
                    true,
                )
            {
                self.session.select(paragraph);
                self.insert_element_after_selection("Character");
            }
            if self.context_item(
                ui,
                "Insert Page Break",
                "Page Break After Paragraph",
                "",
                true,
            ) {
                self.command(Command::Insert {
                    after: Some(paragraph),
                    kind: Element::PageBreak,
                    text: String::new(),
                });
            }
        });
        self.control_rects
            .insert("Context Menu Insert".into(), insert.response.rect);
    }

    fn context_proofing(&mut self, ui: &mut egui::Ui, paragraph: Id, text: &str, issue: &Issue) {
        let range = issue.start..issue.end;
        let Some(word) = text.get(range.clone()) else {
            return;
        };
        ui.label(RichText::new(&issue.message).strong());
        let spelling = issue.kind == IssueKind::Spelling;
        let suggestions = if spelling {
            cached_words(ui.ctx(), context_state_id().with("spelling"), word, || {
                scrupulous_suggest::suggest(word, 5)
            })
        } else {
            issue.suggestions.clone()
        };
        for suggestion in suggestions {
            if self.context_item(
                ui,
                &format!("Replace with {suggestion}"),
                &suggestion,
                "",
                true,
            ) {
                self.context_replace(ui.ctx(), paragraph, text, range.clone(), &suggestion, false);
            }
        }
        if spelling {
            if self.context_item(ui, "Ignore All", "Ignore All", "", true) {
                scrupulous_suggest::ignore_word(word);
            }
            if self.context_item(ui, "Add to Dictionary", "Add to Dictionary", "", true) {
                scrupulous_suggest::add_word(word);
            }
        }
        ui.separator();
    }

    fn context_replace(
        &mut self,
        ctx: &egui::Context,
        paragraph: Id,
        text: &str,
        range: Range<usize>,
        replacement: &str,
        select: bool,
    ) {
        let start = text[..range.start].chars().count();
        let end = start + replacement.chars().count();
        let mut updated = text.to_owned();
        updated.replace_range(range, replacement);
        self.session.end_typing_group();
        self.command(Command::SetText {
            id: paragraph,
            text: updated,
        });
        self.session.select(paragraph);
        self.active_selection = select.then_some((paragraph, start, end));
        set_editor_selection(ctx, paragraph, if select { start } else { end }, end);
    }
}
