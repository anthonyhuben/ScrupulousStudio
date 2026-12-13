use super::{
    FILTER_INPUT, FileOrder, SearchScope, duration_label, file_name, list_row, stacked_label,
};
use crate::{ScriptApp, subtitle_editor::format_timestamp};
use egui::{Frame, Id, RichText, ScrollArea, Stroke, Ui};

impl ScriptApp {
    pub(crate) fn transcription_inspector(&mut self, ui: &mut Ui) {
        let palette = self.palette();
        let rect = ui.max_rect();
        self.control_rects.insert("Inspector Panel".into(), rect);
        ui.painter().line_segment(
            [rect.left_top(), rect.left_bottom()],
            Stroke::new(1.0, palette.line),
        );
        Frame::NONE
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                let state = &mut self.transcription_library;
                let count = state.collection.files.len();
                crate::inspector::section_header(
                    ui,
                    "Library",
                    Some(&count.to_string()),
                    palette,
                    palette.accent,
                );
                if let Some(folder) = &state.folder {
                    let name = std::path::Path::new(folder)
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or(folder);
                    ui.add(egui::Label::new(RichText::new(name).strong()).truncate())
                        .on_hover_text(folder);
                }
                if count == 0 {
                    ui.label(if state.loading {
                        "Reading folder…"
                    } else {
                        "No files loaded"
                    });
                    return;
                }
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut state.bookmark_tab, false, "Files");
                    let bookmarks = ui.selectable_value(
                        &mut state.bookmark_tab,
                        true,
                        format!("Bookmarks ({})", state.bookmark_cues.len()),
                    );
                    self.control_rects
                        .insert("Transcription Bookmarks".into(), bookmarks.rect);
                });
                ui.add_space(4.0);
                if state.bookmark_tab {
                    state.reveal_file = false;
                    let mut target = None;
                    if state.bookmark_cues.is_empty() {
                        ui.label("Select a paragraph or cue in the reader to bookmark it.");
                    }
                    ScrollArea::vertical()
                        .id_salt(("transcription-bookmarks", state.revision))
                        .auto_shrink([false, false])
                        .show_rows(ui, 46.0, state.bookmark_cues.len(), |ui, rows| {
                            for row in rows {
                                let (file, cue) = state.bookmark_cues[row];
                                let transcription = &state.collection.files[file];
                                let caption = &transcription.cues()[cue];
                                let position = if transcription.has_timing() {
                                    format_timestamp(caption.start_ms)
                                } else {
                                    format!("Paragraph {}", caption.start_ms + 1)
                                };
                                let subtitle =
                                    format!("{position}  ·  {}", file_name(transcription));
                                let label = stacked_label(ui, &caption.text, &subtitle, palette);
                                let response = list_row(
                                    ui,
                                    46.0,
                                    file == state.selected && state.selected_cue == Some(cue),
                                    label,
                                )
                                .on_hover_text(&caption.text);
                                self.control_rects
                                    .insert(format!("Transcription Bookmark {row}"), response.rect);
                                if response.clicked() {
                                    target = Some((file, cue));
                                }
                            }
                        });
                    if let Some((file, cue)) = target {
                        state.select(file);
                        state.active_hit = None;
                        state.select_cue(cue, true);
                    }
                    return;
                }

                let filter = ui.add(
                    egui::TextEdit::singleline(&mut state.filter)
                        .id(Id::unique(FILTER_INPUT))
                        .hint_text("Filter by filename or path")
                        .desired_width(f32::INFINITY),
                );
                self.control_rects
                    .insert("Filter Library Files".into(), filter.rect);
                let mut changed = filter.changed();
                if !state.subfolders.is_empty() {
                    changed |= facet_picker(
                        ui,
                        "transcription-folder-filter",
                        "All folders",
                        &mut state.subfolder,
                        &state.subfolders,
                    );
                }
                let previous_order = state.file_order;
                ui.horizontal_wrapped(|ui| {
                    changed |= facet_picker(
                        ui,
                        "transcription-format-filter",
                        "All formats",
                        &mut state.format,
                        &state.formats,
                    );
                    egui::ComboBox::from_id_salt("transcription-sort")
                        .selected_text(match state.file_order {
                            FileOrder::Path => "By path",
                            FileOrder::Duration => "By length",
                            FileOrder::CueCount => "Most text",
                        })
                        .width(91.0)
                        .show_ui(ui, |ui| {
                            for (value, label) in [
                                (FileOrder::Path, "By path"),
                                (FileOrder::Duration, "By length"),
                                (FileOrder::CueCount, "Most text"),
                            ] {
                                ui.selectable_value(&mut state.file_order, value, label);
                            }
                        });
                });
                if changed || state.file_order != previous_order {
                    state.rebuild_file_list();
                    if state.scope == SearchScope::Filtered && state.searched {
                        state.search();
                    }
                }
                let visible = state.visible_files.len();
                let filters_active = !state.filter.is_empty()
                    || !state.subfolder.is_empty()
                    || !state.format.is_empty();
                if filters_active {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(format!("{visible} of {count} files"))
                                .color(palette.muted),
                        );
                        if ui.small_button("Clear filters").clicked() {
                            changed = true;
                            state.filter.clear();
                            state.subfolder.clear();
                            state.format.clear();
                            state.rebuild_file_list();
                            if state.scope == SearchScope::Filtered && state.searched {
                                state.search();
                            }
                        }
                    });
                }
                if state.visible_files.is_empty() {
                    ui.label("No files match these filters.");
                }
                ui.add_space(4.0);
                let mut area = ScrollArea::vertical()
                    .id_salt(("transcription-files", state.revision))
                    .auto_shrink([false, false]);
                if std::mem::take(&mut state.reveal_file)
                    && let Some(row) = state
                        .visible_files
                        .iter()
                        .position(|&file| file == state.selected)
                {
                    let stride = 46.0 + ui.spacing().item_spacing.y;
                    area = area.vertical_scroll_offset(
                        (row as f32 * stride - ui.available_height() * 0.35).max(0.0),
                    );
                } else if changed || state.file_order != previous_order {
                    area = area.vertical_scroll_offset(0.0);
                }
                let selected = area
                    .show_rows(ui, 46.0, state.visible_files.len(), |ui, rows| {
                        let mut selected = None;
                        for row in rows {
                            let index = state.visible_files[row];
                            let file = &state.collection.files[index];
                            let parent = file
                                .path
                                .parent()
                                .filter(|path| !path.as_os_str().is_empty());
                            let summary = if file.has_timing() {
                                format!(
                                    "{}  ·  {} cues",
                                    duration_label(file.duration_ms()),
                                    file.cues().len()
                                )
                            } else {
                                format!("{} paragraphs", file.cues().len())
                            };
                            let detail = parent.map_or(summary.clone(), |path| {
                                format!("{}  ·  {summary}", path.display())
                            });
                            let label = stacked_label(ui, &file_name(file), &detail, palette);
                            let response = list_row(ui, 46.0, index == state.selected, label)
                                .on_hover_text(file.path.to_string_lossy());
                            self.control_rects
                                .insert(format!("Transcription {index}"), response.rect);
                            if response.clicked() {
                                selected = Some(index);
                            }
                        }
                        selected
                    })
                    .inner;
                if let Some(index) = selected {
                    state.select(index);
                }
            });
    }
}

fn facet_picker(
    ui: &mut Ui,
    id: &str,
    all: &str,
    selected: &mut String,
    choices: &[String],
) -> bool {
    let mut changed = false;
    egui::ComboBox::from_id_salt(id)
        .selected_text(if selected.is_empty() {
            all
        } else {
            selected.as_str()
        })
        .width(90.0)
        .show_ui(ui, |ui| {
            changed |= ui.selectable_value(selected, String::new(), all).changed();
            for choice in choices {
                changed |= ui
                    .selectable_value(selected, choice.clone(), choice)
                    .changed();
            }
        });
    changed
}
