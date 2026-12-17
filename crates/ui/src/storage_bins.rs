use crate::writing::{VisibleParagraph, find_para_at_pos};
use crate::{Command, Id, InspectorMode, MultiSelection, ScriptApp, theme};
use egui::{CursorIcon, Key, Pos2, Rect, Sense, Stroke, StrokeKind};
use scrupulous_studio_doc::{StorageBin, StorageBinKind};
use scrupulous_studio_engine::StorageBinEdit;

mod motion;
pub(crate) use motion::StorageBinMotion;
use motion::{LandingDestination, script_caret_rect};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct StorageBinDrag {
    document: Id,
    generation: u64,
    source: StorageBinSource,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StorageBinSource {
    Selection(MultiSelection),
    Card(Id),
}

impl ScriptApp {
    pub(crate) fn storage_bins_active(&self) -> bool {
        self.show_inspector
            && self.inspector_mode() == Some(InspectorMode::Document)
            && self.inspector_tab
                == if self.session.document.kind.is_academic_writing() {
                    3
                } else {
                    4
                }
    }

    fn storage_bin_payload(&self, ctx: &egui::Context) -> Option<StorageBinDrag> {
        egui::DragAndDrop::payload::<StorageBinDrag>(ctx)
            .filter(|drag| {
                drag.document == self.active_document && drag.generation == self.session.generation
            })
            .map(|drag| *drag)
    }

    pub(crate) fn storage_bin_selection_on_press(&self, ui: &egui::Ui) -> Option<MultiSelection> {
        if !self.storage_bins_active()
            || !ui.is_enabled()
            || !ui.input(|i| {
                i.pointer.primary_pressed()
                    && !i.modifiers.shift
                    && !i.modifiers.command
                    && !i.modifiers.ctrl
            })
        {
            return None;
        }
        if self.all_selected {
            let paragraphs = &self.session.document.paragraphs;
            let first = paragraphs.first()?;
            let last = paragraphs.last()?;
            return Some(MultiSelection {
                anchor_id: first.id,
                anchor_char: 0,
                head_id: last.id,
                head_char: last.text.chars().count(),
            });
        }
        self.multi_selection.or_else(|| {
            let (id, a, b) = self.selected_char_range(ui.ctx())?;
            Some(MultiSelection {
                anchor_id: id,
                anchor_char: a,
                head_id: id,
                head_char: b,
            })
        })
    }

    pub(crate) fn capture_storage_bin_press(
        &mut self,
        ui: &egui::Ui,
        paragraphs: &[VisibleParagraph],
        selection: MultiSelection,
    ) {
        let Some(pos) = ui
            .input(|i| i.pointer.press_origin())
            .filter(|pos| ui.clip_rect().contains(*pos))
        else {
            return;
        };
        let doc = &self.session.document;
        let Some((first, a, last, b)) = selection.ordered(doc) else {
            return;
        };
        let (Some(first_idx), Some(last_idx)) = (doc.index(first), doc.index(last)) else {
            return;
        };
        for (id, rect, origin, galley, len) in paragraphs {
            if !rect.contains(pos) {
                continue;
            }
            let Some(index) = doc
                .index(*id)
                .filter(|index| (first_idx..=last_idx).contains(index))
            else {
                continue;
            };
            let start = if index == first_idx { a } else { 0 };
            let end = if index == last_idx { b } else { *len };
            let relative = pos - *origin;
            let nearest = galley.cursor_from_pos(relative).index.0;
            let hit_text = [nearest, nearest.saturating_sub(1)]
                .into_iter()
                .any(|char| {
                    if !(start..end).contains(&char) {
                        return false;
                    }
                    let cursor = egui::text::CCursor::new(char);
                    let left = galley.pos_from_cursor(cursor);
                    let right = galley.pos_from_cursor(egui::text::CCursor::new(char + 1));
                    let max_x = if left.min.y == right.min.y {
                        right.min.x
                    } else {
                        galley.rows[galley.layout_from_cursor(cursor).row]
                            .rect()
                            .right()
                    };
                    Rect::from_min_max(left.min, egui::pos2(max_x, left.max.y))
                        .contains(Pos2::ZERO + relative)
                });
            if hit_text {
                self.storage_bin_press = Some((
                    StorageBinDrag {
                        document: self.active_document,
                        generation: self.session.generation,
                        source: StorageBinSource::Selection(selection),
                    },
                    pos,
                ));
                break;
            }
        }
    }

    pub(crate) fn update_storage_bin_drag(&mut self, ctx: &egui::Context) {
        let Some((drag, origin)) = self.storage_bin_press else {
            return;
        };
        let (down, moved) = ctx.input(|input| {
            let pointer = &input.pointer;
            let down = pointer.primary_down();
            let moved = (down || pointer.primary_released())
                && pointer
                    .interact_pos()
                    .is_some_and(|now| origin.distance(now) > 4.0);
            (down, moved)
        });
        if !self.storage_bins_active()
            || drag.document != self.active_document
            || drag.generation != self.session.generation
            || ctx.input(|i| i.key_pressed(Key::Escape))
        {
            self.storage_bin_press = None;
        } else if moved {
            self.storage_bin_press = None;
            if let StorageBinSource::Selection(selection) = drag.source {
                self.multi_selection = Some(selection);
                self.active_selection = None;
                self.all_selected = false;
                self.completion_active = None;
                self.completion_rect = None;
                self.is_dragging_multi = false;
            }
            self.start_storage_bin_drag(ctx, drag);
        } else if !down {
            self.storage_bin_press = None;
        }
    }

    pub(crate) fn close_storage_bin_editor_on_escape(&mut self, ctx: &egui::Context) {
        if self.storage_bins_active()
            && self.storage_bin_editor.is_some()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            self.storage_bin_editor = None;
        }
    }

    pub(crate) fn storage_bins_panel(&mut self, ui: &mut egui::Ui, palette: theme::Palette) {
        let shelf = ui.available_rect_before_wrap().intersect(ui.clip_rect());
        self.control_rects
            .insert("Storage Bins Shelf".into(), shelf);
        let bins = self.session.document.storage_bins.clone();
        let query = self.storage_bin_search.trim().to_lowercase();
        let visible_bins = bins
            .iter()
            .filter(|bin| {
                let type_matches = self.storage_bin_filter == 0
                    || matches!(
                        (self.storage_bin_filter, bin.kind),
                        (1, StorageBinKind::Snippet)
                            | (2, StorageBinKind::Note)
                            | (3, StorageBinKind::Todo)
                    );
                let content_matches = query.is_empty()
                    || bin.note.to_lowercase().contains(&query)
                    || bin
                        .source_scene
                        .as_deref()
                        .is_some_and(|scene| scene.to_lowercase().contains(&query))
                    || bin
                        .todos
                        .iter()
                        .any(|item| item.text.to_lowercase().contains(&query))
                    || bin
                        .blocks
                        .iter()
                        .any(|block| block.text.to_lowercase().contains(&query));
                type_matches && content_matches
            })
            .cloned()
            .collect::<Vec<_>>();
        let mut card_rects = Vec::with_capacity(bins.len());
        egui::ScrollArea::vertical()
            .id_salt(("storage-bins-shelf", self.active_document))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                egui::Frame::NONE.inner_margin(12).show(ui, |ui| {
                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.horizontal_wrapped(|ui| {
                            let selection = self.selected_storage_bin_range(ui.ctx());
                            if let Some((first, start, last, end)) = selection
                                && ui.small_button("Move selection here").clicked()
                                && self.edit_storage_bins(StorageBinEdit::Store {
                                    start: (first, start),
                                    end: (last, end),
                                    before: None,
                                    copy: false,
                                })
                            {
                                let selected = self.session.selected;
                                let offset = self
                                    .session
                                    .document
                                    .paragraph(selected)
                                    .map_or(0, |p| p.text.chars().count());
                                self.finish_storage_bin_transfer(selected, offset);
                            }
                            if ui.small_button("+ Note").clicked()
                                && self.edit_storage_bins(StorageBinEdit::CreateNote)
                                && let Some(bin) = self.session.document.storage_bins.first()
                            {
                                let key = (self.active_document, bin.id);
                                self.storage_bin_editor = Some(key);
                                ui.ctx().memory_mut(|memory| {
                                    memory
                                        .request_focus(egui::Id::unique(("storage-bin-note", key)))
                                });
                            }
                            if ui.small_button("+ Checklist").clicked() {
                                if self.edit_storage_bins(StorageBinEdit::CreateTodo)
                                    && let Some(bin) = self.session.document.storage_bins.first()
                                {
                                    let key = (self.active_document, bin.id);
                                    ui.ctx().memory_mut(|memory| {
                                        memory.request_focus(egui::Id::unique((
                                            "storage-bin-todo",
                                            key,
                                        )))
                                    });
                                }
                            }
                        });
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                            ui.horizontal_wrapped(|ui| {
                                for (filter, label) in
                                    [(0, "All"), (1, "Snippets"), (2, "Notes"), (3, "To-do")]
                                {
                                    let response = ui.selectable_value(
                                        &mut self.storage_bin_filter,
                                        filter,
                                        label,
                                    );
                                    self.control_rects.insert(
                                        format!("Storage Bins Filter {label}"),
                                        response.rect,
                                    );
                                }
                            });
                        });
                        let search = ui.add(
                            egui::TextEdit::singleline(&mut self.storage_bin_search)
                                .hint_text("Search shelf")
                                .desired_width(ui.available_width()),
                        );
                        self.control_rects
                            .insert("Storage Bins Search".into(), search.rect);
                        ui.add_space(6.0);
                        if visible_bins.is_empty() {
                            let message = if bins.is_empty() {
                                "Nothing shelved yet. Drag text here, or add a note or checklist."
                            } else {
                                "No shelf items match this search."
                            };
                            ui.label(egui::RichText::new(message).small().color(palette.muted));
                        } else {
                            for bin in &visible_bins {
                                let card = self.storage_bin_card(ui, palette, bin);
                                card_rects.push((bin.id, card));
                                ui.add_space(4.0);
                            }
                        }
                    });
                });
            });
        self.locate_storage_bin_card_landing(shelf, &card_rects);

        let (Some(drag), Some(pos)) = (
            self.storage_bin_payload(ui.ctx()),
            ui.ctx().pointer_interact_pos(),
        ) else {
            return;
        };
        if !ui.is_enabled() || !shelf.contains(pos) {
            return;
        }
        let drop_at = card_rects
            .iter()
            .position(|(_, rect)| pos.y < rect.center().y);
        let before = drop_at.map(|i| card_rects[i].0);
        let marker_y = drop_at
            .map(|i| card_rects[i].1.top() - 4.0)
            .or_else(|| card_rects.last().map(|(_, rect)| rect.bottom() + 4.0));
        let painter = ui.painter_at(shelf);
        if let Some(y) = marker_y {
            painter.hline(
                shelf.x_range().shrink(12.0),
                y,
                Stroke::new(2.0, palette.accent),
            );
        } else {
            painter.rect_stroke(
                shelf.shrink(4.0),
                4,
                Stroke::new(1.5, palette.accent),
                StrokeKind::Inside,
            );
        }
        let copy = matches!(drag.source, StorageBinSource::Selection(_))
            && ui.input(|i| {
                i.events
                    .iter()
                    .rev()
                    .find_map(|event| match event {
                        egui::Event::PointerButton {
                            button: egui::PointerButton::Primary,
                            pressed: false,
                            modifiers,
                            ..
                        } => Some(modifiers.alt),
                        _ => None,
                    })
                    .unwrap_or(i.modifiers.alt)
            });
        ui.ctx().set_cursor_icon(if copy {
            CursorIcon::Copy
        } else {
            CursorIcon::Grabbing
        });
        if !ui.input(|i| i.pointer.primary_released()) {
            return;
        }
        egui::DragAndDrop::clear_payload(ui.ctx());
        match drag.source {
            StorageBinSource::Selection(selection) => {
                let Some((first, a, last, b)) = selection.ordered(&self.session.document) else {
                    return;
                };
                let edit = StorageBinEdit::Store {
                    start: (first, a),
                    end: (last, b),
                    before,
                    copy,
                };
                if self.edit_storage_bins(edit) {
                    let new_id = self
                        .session
                        .document
                        .storage_bins
                        .iter()
                        .find(|bin| !bins.iter().any(|old| old.id == bin.id))
                        .map(|bin| bin.id);
                    if let Some(id) = new_id {
                        self.land_storage_bin_preview(ui.ctx(), pos, LandingDestination::Card(id));
                    }
                    if !copy {
                        let id = self.session.selected;
                        self.finish_storage_bin_transfer(id, if id == first { a } else { 0 });
                    }
                }
            }
            StorageBinSource::Card(id) => {
                if self.edit_storage_bins(StorageBinEdit::Reorder { id, before }) {
                    self.land_storage_bin_preview(ui.ctx(), pos, LandingDestination::Card(id));
                }
            }
        }
        ui.ctx().request_repaint();
    }

    fn storage_bin_card(
        &mut self,
        ui: &mut egui::Ui,
        palette: theme::Palette,
        bin: &StorageBin,
    ) -> Rect {
        let key = (self.active_document, bin.id);
        let editing = self.storage_bin_editor == Some(key);
        let card = ui
            .push_id(key, |ui| {
                ui.multiply_opacity(self.storage_bin_card_opacity(ui.ctx(), bin.id));
                egui::Frame::NONE
                    .fill(palette.lane)
                    .stroke(Stroke::new(
                        1.0,
                        if editing {
                            palette.accent
                        } else {
                            palette.line
                        },
                    ))
                    .corner_radius(5)
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            let (handle_rect, handle) = ui.allocate_exact_size(
                                egui::vec2(14.0, 18.0),
                                Sense::click_and_drag(),
                            );
                            for x in [handle_rect.center().x - 2.5, handle_rect.center().x + 2.5] {
                                for y in [
                                    handle_rect.top() + 4.0,
                                    handle_rect.center().y,
                                    handle_rect.bottom() - 4.0,
                                ] {
                                    ui.painter().circle_filled(
                                        egui::pos2(x, y),
                                        1.1,
                                        palette.muted,
                                    );
                                }
                            }
                            self.control_rects
                                .insert(format!("Storage Bin {} Drag Handle", bin.id), handle_rect);
                            let handle = handle.on_hover_cursor(CursorIcon::Grab);
                            if handle.drag_started_by(egui::PointerButton::Primary) {
                                self.start_storage_bin_drag(
                                    ui.ctx(),
                                    StorageBinDrag {
                                        document: self.active_document,
                                        generation: self.session.generation,
                                        source: StorageBinSource::Card(bin.id),
                                    },
                                );
                            }
                            let label = match bin.kind {
                                StorageBinKind::Snippet => "Snippet",
                                StorageBinKind::Note => "Note",
                                StorageBinKind::Todo => "To-do",
                            };
                            ui.add(
                                egui::Label::new(egui::RichText::new(label).small().strong())
                                    .halign(egui::Align::Min),
                            );
                            if let Some(scene) = bin.source_scene.as_deref() {
                                ui.label(
                                    egui::RichText::new(format!("from {scene}"))
                                        .small()
                                        .color(palette.muted),
                                );
                            }
                            if !bin.created_at.is_empty() {
                                ui.label(
                                    egui::RichText::new(&bin.created_at)
                                        .small()
                                        .color(palette.muted),
                                );
                            }
                            if bin.kind == StorageBinKind::Snippet {
                                let insert = ui.small_button("Insert copy");
                                self.control_rects.insert(
                                    format!("Storage Bin {} Insert Copy", bin.id),
                                    insert.rect,
                                );
                                if insert.clicked() {
                                    self.insert_storage_bin_copy(ui.ctx(), bin.id);
                                }
                            }
                            let remove = ui
                                .add(egui::Button::new("×").small())
                                .on_hover_text("Delete card");
                            self.control_rects
                                .insert(format!("Storage Bin {} Delete", bin.id), remove.rect);
                            if remove.clicked()
                                && self.edit_storage_bins(StorageBinEdit::Delete { id: bin.id })
                            {
                                self.storage_bin_editor = None;
                            }
                        });

                        let width = ui.available_width().max(50.0);
                        match bin.kind {
                            StorageBinKind::Snippet if editing => {
                                for (block, content) in bin.blocks.iter().enumerate() {
                                    let mut text = content.text.clone();
                                    let output = egui::TextEdit::multiline(&mut text)
                                        .id(egui::Id::unique(("storage-bin-text", key, block)))
                                        .font(egui::TextStyle::Body)
                                        .align(egui::Align2::LEFT_TOP)
                                        .desired_width(width)
                                        .desired_rows(1)
                                        .show(ui);
                                    output.state.store(ui.ctx(), output.response.id);
                                    self.control_rects.insert(
                                        format!("Storage Bin {} Text {}", bin.id, block),
                                        output.response.rect,
                                    );
                                    if output.response.changed() {
                                        self.edit_storage_bins(StorageBinEdit::SetText {
                                            id: bin.id,
                                            block,
                                            text,
                                        });
                                    }
                                }
                            }
                            StorageBinKind::Snippet => {
                                let text = bin
                                    .blocks
                                    .iter()
                                    .flat_map(|block| {
                                        block.text.chars().chain(std::iter::once('\n'))
                                    })
                                    .take(600)
                                    .collect::<String>();
                                let preview = if text.trim().is_empty() {
                                    "Empty card"
                                } else {
                                    text.trim_end()
                                };
                                let mut job = egui::text::LayoutJob::simple(
                                    preview.into(),
                                    egui::TextStyle::Body.resolve(ui.style()),
                                    palette.ink,
                                    width,
                                );
                                job.wrap.max_rows = 5;
                                let body = ui
                                    .add_sized(
                                        [width, 25.0],
                                        egui::Label::new(job)
                                            .halign(egui::Align::Min)
                                            .wrap()
                                            .sense(Sense::click_and_drag()),
                                    )
                                    .on_hover_cursor(CursorIcon::PointingHand);
                                self.control_rects
                                    .insert(format!("Storage Bin {} Preview", bin.id), body.rect);
                                if body.drag_started_by(egui::PointerButton::Primary) {
                                    self.start_storage_bin_drag(
                                        ui.ctx(),
                                        StorageBinDrag {
                                            document: self.active_document,
                                            generation: self.session.generation,
                                            source: StorageBinSource::Card(bin.id),
                                        },
                                    );
                                }
                                if body.double_clicked() {
                                    self.begin_storage_bin_edit(ui.ctx(), key);
                                }
                            }
                            StorageBinKind::Note => {
                                let mut note = bin.note.clone();
                                let response = ui.add_sized(
                                    [width, 56.0],
                                    egui::TextEdit::multiline(&mut note)
                                        .id(egui::Id::unique(("storage-bin-note", key)))
                                        .hint_text("Write a note…")
                                        .align(egui::Align2::LEFT_TOP)
                                        .desired_width(width),
                                );
                                if response.changed() {
                                    self.edit_storage_bins(StorageBinEdit::SetNote {
                                        id: bin.id,
                                        text: note,
                                    });
                                }
                            }
                            StorageBinKind::Todo => {
                                for (item, todo) in bin.todos.iter().enumerate() {
                                    ui.horizontal(|ui| {
                                        let mut done = todo.done;
                                        if ui.checkbox(&mut done, "").changed() {
                                            self.edit_storage_bins(StorageBinEdit::SetTodoDone {
                                                id: bin.id,
                                                item,
                                                done,
                                            });
                                        }
                                        ui.add(
                                            egui::Label::new(
                                                egui::RichText::new(&todo.text).color(
                                                    if todo.done {
                                                        palette.muted
                                                    } else {
                                                        palette.ink
                                                    },
                                                ),
                                            )
                                            .halign(egui::Align::Min)
                                            .wrap(),
                                        );
                                        if ui.small_button("×").clicked() {
                                            self.edit_storage_bins(
                                                StorageBinEdit::DeleteTodoItem { id: bin.id, item },
                                            );
                                        }
                                    });
                                }
                                ui.horizontal(|ui| {
                                    let mut input = self
                                        .storage_bin_todo_inputs
                                        .remove(&bin.id)
                                        .unwrap_or_default();
                                    let response = ui.add_sized(
                                        [ui.available_width() - 30.0, 24.0],
                                        egui::TextEdit::singleline(&mut input)
                                            .id(egui::Id::unique((
                                                "storage-bin-todo",
                                                (self.active_document, bin.id),
                                            )))
                                            .hint_text("Add checklist item"),
                                    );
                                    let submit = ui.small_button("+").clicked()
                                        || (response.lost_focus()
                                            && ui.input(|i| i.key_pressed(Key::Enter)));
                                    if submit {
                                        let text = input.trim().to_owned();
                                        if !text.is_empty()
                                            && self.edit_storage_bins(StorageBinEdit::AddTodoItem {
                                                id: bin.id,
                                                text,
                                            })
                                        {
                                            input.clear();
                                        }
                                    }
                                    self.storage_bin_todo_inputs.insert(bin.id, input);
                                });
                            }
                        }
                    })
            })
            .inner
            .response
            .rect;
        self.control_rects
            .insert(format!("Storage Bin {} Card", bin.id), card);
        if editing
            && ui.input(|i| {
                i.pointer.primary_pressed()
                    && i.pointer.interact_pos().is_some_and(|p| !card.contains(p))
            })
        {
            self.storage_bin_editor = None;
        }
        card
    }

    fn begin_storage_bin_edit(&mut self, ctx: &egui::Context, key: (Id, Id)) {
        let multi = self.multi_selection.take();
        let active = self.active_selection.take();
        self.all_selected = false;
        for id in [
            Some(self.session.selected),
            active.map(|s| s.0),
            multi.map(|s| s.anchor_id),
            multi.map(|s| s.head_id),
        ]
        .into_iter()
        .flatten()
        {
            let id = egui::Id::unique(("paragraph", id));
            if let Some(mut state) = egui::text_edit::TextEditState::load(ctx, id)
                && let Some(range) = state.cursor.char_range()
            {
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::one(range.primary)));
                state.store(ctx, id);
            }
        }
        self.storage_bin_editor = Some(key);
        ctx.memory_mut(|m| m.request_focus(egui::Id::unique(("storage-bin-text", key, 0))));
        ctx.request_repaint();
    }

    fn insert_storage_bin_copy(&mut self, ctx: &egui::Context, id: Id) {
        let target = self
            .selected_char_range(ctx)
            .map(|(paragraph, start, end)| (paragraph, start.max(end)))
            .or_else(|| {
                let paragraph = self.session.selected;
                self.session
                    .document
                    .paragraph(paragraph)
                    .map(|p| (paragraph, p.text.chars().count()))
            });
        let Some(at) = target else {
            return;
        };
        if self.edit_storage_bins(StorageBinEdit::InsertCopy { id, at }) {
            let selected = self.session.selected;
            let offset = self
                .session
                .document
                .paragraph(selected)
                .map_or(0, |p| p.text.chars().count());
            self.finish_storage_bin_transfer(selected, offset);
        }
        ctx.request_repaint();
    }

    fn selected_storage_bin_range(&self, ctx: &egui::Context) -> Option<(Id, usize, Id, usize)> {
        let doc = &self.session.document;
        if self.all_selected {
            let first = doc.paragraphs.first()?;
            let last = doc.paragraphs.last()?;
            return Some((first.id, 0, last.id, last.text.chars().count()));
        }
        if let Some(selection) = self.multi_selection {
            return selection.ordered(doc);
        }
        self.selected_char_range(ctx)
            .and_then(|(paragraph, start, end)| {
                (start != end).then_some((paragraph, start.min(end), paragraph, start.max(end)))
            })
    }

    pub(crate) fn storage_bin_script_drop(
        &mut self,
        ui: &egui::Ui,
        paragraphs: &[VisibleParagraph],
    ) -> bool {
        self.locate_storage_bin_script_landing(ui.clip_rect(), paragraphs);
        let Some(drag) = self.storage_bin_payload(ui.ctx()) else {
            return false;
        };
        if let StorageBinSource::Card(bin_id) = drag.source
            && self
                .session
                .document
                .storage_bins
                .iter()
                .any(|bin| bin.id == bin_id && bin.kind == StorageBinKind::Snippet)
            && self.storage_bins_active()
            && ui.is_enabled()
            && let Some(pos) = ui
                .ctx()
                .pointer_interact_pos()
                .filter(|pos| ui.clip_rect().contains(*pos))
            && let Some((id, offset)) = find_para_at_pos(pos, paragraphs)
            && self
                .session
                .document
                .paragraph(id)
                .is_some_and(|p| !p.omitted)
        {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
            if let Some(caret) = script_caret_rect(paragraphs, id, offset) {
                ui.painter().vline(
                    caret.min.x,
                    caret.y_range(),
                    Stroke::new(2.0, self.palette().accent),
                );
            }
            if ui.input(|i| i.pointer.primary_released()) {
                egui::DragAndDrop::clear_payload(ui.ctx());
                let doc = &self.session.document;
                let bin = doc.storage_bins.iter().find(|bin| bin.id == bin_id);
                let inline_end = bin.and_then(|bin| match bin.blocks.as_slice() {
                    [block] if bin.starts_inline || bin.ends_inline => {
                        Some(offset + block.text.chars().count())
                    }
                    _ => None,
                });
                let first_joins = bin.is_some_and(|bin| bin.starts_inline) && offset > 0;
                let target_index = doc.index(id);
                if self.edit_storage_bins(StorageBinEdit::Insert {
                    id: bin_id,
                    at: (id, offset),
                }) {
                    // A structural insert either joins the left fragment or starts a new paragraph.
                    let arrival = if inline_end.is_some() || first_joins {
                        Some((id, offset))
                    } else {
                        target_index
                            .and_then(|at| {
                                self.session
                                    .document
                                    .paragraphs
                                    .get(at + usize::from(offset > 0))
                            })
                            .map(|paragraph| (paragraph.id, 0))
                    };
                    if let Some((paragraph, offset)) = arrival {
                        self.land_storage_bin_preview(
                            ui.ctx(),
                            pos,
                            LandingDestination::Script { paragraph, offset },
                        );
                    }
                    let selected = self.session.selected;
                    let end = self
                        .session
                        .document
                        .paragraph(selected)
                        .map_or(0, |p| p.text.chars().count());
                    self.finish_storage_bin_transfer(selected, inline_end.unwrap_or(end));
                }
                ui.ctx().request_repaint();
            }
        }
        true
    }

    fn edit_storage_bins(&mut self, edit: StorageBinEdit) -> bool {
        match self.session.execute(Command::EditStorageBins { edit }) {
            Ok(()) => true,
            Err(error) => {
                self.error = Some(error.to_string());
                false
            }
        }
    }

    fn finish_storage_bin_transfer(&mut self, id: Id, offset: usize) {
        self.all_selected = false;
        self.active_selection = None;
        self.multi_selection = None;
        self.select_nav(id);
        self.pending_cursor = Some((id, offset));
    }
}

#[cfg(test)]
mod tests;
