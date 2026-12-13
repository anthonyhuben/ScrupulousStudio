//! Staged character renaming. The screenplay changes only when Apply is clicked.
use crate::*;
use scrupulous_studio_engine::rename::{self as analysis, Preview};

pub(crate) struct RenameCharacter {
    pub names: Vec<String>,
    pub old_name: String,
    pub prose_name: String,
    pub new_name: String,
    pub preview: Option<Preview>,
    pub selected: Vec<bool>,
    generation: u64,
    document: Id,
    error: Option<String>,
}
fn short(text: &str) -> String {
    let mut out: String = text.chars().take(48).collect();
    if text.chars().count() > 48 {
        out.push('…');
    }
    out
}
impl ScriptApp {
    pub fn open_rename_character(&mut self) {
        if !self.has_document() || self.rename_character.is_some() {
            return;
        }
        let names = analysis::names(&self.session.document);
        let current = self
            .session
            .document
            .paragraph(self.session.selected)
            .filter(|p| p.kind == Element::Character)
            .map(|p| scrupulous_studio_doc::character_name(&p.text));
        let old_name = current
            .filter(|n| names.contains(n))
            .or_else(|| names.first().cloned())
            .unwrap_or_default();
        self.rename_character = Some(RenameCharacter {
            names,
            prose_name: analysis::prose_name(&old_name),
            old_name,
            new_name: String::new(),
            preview: None,
            selected: Vec::new(),
            generation: self.session.generation,
            document: self.active_document,
            error: None,
        });
        self.completion_active = None;
    }
    /// Render the real review UI for documentation/snapshot tooling.
    pub fn rename_character_preview(&mut self, new_name: &str) {
        self.open_rename_character();
        if let Some(state) = &mut self.rename_character {
            state.new_name = new_name.into();
            match analysis::preview(
                &self.session.document,
                &state.old_name,
                &state.prose_name,
                &state.new_name,
            ) {
                Ok(preview) => {
                    state.selected = preview.occurrences.iter().map(|o| o.cue).collect();
                    state.preview = Some(preview);
                }
                Err(e) => state.error = Some(e.to_string()),
            }
        }
    }
    pub(crate) fn rename_window(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.rename_character.take() else {
            return;
        };
        if !self.has_document() || state.document != self.active_document {
            return;
        }
        if state.generation != self.session.generation {
            state.names = analysis::names(&self.session.document);
            if !state.names.contains(&state.old_name) {
                state.old_name = state.names.first().cloned().unwrap_or_default();
                state.prose_name = analysis::prose_name(&state.old_name);
            }
            state.preview = None;
            state.selected.clear();
            state.generation = self.session.generation;
            state.error = Some("The screenplay changed. Review the changes again.".into());
        }
        let screen = ctx.content_rect();
        let width = (screen.width() - 64.0).clamp(460.0, 830.0);
        let height = (screen.height() - 355.0).clamp(125.0, 450.0);
        let mut close = false;
        let mut apply = false;
        let modal = egui::Modal::new(egui::Id::unique("rename-character-window")).show(ctx, |ui| {
            ui.set_width(width);
            ui.heading("Rename Character");
            ui.separator();
            if state.names.is_empty() { ui.label("Add a Character element to the screenplay to rename a character."); }
            let mut changed = false;
            egui::Grid::new("rename-fields").num_columns(2).min_row_height(27.0).show(ui, |ui| {
                ui.label("Character to rename");
                let previous = state.old_name.clone();
                let r = egui::ComboBox::from_id_salt("rename-old-name").width(width - 165.0)
                    .selected_text(short(&state.old_name)).show_ui(ui, |ui| {
                        for name in &state.names {
                            let r = ui.selectable_value(&mut state.old_name, name.clone(), short(name)).on_hover_text(name);
                            self.control_rects.insert(format!("Rename Character {name}"), r.rect);
                        }
                    });
                self.control_rects.insert("Rename Character Choice".into(), r.response.rect);
                if previous != state.old_name { state.prose_name = analysis::prose_name(&state.old_name); changed = true; }
                ui.end_row();
                ui.label("Name in prose").on_hover_text("An optional alternate spelling to find in script text, such as McDonald. Searches ignore capitalization.");
                let r = ui.add(egui::TextEdit::singleline(&mut state.prose_name).id(egui::Id::unique("rename-prose-name")).desired_width(width - 165.0).char_limit(256));
                self.control_rects.insert("Rename Prose Name".into(), r.rect);
                changed |= r.changed();
                ui.end_row();
                ui.label(RichText::new("New name").strong());
                let r = ui.add(egui::TextEdit::singleline(&mut state.new_name).id(egui::Id::unique("rename-new-name")).desired_width(width - 165.0).hint_text("e.g. Maya").char_limit(256));
                self.control_rects.insert("Rename New Name".into(), r.rect);
                changed |= r.changed();
                ui.end_row();
            });
            if changed { state.preview = None; state.selected.clear(); state.error = None; }
            ui.label("Use the new name’s spelling for prose. Dialogue cues stay UPPERCASE; extensions are kept.");
            let r = ui.add_enabled(!state.old_name.is_empty() && !state.new_name.trim().is_empty(), egui::Button::new("Review Changes"));
            self.control_rects.insert("Review Rename".into(), r.rect);
            if r.clicked() {
                match analysis::preview(&self.session.document, &state.old_name, &state.prose_name, &state.new_name) {
                    Ok(preview) => {
                        state.selected = preview.occurrences.iter().map(|o| o.cue).collect();
                        state.preview = Some(preview);
                        state.error = None;
                    }
                    Err(e) => { state.error = Some(e.to_string()); state.preview = None; }
                }
            }
            ui.separator();
            // Fixed allocation prevents separators/scroll areas from growing the modal every frame.
            ui.allocate_ui_with_layout(Vec2::new(width, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                let Some(preview) = &state.preview else {
                    ui.label("Review the matches before applying changes.");
                    ui.label(RichText::new("All matching dialogue cues are included. Other mentions are optional, including those in omitted scenes.").small());
                    return;
                };
                ui.horizontal_wrapped(|ui| {
                    let mentions = preview.occurrences.len() - preview.cues;
                    ui.label(format!("{} dialogue cues · {mentions} other mentions", preview.cues));
                    let r = ui.button("Select All Mentions");
                    self.control_rects.insert("Select All Rename Mentions".into(), r.rect);
                    if r.clicked() { state.selected.fill(true); }
                    let r = ui.button("Clear Mentions");
                    self.control_rects.insert("Clear Rename Mentions".into(), r.rect);
                    if r.clicked() { for (value, occurrence) in state.selected.iter_mut().zip(&preview.occurrences) { *value = occurrence.cue; } }
                });
                if preview.existing_character {
                    ui.add(egui::Label::new(RichText::new("The new name already has dialogue. Applying will combine the character names.").color(theme::accent_color(ui.visuals().dark_mode))).truncate());
                }
                let row_height = 65.0;
                egui::ScrollArea::vertical().id_salt("rename-matches").max_height((height - 62.0).max(65.0)).auto_shrink([false, false])
                    .show_rows(ui, row_height, preview.occurrences.len(), |ui, rows| {
                        for i in rows {
                            let occurrence = &preview.occurrences[i];
                            ui.push_id(i, |ui| {
                                ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), row_height), egui::Layout::top_down(egui::Align::Min), |ui| {
                                    let label = format!("{} · {}", occurrence.scene, occurrence.kind.label());
                                    if occurrence.cue {
                                        let r = ui.label(RichText::new(format!("{label} · dialogue cue")).strong());
                                        self.control_rects.insert(format!("Rename Occurrence {i}"), r.rect);
                                    } else {
                                        let r = ui.checkbox(&mut state.selected[i], label);
                                        self.control_rects.insert(format!("Rename Occurrence {i}"), r.rect);
                                    }
                                    let mut snippet = egui::text::LayoutJob::default();
                                    let regular = egui::TextFormat { font_id: egui::TextStyle::Body.resolve(ui.style()), color: ui.visuals().text_color(), ..Default::default() };
                                    let (a, b) = occurrence.context_match;
                                    snippet.append(&occurrence.context[..a], 0.0, regular.clone());
                                    snippet.append(&occurrence.context[a..b], 0.0, egui::TextFormat { background: self.palette().selection, underline: egui::Stroke::new(1.0, regular.color), ..regular.clone() });
                                    snippet.append(&occurrence.context[b..], 0.0, regular);
                                    ui.add(egui::Label::new(snippet).truncate()).on_hover_text(&occurrence.context);
                                    ui.add(egui::Label::new(RichText::new(format!("{}  ->  {}", occurrence.hit.text, occurrence.replacement)).color(self.palette().accent)).truncate());
                                });
                            });
                        }
                    });
            });
            ui.separator();
            let message = state.error.as_deref().unwrap_or("Only checked mentions and all dialogue cues will change. Undo restores the rename in one step.");
            ui.add(egui::Label::new(RichText::new(message).small().color(if state.error.is_some() {Color32::from_rgb(220, 90, 85)} else {self.palette().muted})).truncate()).on_hover_text(message);
            ui.horizontal(|ui| {
                let selected = state.selected.iter().filter(|v| **v).count();
                let r = ui.add_enabled(state.preview.is_some(), egui::Button::new(format!("Rename ({selected} changes)")));
                self.control_rects.insert("Apply Rename".into(), r.rect);
                apply = r.clicked();
                let r = ui.button("Cancel");
                self.control_rects.insert("Cancel Rename".into(), r.rect);
                close = r.clicked();
            });
        });
        self.control_rects
            .insert("Rename Character Window".into(), modal.response.rect);
        close |= modal.should_close();
        if apply {
            let mentions = state
                .preview
                .as_ref()
                .into_iter()
                .flat_map(|p| &p.occurrences)
                .zip(&state.selected)
                .filter(|(o, selected)| **selected && !o.cue)
                .map(|(o, _)| o.hit.clone())
                .collect();
            match self.session.execute(Command::RenameCharacter {
                old_name: state.old_name.clone(),
                prose_name: state.prose_name.clone(),
                new_name: state.new_name.clone(),
                mentions,
            }) {
                Ok(()) => {
                    self.all_selected = false;
                    self.completion_active = None;
                    // Cursor ranges from before the rename must not overwrite the new text.
                    let mut affected = std::collections::BTreeSet::from([self.session.selected]);
                    if let Some((id, _, _)) = self.active_selection.take() {
                        affected.insert(id);
                    }
                    if let Some(preview) = &state.preview {
                        for (occurrence, selected) in
                            preview.occurrences.iter().zip(&state.selected)
                        {
                            if occurrence.cue || *selected {
                                affected.insert(occurrence.hit.paragraph);
                            }
                        }
                    }
                    for paragraph in affected {
                        let id = egui::Id::unique(("paragraph", paragraph));
                        if let Some(mut edit) = egui::text_edit::TextEditState::load(ctx, id) {
                            edit.cursor.set_char_range(None);
                            edit.store(ctx, id);
                        }
                    }
                    self.status = format!(
                        "Renamed {} to {} · Undo restores all changes",
                        state.old_name,
                        state.new_name.trim()
                    );
                    close = true;
                }
                Err(e) => state.error = Some(e.to_string()),
            }
        }
        if !close {
            self.rename_character = Some(state);
        }
    }
}
