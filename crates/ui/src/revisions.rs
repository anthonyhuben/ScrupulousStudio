use crate::*;
use scrupulous_studio_doc::{NumberScheme, RevisionDisplay, SceneNumberSettings};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProductionAction {
    Revisions,
    RevisionMode,
    Mark,
    Clear,
    ClearAll,
    Next,
    Previous,
    SceneNumbers,
    EditSceneNumber,
    OmitScene,
    LockScenes,
    UnlockScenes,
    LockPages,
    LockInsertedPages,
    UnlockInsertedPages,
    UnlockAllPages,
    RelockPages,
    AdjustLockedPage,
    EditLockedPageNumber,
    LockNewPage,
    UnlockPage,
}
#[derive(Clone)]
pub(crate) enum ProductionDialog {
    Revisions,
    SceneNumbers {
        settings: SceneNumberSettings,
        remove: bool,
        options: bool,
    },
    SceneNumber {
        id: Id,
        value: String,
    },
    Page {
        action: ProductionAction,
        label: String,
        value: String,
        offset: usize,
    },
}
impl ScriptApp {
    pub(crate) fn production_action(&mut self, action: ProductionAction, ctx: &egui::Context) {
        use ProductionAction::*;
        let d = &self.session.document;
        let scene = d.scenes().into_iter().find(|s| {
            d.paragraphs[s.start..s.end]
                .iter()
                .any(|p| p.id == self.session.selected)
        });
        let cursor = self
            .selected_char_range(ctx)
            .map(|(_, a, _)| a)
            .or_else(|| {
                egui::text_edit::TextEditState::load(
                    ctx,
                    egui::Id::unique(("paragraph", self.session.selected)),
                )
                .and_then(|state| state.cursor.char_range())
                .map(|r| r.primary.index.0)
            })
            .unwrap_or(0);
        let page = self.session.layout.pages.iter().find(|p| {
            p.lines.iter().any(|l| {
                !l.generated
                    && l.paragraph == self.session.selected
                    && l.source_start <= cursor
                    && cursor <= l.source_end
            })
        });
        match action {
            Revisions => {
                self.command(Command::StandardRevisions);
                self.production_dialog = Some(ProductionDialog::Revisions);
            }
            RevisionMode => self.command(Command::SetRevisionMode {
                enabled: !d.revision_settings.enabled,
            }),
            Mark | Clear => {
                let commands = if self.all_selected {
                    d.paragraphs
                        .iter()
                        .map(|p| Command::MarkRevision {
                            id: p.id,
                            start: 0,
                            end: p.text.chars().count(),
                            clear: action == Clear,
                        })
                        .collect::<Vec<_>>()
                } else {
                    let (id, start, end) = self.selected_char_range(ctx).unwrap_or((
                        self.session.selected,
                        0,
                        d.paragraph(self.session.selected)
                            .map_or(0, |p| p.text.chars().count()),
                    ));
                    vec![Command::MarkRevision {
                        id,
                        start,
                        end,
                        clear: action == Clear,
                    }]
                };
                if let Err(e) = self.session.execute_batch(commands) {
                    self.error = Some(e.to_string());
                }
            }
            ClearAll => self.command(Command::ClearRevisions),
            Next | Previous => {
                let direction = if action == Next { 1 } else { -1 };
                self.navigate_revision(ctx, direction);
            }
            SceneNumbers => {
                self.production_dialog = Some(ProductionDialog::SceneNumbers {
                    settings: d.scene_number_settings.clone(),
                    remove: false,
                    options: false,
                })
            }
            EditSceneNumber => {
                if let Some(scene) = scene {
                    self.production_dialog = Some(ProductionDialog::SceneNumber {
                        id: scene.id,
                        value: scene.number,
                    });
                }
            }
            OmitScene => {
                if let Some(scene) = scene {
                    self.command(Command::SceneMeta {
                        id: scene.id,
                        synopsis: scene.synopsis,
                        color: scene.color,
                        omitted: !scene.omitted,
                    });
                }
            }
            LockScenes | UnlockScenes => self.command(Command::SetSceneNumbersLocked {
                locked: action == LockScenes,
            }),
            LockPages => self.command(Command::LockPages),
            LockInsertedPages => self.command(Command::LockInsertedPages),
            UnlockInsertedPages => self.command(Command::UnlockInsertedPages),
            UnlockAllPages => self.command(Command::UnlockAllPages),
            RelockPages => self.command(Command::RelockPages {
                paragraph: self.session.selected,
            }),
            UnlockPage => {
                if let Some(page) = page {
                    self.command(Command::UnlockPage {
                        label: page.label.clone(),
                    });
                }
            }
            AdjustLockedPage | EditLockedPageNumber | LockNewPage => {
                let label = page.map_or_else(|| "1".into(), |p| p.label.clone());
                let offset = cursor;
                self.production_dialog = Some(ProductionDialog::Page {
                    action,
                    label: label.clone(),
                    value: if action == LockNewPage
                        && self
                            .session
                            .document
                            .locked_pages
                            .iter()
                            .any(|p| p.label == label)
                    {
                        (1..=50001)
                            .map(|n| {
                                format!("{}{}", label, scrupulous_studio_doc::letter_suffix(n))
                            })
                            .find(|candidate| {
                                !self
                                    .session
                                    .layout
                                    .pages
                                    .iter()
                                    .any(|p| p.label == *candidate)
                                    && !self
                                        .session
                                        .document
                                        .locked_pages
                                        .iter()
                                        .any(|p| p.label == *candidate)
                            })
                            .unwrap_or_else(|| format!("{label}NEW"))
                    } else {
                        label
                    },
                    offset,
                });
            }
        }
    }
    fn navigate_revision(&mut self, ctx: &egui::Context, direction: i32) {
        let d = &self.session.document;
        let mut spots = Vec::new();
        for page in &self.session.layout.pages {
            for line in &page.lines {
                if !line.revisions.is_empty() {
                    spots.push((line.paragraph, line.source_start, line.source_end));
                }
            }
        }
        spots.dedup();
        if spots.is_empty() {
            self.status = "No visible revisions".into();
            return;
        }
        let cursor = self
            .selected_char_range(ctx)
            .map_or((self.session.selected, 0), |(id, a, _)| (id, a));
        let order = |id| d.paragraphs.iter().position(|p| p.id == id).unwrap_or(0);
        let at = (order(cursor.0), cursor.1);
        let spot = if direction > 0 {
            spots
                .iter()
                .find(|(id, a, _)| (order(*id), *a) > at)
                .or_else(|| spots.first())
        } else {
            spots
                .iter()
                .rev()
                .find(|(id, a, _)| (order(*id), *a) < at)
                .or_else(|| spots.last())
        };
        if let Some(&(id, a, b)) = spot {
            self.select(id);
            self.show_script_view();
            self.active_selection = Some((id, a, b));
            self.scroll_to = Some(id);
        }
    }
    pub(crate) fn production_window(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.production_dialog.take() else {
            return;
        };
        let mut open = true;
        let mut done = false;
        match &mut dialog {
            ProductionDialog::Revisions => {
                egui::Window::new("Revisions")
                    .collapsible(false)
                    .resizable(true)
                    .default_width(640.0)
                    .open(&mut open)
                    .show(ctx, |ui| {
                        self.control_rects
                            .insert("Revisions dialog".into(), ui.max_rect());
                        let mut settings = self.session.document.revision_settings.clone();
                        let old = settings.clone();
                        ui.checkbox(&mut settings.enabled, "Revision Mode");
                        ui.checkbox(&mut settings.show_page_colors, "Show revision page colors");
                        ui.horizontal(|ui| {
                            ui.label("Show text and marks");
                            egui::ComboBox::from_id_salt("revision-display")
                                .selected_text(display_label(settings.display))
                                .show_ui(ui, |ui| {
                                    for mode in [
                                        RevisionDisplay::Active,
                                        RevisionDisplay::All,
                                        RevisionDisplay::Collated,
                                        RevisionDisplay::SinceFullDraft,
                                        RevisionDisplay::None,
                                    ] {
                                        ui.selectable_value(
                                            &mut settings.display,
                                            mode,
                                            display_label(mode),
                                        );
                                    }
                                });
                        });
                        ui.horizontal(|ui| {
                            ui.label("Mark location (inches)");
                            ui.add(
                                egui::DragValue::new(&mut settings.mark_location)
                                    .range(0.0..=8.5)
                                    .speed(0.01),
                            );
                        });
                        ui.separator();
                        let sets = self.session.document.revisions.clone();
                        egui::ScrollArea::vertical()
                            .max_height(360.0)
                            .show(ui, |ui| {
                                for (index, mut r) in sets.iter().cloned().enumerate() {
                                    let before = r.clone();
                                    let active =
                                        self.session.document.active_revision == Some(r.id);
                                    ui.push_id(r.id, |ui| {
                                        ui.horizontal(|ui| {
                                            if ui.selectable_label(active, "Active").clicked() {
                                                self.command(Command::SelectRevision { id: r.id });
                                            }
                                            ui.text_edit_singleline(&mut r.name);
                                            ui.label("Date");
                                            ui.add(
                                                egui::TextEdit::singleline(&mut r.date)
                                                    .desired_width(100.0),
                                            );
                                            let mut rgb = [r.color.0, r.color.1, r.color.2];
                                            ui.color_edit_button_srgb(&mut rgb);
                                            r.color = doc_color(rgb);
                                        });
                                        ui.horizontal(|ui| {
                                            ui.checkbox(&mut r.full_draft, "Full draft");
                                            ui.label("Mark");
                                            ui.add(
                                                egui::TextEdit::singleline(&mut r.mark)
                                                    .desired_width(30.0),
                                            );
                                            let mut colored = r.text_color.is_some();
                                            if ui.checkbox(&mut colored, "Colored text").changed() {
                                                r.text_color =
                                                    colored.then_some(Color(45, 85, 170));
                                            }
                                            if let Some(c) = r.text_color {
                                                let mut rgb = [c.0, c.1, c.2];
                                                ui.color_edit_button_srgb(&mut rgb);
                                                r.text_color = Some(doc_color(rgb));
                                            }
                                            ui.checkbox(&mut r.style.bold, "Bold");
                                            ui.checkbox(&mut r.style.italic, "Italic");
                                            ui.checkbox(&mut r.style.underline, "Underline");
                                            ui.checkbox(
                                                &mut r.style.strikethrough,
                                                "Strikethrough",
                                            );
                                        });
                                        ui.horizontal(|ui| {
                                            if ui
                                                .add_enabled(
                                                    index > 0,
                                                    egui::Button::new("Move up"),
                                                )
                                                .clicked()
                                            {
                                                let mut ids: Vec<_> =
                                                    sets.iter().map(|r| r.id).collect();
                                                ids.swap(index, index - 1);
                                                self.command(Command::ReorderRevisions { ids });
                                            }
                                            if ui
                                                .add_enabled(
                                                    index + 1 < sets.len(),
                                                    egui::Button::new("Move down"),
                                                )
                                                .clicked()
                                            {
                                                let mut ids: Vec<_> =
                                                    sets.iter().map(|r| r.id).collect();
                                                ids.swap(index, index + 1);
                                                self.command(Command::ReorderRevisions { ids });
                                            }
                                            if ui
                                                .add_enabled(
                                                    !active,
                                                    egui::Button::new("Delete set"),
                                                )
                                                .clicked()
                                            {
                                                self.command(Command::DeleteRevision { id: r.id });
                                            }
                                        });
                                        ui.separator();
                                    });
                                    if r != before {
                                        self.command(Command::UpdateRevision { revision: r });
                                    }
                                }
                            });
                        ui.horizontal(|ui| {
                            if ui.button("Previous set").clicked() {
                                self.change_revision_set(-1);
                            }
                            if ui.button("Next set").clicked() {
                                self.change_revision_set(1);
                            }
                            if ui.button("Add set").clicked() {
                                let index = sets.len();
                                let names = [
                                    "Production White",
                                    "Blue",
                                    "Pink",
                                    "Yellow",
                                    "Green",
                                    "Goldenrod",
                                    "Buff",
                                    "Salmon",
                                    "Cherry",
                                ];
                                let cycle = index / names.len() + 1;
                                let name = if cycle == 1 {
                                    names[index % names.len()].to_owned()
                                } else {
                                    format!("{} {}", cycle, names[index % names.len()])
                                };
                                let c = sets
                                    .get(index % names.len())
                                    .map_or(Color(190, 220, 255), |r| r.color);
                                self.command(Command::AddRevision {
                                    name,
                                    color: c,
                                    date: String::new(),
                                });
                            }
                        });
                        ui.separator();
                        ui.label("PDF output");
                        ui.checkbox(&mut settings.pdf_page_colors, "Tint page backgrounds");
                        ui.checkbox(&mut settings.revised_pages_only, "Revised pages only");
                        if settings != old {
                            self.command(Command::SetRevisionSettings { settings });
                        }
                        if ui.button("Done").clicked() {
                            done = true;
                        }
                    });
            }
            ProductionDialog::SceneNumbers {
                settings,
                remove,
                options,
            } => {
                egui::Window::new("Scene Numbers")
                    .collapsible(false)
                    .resizable(false)
                    .open(&mut open)
                    .show(ctx, |ui| {
                        ui.horizontal(|ui| {
                            ui.selectable_value(options, false, "Numbers");
                            ui.selectable_value(options, true, "Options");
                        });
                        if *options {
                            ui.checkbox(&mut settings.show_left, "Show on left");
                            ui.checkbox(&mut settings.show_right, "Show on right");
                            ui.horizontal(|ui| {
                                ui.label("Left location");
                                ui.add(
                                    egui::DragValue::new(&mut settings.left)
                                        .range(0.0..=8.5)
                                        .speed(0.01),
                                );
                                ui.label("Right location");
                                ui.add(
                                    egui::DragValue::new(&mut settings.right)
                                        .range(0.0..=8.5)
                                        .speed(0.01),
                                );
                            });
                            ui.label("Scene numbers: Scrupulous Screenplay, 12 pt, regular");
                        } else {
                            ui.label("Element: Scene Heading");
                            ui.radio_value(remove, false, "Number / Renumber");
                            ui.radio_value(remove, true, "Remove Numbers");
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label("Starting number");
                                ui.add(egui::DragValue::new(&mut settings.start).range(1..=100000));
                            });
                            ui.checkbox(&mut settings.from_current, "Number from current scene");
                            ui.checkbox(&mut settings.keep_existing, "Keep existing numbers");
                            ui.checkbox(
                                &mut settings.restart_each_act,
                                "Restart numbering at each New Act",
                            );
                            ui.separator();
                            ui.radio_value(
                                &mut settings.scheme,
                                NumberScheme::Suffix,
                                "1A: 1, 1A, 2, 3",
                            );
                            ui.radio_value(
                                &mut settings.scheme,
                                NumberScheme::Prefix,
                                "A2: 1, A2, 2, 3",
                            );
                        }
                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                done = true;
                            }
                            if ui.button("OK").clicked() {
                                let from = if settings.from_current {
                                    self.current_scene_id()
                                } else {
                                    None
                                };
                                self.command(Command::SetSceneNumberSettings {
                                    settings: settings.clone(),
                                });
                                self.command(Command::RenumberScenes {
                                    remove: *remove,
                                    from,
                                });
                                done = self.error.is_none();
                            }
                        });
                    });
            }
            ProductionDialog::SceneNumber { id, value } => {
                egui::Window::new("Edit Scene Number")
                    .collapsible(false)
                    .resizable(false)
                    .open(&mut open)
                    .show(ctx, |ui| {
                        ui.label("Change scene number to:");
                        ui.text_edit_singleline(value);
                        ui.horizontal(|ui| {
                            if ui.button("Cancel").clicked() {
                                done = true;
                            }
                            if ui.button("OK").clicked() {
                                self.command(Command::EditSceneNumber {
                                    id: *id,
                                    number: (!value.trim().is_empty())
                                        .then(|| value.trim().to_owned()),
                                });
                                done = self.error.is_none();
                            }
                        });
                    });
            }
            ProductionDialog::Page {
                action,
                label,
                value,
                offset,
            } => {
                egui::Window::new(match action {
                    ProductionAction::AdjustLockedPage => "Adjust Locked Page",
                    ProductionAction::EditLockedPageNumber => "Edit Locked Page Number",
                    _ => "Lock New Page",
                })
                .collapsible(false)
                .resizable(false)
                .open(&mut open)
                .show(ctx, |ui| {
                    if *action == ProductionAction::AdjustLockedPage {
                        ui.label("Locked page to begin at the cursor:");
                        ui.text_edit_singleline(label);
                    } else {
                        ui.label("Page number:");
                        ui.text_edit_singleline(value);
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Cancel").clicked() {
                            done = true;
                        }
                        if ui.button("OK").clicked() {
                            let c = match action {
                                ProductionAction::AdjustLockedPage => Command::AdjustLockedPage {
                                    label: label.clone(),
                                    paragraph: self.session.selected,
                                    offset: *offset,
                                },
                                ProductionAction::EditLockedPageNumber => {
                                    Command::EditLockedPageNumber {
                                        label: label.clone(),
                                        number: value.clone(),
                                    }
                                }
                                _ => Command::LockNewPage {
                                    paragraph: self.session.selected,
                                    offset: *offset,
                                    label: value.clone(),
                                },
                            };
                            self.command(c);
                            done = self.error.is_none();
                        }
                    });
                });
            }
        }
        if open && !done {
            self.production_dialog = Some(dialog);
        }
    }
    pub(crate) fn change_revision_set(&mut self, direction: i32) {
        let sets = &self.session.document.revisions;
        let at = self
            .session
            .document
            .active_revision
            .and_then(|id| sets.iter().position(|r| r.id == id))
            .unwrap_or(0);
        let next = (at as i32 + direction).clamp(0, sets.len().saturating_sub(1) as i32) as usize;
        if let Some(r) = sets.get(next) {
            self.command(Command::SelectRevision { id: r.id });
        }
    }
    pub(crate) fn current_scene_id(&self) -> Option<Id> {
        let sel_idx = self.session.document.index(self.session.selected)?;
        self.session.document.paragraphs[..=sel_idx]
            .iter()
            .rev()
            .find(|p| p.kind == Element::SceneHeading && !p.text.trim().is_empty())
            .map(|p| p.id)
    }
}
fn display_label(mode: RevisionDisplay) -> &'static str {
    match mode {
        RevisionDisplay::Active => "Current revision",
        RevisionDisplay::All => "All revisions",
        RevisionDisplay::Collated => "Collated script",
        RevisionDisplay::SinceFullDraft => "Since latest full draft",
        RevisionDisplay::None => "None",
    }
}
