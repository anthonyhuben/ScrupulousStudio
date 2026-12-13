use super::{
    COMPACT_READER_HEIGHT, COMPACT_READER_WIDTH, JUMP_INPUT, PICK_FOLDER, ReaderLayout,
    cue_citation, duration_label, extension, file_name, highlighted,
};
use crate::{FileAction, ScriptApp, subtitle_editor::format_timestamp};
use egui::{Align, FontId, Frame, Id, Layout, Rect, RichText, ScrollArea, Stroke, Ui, vec2};

impl ScriptApp {
    pub(crate) fn transcription_library_view(&mut self, ui: &mut Ui) {
        let palette = self.palette();
        let state = &mut self.transcription_library;
        if state.loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Reading library files…");
            });
        }
        if let Some(error) = &state.error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        if !state.collection.issues.is_empty() {
            egui::CollapsingHeader::new(format!(
                "{} items could not be read",
                state.collection.issues.len()
            ))
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .id_salt("transcription-issues")
                    .max_height(90.0)
                    .show(ui, |ui| {
                        for issue in &state.collection.issues {
                            ui.label(issue);
                        }
                    });
            });
        }
        let compact = ui.available_width() < COMPACT_READER_WIDTH
            || ui.available_height() < COMPACT_READER_HEIGHT;
        if state.search_open {
            let results_height = (ui.available_height() * 0.32).clamp(64.0, 275.0);
            Frame::NONE
                .fill(palette.chrome)
                .stroke(Stroke::new(1.0, palette.line))
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    self.transcription_search_ui(ui, palette, results_height, compact);
                });
            ui.add_space(8.0);
        }

        let state = &mut self.transcription_library;
        if state.search_open && (compact || (state.expand_results && state.has_results())) {
            return;
        }
        let Some(file) = state.collection.files.get(state.selected) else {
            if state.loading {
                return;
            }
            ui.label(if state.folder.is_some() {
                "This folder contains no readable files."
            } else {
                "Choose a folder to read and search its documents and transcriptions."
            });
            let choose = ui.button(PICK_FOLDER);
            self.control_rects
                .insert("Choose Library Folder".into(), choose.rect);
            if choose.clicked() {
                self.file_action = Some(FileAction::OpenTranscriptionFolder);
            }
            return;
        };
        let path = file.path.to_string_lossy();
        ui.add(egui::Label::new(RichText::new(file_name(file)).size(23.0).strong()).truncate())
            .on_hover_text(path.as_ref());
        let summary = if file.has_timing() {
            format!(
                "{} cues  ·  {}  ·  {}",
                file.cues().len(),
                duration_label(file.duration_ms()),
                extension(file).to_uppercase(),
            )
        } else {
            format!(
                "{} paragraphs  ·  {}",
                file.cues().len(),
                extension(file).to_uppercase(),
            )
        };
        ui.add(egui::Label::new(RichText::new(summary).color(palette.muted)).truncate());
        ui.add_space(4.0);
        let mut bookmark = None;
        let mut jump = false;
        let mut zoom = 0;
        ui.horizontal_wrapped(|ui| {
            if file.has_timing() {
                let input = ui
                    .add(
                        egui::TextEdit::singleline(&mut state.jump_input)
                            .id(Id::unique(JUMP_INPUT))
                            .hint_text("Go to time")
                            .desired_width(103.0),
                    )
                    .on_hover_text("Enter seconds, M:SS, or H:MM:SS.mmm");
                self.control_rects
                    .insert("Transcription Go to Time".into(), input.rect);
                if input.changed() {
                    state.jump_error = false;
                }
                let go = ui.button("Go");
                self.control_rects
                    .insert("Jump to Transcription Time".into(), go.rect);
                jump = go.clicked()
                    || (input.lost_focus()
                        && ui.input(|input| input.key_pressed(egui::Key::Enter)));
                ui.separator();
            }
            for (label, change, enabled, tooltip) in [
                ("A−", -1, state.reader_font_step > -2, "Smaller reader text"),
                ("A+", 1, state.reader_font_step < 5, "Larger reader text"),
            ] {
                if ui
                    .add_enabled(enabled, egui::Button::new(label))
                    .on_hover_text(tooltip)
                    .clicked()
                {
                    zoom = change;
                }
            }
            if let Some(index) = state.selected_cue {
                let marked = state
                    .bookmark_cues
                    .binary_search(&(state.selected, index))
                    .is_ok();
                let mark = ui.button(match (marked, file.has_timing()) {
                    (true, _) => "Remove bookmark",
                    (false, true) => "Bookmark cue",
                    (false, false) => "Bookmark paragraph",
                });
                self.control_rects
                    .insert("Bookmark Selected Library Item".into(), mark.rect);
                if mark.clicked() {
                    bookmark = Some(index);
                }
                let cue = &file.cues()[index];
                let copy = ui
                    .button("Copy citation")
                    .on_hover_text("Copy the file path, position, and text");
                self.control_rects
                    .insert("Copy Library Citation".into(), copy.rect);
                if copy.clicked() {
                    ui.ctx().copy_text(cue_citation(file, index));
                    state.status = Some(if file.has_timing() {
                        format!("Copied cue at {}", format_timestamp(cue.start_ms))
                    } else {
                        format!("Copied paragraph {}", cue.start_ms + 1)
                    });
                }
            }
        });
        if jump {
            state.jump_to_time();
        }
        if let Some(index) = bookmark {
            state.toggle_bookmark(index);
        }
        if zoom != 0 {
            state.reader_font_step += zoom;
            state.jump = state.selected_cue;
        }
        if state.jump_error {
            ui.colored_label(
                ui.visuals().error_fg_color,
                "Enter a time such as 90, 1:30, or 0:01:30.500.",
            );
        }
        ui.separator();

        let file = &state.collection.files[state.selected];
        // Measure wrapped rows so the reader can jump to any cue and paint only visible rows.
        let mut area = ScrollArea::vertical()
            .id_salt(("transcription-reader", state.revision, state.selected))
            .auto_shrink([false, false]);
        let width = (ui.available_width() - 16.0).max(1.0);
        let font_size = 15.0 + f32::from(state.reader_font_step) * 2.0;
        let text_width = (width - 20.0).max(1.0);
        if state
            .reader_layout
            .as_ref()
            .is_none_or(|layout| layout.width != width || layout.font_size != font_size)
        {
            let mut offsets = Vec::with_capacity(file.cues().len() + 1);
            offsets.push(0.0);
            let mut y = 0.0;
            for cue in file.cues() {
                let text = ui.painter().layout(
                    cue.text.clone(),
                    FontId::proportional(font_size),
                    palette.ink,
                    text_width,
                );
                y += text.size().y + 30.0;
                offsets.push(y);
            }
            state.reader_layout = Some(ReaderLayout {
                width,
                font_size,
                offsets,
            });
        }
        let Some(layout) = &state.reader_layout else {
            return;
        };
        let offsets = &layout.offsets;
        if let Some(cue) = state.jump.take() {
            area = area.vertical_scroll_offset(offsets[cue]);
        }
        let hit = state.active_hit.and_then(|index| state.hits.get(index));
        let mut clicked = None;
        let mut toggled_bookmark = None;
        let mut copied = None;
        area.show_viewport(ui, |ui, viewport| {
            let total_height = offsets[file.cues().len()];
            ui.set_height(total_height);
            let origin = ui.max_rect().left_top();
            let first = offsets
                .partition_point(|y| *y <= viewport.min.y)
                .saturating_sub(1);
            let end = offsets
                .partition_point(|y| *y < viewport.max.y)
                .min(file.cues().len());
            for index in first..end {
                let cue = &file.cues()[index];
                let row = Rect::from_min_size(
                    origin + vec2(0.0, offsets[index]),
                    vec2(width, offsets[index + 1] - offsets[index] - 3.0),
                );
                self.control_rects
                    .insert(format!("Transcription Cue {index}"), row);
                let matched = hit.and_then(|hit| hit.cue_match(&state.collection, index));
                let active = state.selected_cue == Some(index);
                let selected_row = active || matched.is_some();
                let light_selection = selected_row && palette.selection.intensity() > 0.5;
                let response = ui.interact(
                    row,
                    ui.scope_id().with(("cue", index)),
                    egui::Sense::click(),
                );
                response.widget_info(|| {
                    egui::WidgetInfo::selected(
                        egui::Role::Button,
                        ui.is_enabled(),
                        active,
                        &cue.text,
                    )
                });
                if response.clicked() {
                    clicked = Some(index);
                }
                let marked = state
                    .bookmark_cues
                    .binary_search(&(state.selected, index))
                    .is_ok();
                response.context_menu(|ui| {
                    for (label, citation) in [("Copy text", false), ("Copy citation", true)] {
                        if ui.button(label).clicked() {
                            ui.ctx().copy_text(if citation {
                                cue_citation(file, index)
                            } else {
                                cue.text.clone()
                            });
                            copied = Some(if file.has_timing() {
                                format!("Copied cue at {}", format_timestamp(cue.start_ms))
                            } else {
                                format!("Copied paragraph {}", cue.start_ms + 1)
                            });
                            ui.close();
                        }
                    }
                    if ui
                        .button(match (marked, file.has_timing()) {
                            (true, _) => "Remove bookmark",
                            (false, true) => "Bookmark cue",
                            (false, false) => "Bookmark paragraph",
                        })
                        .clicked()
                    {
                        toggled_bookmark = Some(index);
                        ui.close();
                    }
                });
                if selected_row || response.hovered() {
                    let color = if selected_row {
                        palette.selection
                    } else {
                        palette.lane
                    };
                    ui.painter().rect_filled(row, 0, color);
                }
                if active || marked {
                    ui.painter()
                        .vline(row.left(), row.y_range(), Stroke::new(2.0, palette.accent));
                }
                ui.painter()
                    .hline(row.x_range(), row.bottom(), Stroke::new(1.0, palette.line));
                let mut cue_ui = ui.new_child(
                    egui::UiBuilder::new()
                        .id_salt(index)
                        .max_rect(row.shrink2(vec2(10.0, 0.0)))
                        .layout(Layout::top_down(Align::Min)),
                );
                cue_ui.spacing_mut().item_spacing.y = 2.0;
                // Let the cue row receive clicks on its timestamp and text.
                let position = if file.has_timing() {
                    format!(
                        "{} – {}",
                        format_timestamp(cue.start_ms),
                        format_timestamp(cue.end_ms)
                    )
                } else {
                    format!("Paragraph {}", cue.start_ms + 1)
                };
                let position_color = if light_selection {
                    egui::Color32::BLACK
                } else {
                    palette.muted
                };
                cue_ui.add(
                    egui::Label::new(
                        RichText::new(format!(
                            "{position}{}",
                            if marked { "  ·  Bookmarked" } else { "" }
                        ))
                        .font(FontId::monospace(11.0))
                        .color(position_color),
                    )
                    .selectable(false),
                );
                let mut text_palette = palette;
                if light_selection {
                    text_palette.ink = egui::Color32::BLACK;
                }
                let mut dialogue = highlighted(&cue.text, matched, font_size, text_palette);
                dialogue.wrap.max_width = text_width;
                cue_ui.add(egui::Label::new(ui.painter().layout_job(dialogue)).selectable(false));
            }
        });
        if let Some(index) = clicked {
            state.active_hit = None;
            state.select_cue(index, false);
        }
        if let Some(index) = toggled_bookmark {
            state.toggle_bookmark(index);
        }
        if let Some(message) = copied {
            state.status = Some(message);
        }
    }
}
