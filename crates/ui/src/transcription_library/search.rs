use super::{
    FROM_INPUT, ResultRow, SEARCH_INPUT, SearchScope, UNTIL_INPUT, citation_text, highlighted,
    list_row, single_line, stacked_jobs,
};
use crate::{ScriptApp, subtitle_editor::format_timestamp, theme::Palette};
use egui::{FontId, Id, RichText, ScrollArea, Ui, vec2};
use std::ops::Range;

impl ScriptApp {
    pub(super) fn transcription_search_ui(
        &mut self,
        ui: &mut Ui,
        palette: Palette,
        results_height: f32,
        compact: bool,
    ) {
        let state = &mut self.transcription_library;
        let ready = !state.collection.files.is_empty();
        ui.horizontal(|ui| {
            ui.heading(if compact { "Search" } else { "Search Library" });
            if compact && ui.small_button("Show reader").clicked() {
                state.search_open = false;
                state.expand_results = false;
            }
        });
        let submit = ui
            .horizontal(|ui| {
                let input = ui.add(
                    egui::TextEdit::singleline(&mut state.query)
                        .id(Id::unique(SEARCH_INPUT))
                        .hint_text("Word or phrase")
                        .desired_width((ui.available_width() - 76.0).max(50.0)),
                );
                self.control_rects
                    .insert("Transcription Search Query".into(), input.rect);
                if std::mem::take(&mut state.focus_search) {
                    input.request_focus();
                }
                if input.changed() {
                    state.clear_search();
                }
                let enter =
                    input.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                let button = ui.add_enabled(ready, egui::Button::new("Search"));
                self.control_rects
                    .insert("Run Transcription Search".into(), button.rect);
                ready && (enter || button.clicked())
            })
            .inner;
        let mut options_changed = false;
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("transcription-search-scope")
                .selected_text(match state.scope {
                    SearchScope::Library => "Entire library",
                    SearchScope::Filtered => "Filtered files",
                    SearchScope::Current => "Current file",
                })
                .width(126.0)
                .show_ui(ui, |ui| {
                    for (value, label) in [
                        (SearchScope::Library, "Entire library"),
                        (SearchScope::Filtered, "Filtered files"),
                        (SearchScope::Current, "Current file"),
                    ] {
                        options_changed |= ui
                            .selectable_value(&mut state.scope, value, label)
                            .changed();
                    }
                });
            options_changed |= ui
                .checkbox(&mut state.options.match_case, "Match case")
                .changed();
            options_changed |= ui
                .checkbox(&mut state.options.whole_words, "Whole words")
                .changed();
            options_changed |= ui.checkbox(&mut state.options.regex, "Regex").changed();
            let has_time_filters =
                !state.from.trim().is_empty() || !state.until.trim().is_empty() || state.single_cue;
            ui.toggle_value(
                &mut state.advanced_open,
                if has_time_filters {
                    "Time & paragraphs •"
                } else {
                    "Time & paragraphs"
                },
            );
        });
        if state.advanced_open {
            let mut time_changed = false;
            ui.horizontal_wrapped(|ui| {
                for (id, value, hint) in [
                    (FROM_INPUT, &mut state.from, "From time"),
                    (UNTIL_INPUT, &mut state.until, "End time"),
                ] {
                    let input = ui
                        .add(
                            egui::TextEdit::singleline(value)
                                .id(Id::unique(id))
                                .hint_text(hint)
                                .desired_width(90.0),
                        )
                        .on_hover_text("Enter seconds, M:SS, or H:MM:SS.mmm");
                    time_changed |= input.changed();
                    options_changed |=
                        input.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
                }
                options_changed |= ui
                    .checkbox(&mut state.single_cue, "Stay within each paragraph or cue")
                    .changed();
            });
            if time_changed {
                state.clear_search();
            }
        }
        if submit || (ready && options_changed && !state.query.trim().is_empty()) {
            state.search();
        }
        if !ready {
            ui.label("Choose a folder to search its documents and transcriptions.");
        } else if let Some(error) = &state.search_error {
            ui.colored_label(ui.visuals().error_fg_color, error);
        } else if state.searched {
            let count = state.hits.len();
            let mut action = None;
            ui.horizontal_wrapped(|ui| {
                if count == 0 {
                    ui.label("No matches found");
                    return;
                }
                let files = state.matching_files;
                let matches = if count == 1 { "match" } else { "matches" };
                let files_label = if files == 1 { "file" } else { "files" };
                ui.label(
                    RichText::new(format!("{count} {matches} in {files} {files_label}")).strong(),
                );
                if ui
                    .small_button("Previous")
                    .on_hover_text("Previous match (Shift + Cmd/Ctrl + G)")
                    .clicked()
                {
                    action = Some(true);
                }
                if ui
                    .small_button("Next")
                    .on_hover_text("Next match (Cmd/Ctrl + G)")
                    .clicked()
                {
                    action = Some(false);
                }
                if let Some(active) = state.active_hit {
                    ui.label(
                        RichText::new(format!("{} / {count}", active + 1)).color(palette.muted),
                    );
                }
                if !compact {
                    let expand = ui.small_button(if state.expand_results {
                        "Show reader"
                    } else {
                        "Expand results"
                    });
                    self.control_rects
                        .insert("Expand Transcription Results".into(), expand.rect);
                    if expand.clicked() {
                        state.expand_results = !state.expand_results;
                    }
                }
            });
            if let Some(previous) = action {
                state.step_match(previous);
                if compact {
                    state.search_open = false;
                }
            }
            // Reserve room for the reader header, its tools and at least one cue.
            let results_height = if compact || state.expand_results {
                ui.available_height().max(46.0)
            } else {
                results_height.min((ui.available_height() - 198.0).max(85.0))
            };
            let mut area = ScrollArea::vertical()
                .id_salt(("transcription-matches", state.search_revision))
                .max_height(results_height)
                .min_scrolled_height(0.0)
                .auto_shrink([false, true]);
            if std::mem::take(&mut state.scroll_results)
                && let Some(row) = state.active_hit.and_then(|index| state.hit_rows.get(index))
            {
                let stride = 40.0 + ui.spacing().item_spacing.y;
                area = area.vertical_scroll_offset(
                    (*row as f32 * stride - results_height * 0.35).max(0.0),
                );
            }
            let mut clicked = None;
            area.show_rows(ui, 40.0, state.grouped_results.len(), |ui, rows| {
                for row in rows {
                    let index = match state.grouped_results[row] {
                        ResultRow::File { index, matches } => {
                            let file = &state.collection.files[index];
                            let (rect, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 40.0),
                                egui::Sense::hover(),
                            );
                            ui.painter().rect_filled(rect, 0, palette.lane);
                            let summary = format!("{}  ·  {matches}", file.path.display());
                            let width = (rect.width() - 14.0).max(1.0);
                            let title = single_line(
                                ui,
                                egui::text::LayoutJob::simple_singleline(
                                    summary,
                                    FontId::proportional(12.0),
                                    palette.ink,
                                ),
                                width,
                            );
                            let position = egui::pos2(
                                rect.left() + 7.0,
                                rect.center().y - title.size().y * 0.5,
                            );
                            ui.painter().galley(position, title, palette.ink);
                            continue;
                        }
                        ResultRow::Hit(index) => index,
                    };
                    let hit = &state.hits[index];
                    let file = &state.collection.files[hit.transcription];
                    let time = hit.time_range(&state.collection);
                    let caption = if file.has_timing() {
                        format!(
                            "{} – {}",
                            format_timestamp(time.start),
                            format_timestamp(time.end)
                        )
                    } else {
                        let first = file.cues()[hit.first_cue].start_ms + 1;
                        let last = file.cues()[hit.last_cue].start_ms + 1;
                        if first == last {
                            format!("Paragraph {first}")
                        } else {
                            format!("Paragraphs {first}–{last}")
                        }
                    };
                    let (full_context, full_range) = hit.context(&state.collection);
                    let (context, range) = excerpt(full_context, full_range.clone());
                    let label = stacked_jobs(
                        ui,
                        highlighted(context, Some(range), 13.0, palette),
                        &caption,
                        palette,
                    );
                    let response = list_row(ui, 40.0, state.active_hit == Some(index), label)
                        .on_hover_text(file.path.to_string_lossy());
                    response.context_menu(|ui| {
                        let quote = &full_context[full_range];
                        for (label, citation) in
                            [("Copy matched text", false), ("Copy match citation", true)]
                        {
                            if ui.button(label).clicked() {
                                ui.ctx().copy_text(if citation {
                                    citation_text(file, time.clone(), quote)
                                } else {
                                    quote.to_owned()
                                });
                                state.status = Some(if file.has_timing() {
                                    format!("Copied match at {}", format_timestamp(time.start))
                                } else {
                                    format!("Copied match in {caption}")
                                });
                                ui.close();
                            }
                        }
                    });
                    self.control_rects.insert(
                        format!("Transcription Search Result {index}"),
                        response.rect,
                    );
                    if response.clicked() {
                        clicked = Some(index);
                    }
                }
            });
            if let Some(index) = clicked {
                state.show_match(index);
                if compact {
                    state.search_open = false;
                }
            }
        }
    }
}

fn excerpt(text: &str, range: Range<usize>) -> (&str, Range<usize>) {
    let start = text[..range.start]
        .char_indices()
        .rev()
        .nth(24)
        .map_or(0, |(index, _)| index);
    let end = text[range.start..]
        .char_indices()
        .nth(120)
        .map_or(text.len(), |(index, _)| range.start + index);
    (
        &text[start..end],
        range.start - start..range.end.min(end) - start,
    )
}
