use crate::{FileAction, IndexCardMode, MenuAction, ScriptApp, View, icons::Icon};
use egui::{Align, Frame, Layout, Rect, RichText, ScrollArea, Stroke, Ui, vec2};
use scrupulous_studio_doc::{Element, Id, Paragraph, SubtitleTiming};
use scrupulous_studio_engine::Command;

const DEFAULT_DURATION_MS: u64 = 2_500;
const CUE_GAP_MS: u64 = 200;
const NUDGE_MS: u64 = 100;
const SHIFT_MS: u64 = 500;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubtitleTranscriptionCue {
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

impl ScriptApp {
    pub(crate) fn subtitle_transcription_supported(&self) -> bool {
        self.subtitle_transcription_available && self.view == View::SubtitleEditor
    }

    pub fn append_transcription_cues(
        &mut self,
        cues: &[SubtitleTranscriptionCue],
    ) -> Result<(), String> {
        if self.view != View::SubtitleEditor {
            return Err("Open Subtitle Editor before adding a transcript.".into());
        }
        let cues: Vec<_> = cues
            .iter()
            .filter(|cue| !cue.text.trim().is_empty() && cue.end_ms > cue.start_ms)
            .cloned()
            .collect();
        if cues.is_empty() {
            return Err("The transcript has no timed subtitle cues to add.".into());
        }

        let dialogue: Vec<_> = self
            .session
            .document
            .paragraphs
            .iter()
            .filter(|paragraph| paragraph.kind == Element::Dialogue)
            .cloned()
            .collect();
        let empty_starter = (dialogue.len() == 1
            && self.session.document.paragraphs.len() == 1
            && dialogue[0].text.trim().is_empty())
        .then(|| dialogue[0].clone());
        let last_existing_end = dialogue
            .iter()
            .filter(|paragraph| {
                empty_starter
                    .as_ref()
                    .is_none_or(|starter| starter.id != paragraph.id)
            })
            .filter_map(|paragraph| paragraph.subtitle_timing.map(|timing| timing.end_ms))
            .max();
        let base_offset = last_existing_end.map_or(0, |end| {
            end.saturating_add(CUE_GAP_MS)
                .saturating_sub(cues[0].start_ms)
        });
        let mut after = self
            .session
            .document
            .paragraphs
            .last()
            .map(|paragraph| paragraph.id);
        let mut first = 0;
        let mut commands = Vec::new();

        if let Some(starter) = empty_starter {
            let cue = &cues[0];
            let start_ms = cue.start_ms.saturating_add(base_offset);
            let end_ms = cue
                .end_ms
                .saturating_add(base_offset)
                .max(start_ms.saturating_add(1));
            commands.push(Command::SetText {
                id: starter.id,
                text: cue.text.trim().to_owned(),
            });
            commands.push(Command::SetSubtitleTiming {
                id: starter.id,
                timing: Some(SubtitleTiming { start_ms, end_ms }),
            });
            after = Some(starter.id);
            first = 1;
        }

        for cue in cues.iter().skip(first).rev() {
            let start_ms = cue.start_ms.saturating_add(base_offset);
            let end_ms = cue
                .end_ms
                .saturating_add(base_offset)
                .max(start_ms.saturating_add(1));
            commands.push(Command::InsertSubtitleCue {
                after,
                start_ms,
                end_ms,
                text: cue.text.trim().to_owned(),
            });
        }
        self.session
            .execute_batch(commands)
            .map_err(|error| error.to_string())?;
        self.all_selected = false;
        self.active_selection = None;
        self.multi_selection = None;
        self.select(self.session.selected);
        self.status = format!("Added {} transcript cues", cues.len());
        Ok(())
    }

    pub(crate) fn begin_subtitle_track_rename(&mut self, ctx: &egui::Context) {
        self.view = View::SubtitleEditor;
        let popup = egui::Id::unique(("rename-subtitle-track", self.active_document));
        ctx.data_mut(|data| {
            data.insert_temp(
                popup.with("draft"),
                self.session.document.title_page.title.clone(),
            );
            data.insert_temp(popup.with("focus"), true);
        });
        egui::Popup::open_id(ctx, popup);
    }

    fn subtitle_track_heading(&mut self, ui: &mut Ui) {
        let palette = self.palette();
        let title = self.session.document.title_page.title.clone();
        let enabled = self
            .menu_action_state(MenuAction::View(View::SubtitleEditor), ui.ctx())
            .enabled;
        let heading = ui
            .add_enabled(
                enabled,
                egui::Button::new(RichText::new(&title).size(27.0).color(palette.paper_ink))
                    .frame(false),
            )
            .on_hover_text("Rename subtitle track…");
        self.control_rects
            .insert("Subtitle Track Name".into(), heading.rect);
        let popup = egui::Id::unique(("rename-subtitle-track", self.active_document));
        if heading.clicked() {
            ui.ctx().data_mut(|data| {
                data.insert_temp(popup.with("draft"), title.clone());
                data.insert_temp(popup.with("focus"), true);
            });
        }
        egui::Popup::menu(&heading).id(popup).show(|ui| {
            ui.strong("Subtitle track name");
            let mut name = ui
                .ctx()
                .data_mut(|data| data.get_temp::<String>(popup.with("draft")))
                .unwrap_or_else(|| title.clone());
            let mut input = egui::TextEdit::singleline(&mut name)
                .id(popup.with("input"))
                .desired_width(260.0)
                .show(ui);
            self.control_rects
                .insert("Subtitle Track Name Input".into(), input.response.rect);
            if ui
                .ctx()
                .data_mut(|data| data.remove_temp::<bool>(popup.with("focus")))
                .unwrap_or(false)
            {
                input.response.request_focus();
                input
                    .state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(name.chars().count()),
                    )));
                input.state.store(ui.ctx(), input.response.id);
            }
            ui.ctx()
                .data_mut(|data| data.insert_temp(popup.with("draft"), name.clone()));
            ui.horizontal(|ui| {
                let rename = ui.add_enabled(
                    enabled && !name.trim().is_empty(),
                    egui::Button::new("Rename"),
                );
                self.control_rects
                    .insert("Rename Subtitle Track".into(), rename.rect);
                let enter = input.response.lost_focus()
                    && ui.input(|input| input.key_pressed(egui::Key::Enter));
                if enabled && !name.trim().is_empty() && (rename.clicked() || enter) {
                    let mut page = self.session.document.title_page.clone();
                    page.title = name.trim().to_string();
                    self.command(Command::SetTitle {
                        title: page,
                        include: self.session.document.include_title_page,
                    });
                    ui.close();
                }
                let cancel = ui.button("Cancel");
                self.control_rects
                    .insert("Cancel Subtitle Track Rename".into(), cancel.rect);
                if cancel.clicked() || ui.input(|input| input.key_pressed(egui::Key::Escape)) {
                    ui.close();
                }
            });
        });
    }

    pub(crate) fn subtitle_toolbar(&mut self, ui: &mut Ui) {
        let palette = self.palette();
        crate::theme::apply_workspace_accent(ui.visuals_mut(), palette);
        let cues: Vec<Paragraph> = self
            .session
            .document
            .paragraphs
            .iter()
            .filter(|cue| cue.kind == Element::Dialogue)
            .cloned()
            .collect();
        let selected = cues.iter().find(|cue| cue.id == self.session.selected);
        let can_merge = cues
            .iter()
            .position(|cue| cue.id == self.session.selected)
            .is_some_and(|index| index + 1 < cues.len());
        let has_timing = cues.iter().any(|cue| cue.subtitle_timing.is_some());
        let can_split = selected.is_some_and(|cue| {
            cue.text.trim().chars().count() > 1
                && cue
                    .subtitle_timing
                    .is_some_and(|timing| timing.end_ms.saturating_sub(timing.start_ms) >= 2)
        });
        let groups = [
            vec![
                (
                    "Add Cue",
                    Icon::CueAdd,
                    true,
                    "Add a subtitle cue after the selected cue",
                ),
                (
                    "Duplicate Cue",
                    Icon::CueDuplicate,
                    selected.is_some(),
                    "Duplicate the selected subtitle cue",
                ),
                (
                    "Split Cue",
                    Icon::CueSplit,
                    can_split,
                    "Split the selected cue's text and duration in half",
                ),
                (
                    "Merge Next Cue",
                    Icon::CueMerge,
                    can_merge,
                    "Merge the selected cue with the next cue",
                ),
                (
                    "Delete Cue",
                    Icon::Delete,
                    selected.is_some(),
                    "Delete the selected subtitle cue",
                ),
            ],
            vec![
                (
                    "Nudge Cue Earlier",
                    Icon::CueEarlier,
                    selected.is_some(),
                    "Move the selected cue 100 ms earlier",
                ),
                (
                    "Nudge Cue Later",
                    Icon::CueLater,
                    selected.is_some(),
                    "Move the selected cue 100 ms later",
                ),
                (
                    "Shift All Earlier",
                    Icon::CuesEarlier,
                    has_timing,
                    "Shift all timed cues 500 ms earlier",
                ),
                (
                    "Shift All Later",
                    Icon::CuesLater,
                    has_timing,
                    "Shift all timed cues 500 ms later",
                ),
            ],
            vec![
                (
                    "Normalize Cue Order",
                    Icon::CueOrder,
                    cues.len() > 1,
                    "Sort subtitle cues by their start time",
                ),
                (
                    "Fix Cue Overlaps",
                    Icon::CueFixOverlaps,
                    has_timing && cues.len() > 1,
                    "Resolve overlapping subtitle timings",
                ),
            ],
        ];
        let width = ui.available_width();
        let compact = width < 760.0;
        let step = 34.0;
        let row_height = 46.0;
        let tools_width = 11.0 * step - 2.0 + 20.0;
        let mut row = if compact { 1.0 } else { 0.0 };
        let mut x = if compact {
            10.0
        } else {
            (width - tools_width) / 2.0
        };
        let mut positions = Vec::new();
        for group in &groups {
            let group_width = group.len() as f32 * step - 2.0;
            if compact && x > 10.0 && x + group_width > width - 10.0 {
                row += 1.0;
                x = 10.0;
            }
            positions.push((x, row));
            x += group_width + 12.0;
        }
        let enabled = self
            .menu_action_state(MenuAction::View(View::SubtitleEditor), ui.ctx())
            .enabled;
        ui.add_enabled_ui(enabled, |ui| {
            let (bar, _) =
                ui.allocate_exact_size(vec2(width, (row + 1.0) * row_height), egui::Sense::hover());
            self.control_rects.insert("Subtitle Toolbar".into(), bar);
            ui.painter()
                .hline(bar.x_range(), bar.bottom(), Stroke::new(1.0, palette.line));
            let button = |x, row| {
                Rect::from_min_size(bar.min + vec2(x, row * row_height + 5.0), vec2(32.0, 36.0))
            };
            let views_rect = Rect::from_min_size(button(10.0, 0.0).min, vec2(44.0, 36.0));
            let views =
                self.workspace_toolbar_button(ui, views_rect, "Views", Icon::Views, true, false);
            egui::Popup::menu(&views).show(|ui| {
                let is_novel = self.session.document.kind.is_novel();
                for (label, view) in [
                    ("Subtitle Editor", View::SubtitleEditor),
                    (
                        crate::transcription_library::MODE_NAME,
                        View::TranscriptionLibrary,
                    ),
                    ("Writing View", View::Writing),
                    ("Page View", View::Pages),
                    (
                        if is_novel {
                            "Chapter Outline"
                        } else {
                            "Index Cards"
                        },
                        View::Cards,
                    ),
                    ("Beat Board", View::Board),
                    ("Scene Mapping", View::SceneMapping),
                    ("Writing Stats", View::Reports),
                    ("Projects", View::Projects),
                ] {
                    let response = ui.selectable_label(self.view == view, label);
                    self.control_rects
                        .insert(format!("Views {label}"), response.rect);
                    if response.clicked() {
                        self.run_menu_action(MenuAction::View(view), ui.ctx());
                        if view == View::Cards && is_novel {
                            self.card_mode = IndexCardMode::Summary;
                        }
                        ui.close();
                    }
                }
            });
            for (x, label, icon, action) in [
                (56.0, "Open Script toolbar", Icon::Open, FileAction::Open),
                (90.0, "Save", Icon::Save, FileAction::Save),
                (124.0, "Export SRT", Icon::Export, FileAction::Export("srt")),
            ] {
                let enabled = self
                    .menu_action_state(MenuAction::File(action), ui.ctx())
                    .enabled;
                let response =
                    self.workspace_toolbar_button(ui, button(x, 0.0), label, icon, enabled, false);
                if response.clicked() {
                    self.run_menu_action(MenuAction::File(action), ui.ctx());
                }
                response.on_hover_text(match action {
                    FileAction::Open => "Open a script or subtitle file…",
                    FileAction::Save => "Save subtitles",
                    _ => "Export timed subtitles as an SRT file…",
                });
            }
            for (index, (label, icon, action)) in [
                ("Undo", Icon::Undo, MenuAction::Undo),
                ("Redo", Icon::Redo, MenuAction::Redo),
            ]
            .into_iter()
            .enumerate()
            {
                let enabled = self.menu_action_state(action, ui.ctx()).enabled;
                if self
                    .workspace_toolbar_button(
                        ui,
                        button(width - 76.0 + index as f32 * step, 0.0),
                        label,
                        icon,
                        enabled,
                        false,
                    )
                    .clicked()
                {
                    self.run_menu_action(action, ui.ctx());
                }
            }
            for (group, (x, row)) in groups.iter().zip(positions) {
                if x > 10.0 {
                    let separator = bar.min + vec2(x - 7.0, row * row_height + 13.0);
                    ui.painter().line_segment(
                        [separator, separator + vec2(0.0, 20.0)],
                        Stroke::new(0.8, palette.line.gamma_multiply(0.65)),
                    );
                }
                for (index, &(label, icon, enabled, help)) in group.iter().enumerate() {
                    let response = self
                        .workspace_toolbar_button(
                            ui,
                            button(x + index as f32 * step, row),
                            label,
                            icon,
                            enabled,
                            false,
                        )
                        .on_hover_text(help);
                    if response.clicked() {
                        match icon {
                            Icon::CueAdd => self.add_subtitle_cue(selected),
                            Icon::CueDuplicate => self.duplicate_subtitle_cue(selected),
                            Icon::CueSplit => self.split_subtitle_cue(selected),
                            Icon::CueMerge => self.merge_subtitle_cue(&cues, selected),
                            Icon::Delete => {
                                if let Some(cue) = selected {
                                    self.command(Command::Delete { id: cue.id });
                                }
                            }
                            Icon::CueEarlier | Icon::CueLater => {
                                if let Some(cue) = selected {
                                    self.nudge_subtitle_cue(cue, icon == Icon::CueLater);
                                }
                            }
                            Icon::CuesEarlier | Icon::CuesLater => {
                                self.shift_subtitle_timings(&cues, icon == Icon::CuesLater)
                            }
                            Icon::CueOrder => self.command(Command::NormalizeSubtitleCues),
                            Icon::CueFixOverlaps => self.fix_subtitle_overlaps(&cues),
                            _ => {}
                        }
                    }
                }
            }
        });
    }

    pub(crate) fn subtitle_editor(&mut self, ui: &mut Ui) {
        let palette = self.palette();
        let accent = crate::theme::accent_color(palette.has_dark_paper());
        // Subtitle cards live on the document surface, including in Dark with Light Page.
        *ui.visuals_mut() = if palette.has_dark_paper() {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        ui.visuals_mut().override_text_color = Some(palette.paper_ink);
        ui.visuals_mut().selection.bg_fill = palette.paper_selection();
        ui.visuals_mut().selection.stroke = Stroke::new(1.0, palette.paper_ink);
        ui.visuals_mut().text_cursor.stroke = Stroke::new(1.5, accent);
        ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::new(1.0, accent);
        ui.visuals_mut().widgets.active.bg_stroke = Stroke::new(1.0, accent);
        let dialogue: Vec<Paragraph> = self
            .session
            .document
            .paragraphs
            .iter()
            .filter(|paragraph| paragraph.kind == Element::Dialogue)
            .cloned()
            .collect();
        let issues = cue_issues(&dialogue);
        let timed: Vec<SubtitleTiming> = dialogue
            .iter()
            .filter_map(|paragraph| paragraph.subtitle_timing)
            .collect();
        let duration = timed
            .iter()
            .map(|timing| timing.end_ms)
            .max()
            .unwrap_or_default();
        let is_dirty = self.session.dirty();

        Frame::NONE.inner_margin(12.0).show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt("subtitle-editor")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(16.0);
                    ui.set_max_width(ui.available_width().min(1_040.0));
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("SUBTITLE STUDIO")
                                .strong()
                                .size(11.0)
                                .extra_letter_spacing(1.5)
                                .color(accent),
                        );
                        ui.add_space(4.0);
                        self.subtitle_track_heading(ui);
                        ui.label(
                            RichText::new(format!(
                                "{} cues · {} runtime",
                                dialogue.len(),
                                format_timestamp(duration)
                            ))
                            .monospace()
                            .size(12.0)
                            .color(palette.paper_muted),
                        );
                    });
                    ui.add_space(12.0);

                    Frame::new()
                        .fill(palette.paper.lerp_to_gamma(palette.paper_ink, 0.04))
                        .stroke(Stroke::new(1.0, palette.line))
                        .corner_radius(8)
                        .inner_margin(8.0)
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(if is_dirty { "Unsaved changes" } else { "Saved" })
                                        .color(if is_dirty {
                                            accent
                                        } else {
                                            palette.paper_muted
                                        }),
                                );
                                if issues.is_empty() {
                                    ui.label(
                                        RichText::new("✓ Quality check passed")
                                            .color(accent),
                                    );
                                } else {
                                    ui.label(
                                        RichText::new(format!("{} quality notes", issues.len()))
                                            .color(accent),
                                    );
                                }
                            });
                        });
                    ui.add_space(8.0);

                    if dialogue.is_empty() {
                        Frame::group(ui.style()).show(ui, |ui| {
                            ui.vertical_centered(|ui| {
                                ui.add_space(24.0);
                                ui.heading("No subtitle cues yet");
                                ui.label("Add a cue to start building a timed dialogue track.");
                                ui.add_space(12.0);
                                if ui.button("＋ Add first cue").clicked() {
                                    self.add_subtitle_cue(None);
                                }
                                ui.add_space(24.0);
                            });
                        });
                    }

                    for (index, cue) in dialogue.iter().enumerate() {
                        let selected = cue.id == self.session.selected;
                        let cue_issue = issues
                            .iter()
                            .find(|(id, _)| *id == cue.id)
                            .map(|(_, message)| message.as_str());
                        let stroke_color = if selected {
                            accent
                        } else {
                            palette.line
                        };
                        Frame::new()
                            .fill(if selected {
                                palette.paper.lerp_to_gamma(accent, 0.06)
                            } else {
                                palette.paper
                            })
                            .stroke(Stroke::new(if selected { 1.5 } else { 1.0 }, stroke_color))
                            .corner_radius(8)
                            .inner_margin(10.0)
                            .show(ui, |ui| {
                                let mut text = cue.text.clone();
                                ui.horizontal(|ui| {
                                    let heading = ui.selectable_label(
                                        selected,
                                        RichText::new(format!("CUE {:03}", index + 1))
                                            .strong()
                                            .monospace(),
                                    );
                                    self.control_rects.insert(format!("Subtitle Cue {}", cue.id), heading.rect);
                                    if heading.clicked() {
                                        self.session.select(cue.id);
                                    }
                                    ui.separator();
                                    if let Some(message) = cue_issue {
                                        ui.label(
                                            RichText::new(message)
                                                .small()
                                                .color(accent),
                                        );
                                    } else {
                                        ui.label(
                                            RichText::new("Ready")
                                                .small()
                                                .color(accent),
                                        );
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let mut start_seconds = cue
                                            .subtitle_timing
                                            .map_or(0.0, |timing| timing.start_ms as f64 / 1000.0);
                                        let mut end_seconds = cue.subtitle_timing.map_or(
                                            DEFAULT_DURATION_MS as f64 / 1000.0,
                                            |timing| timing.end_ms as f64 / 1000.0,
                                        );
                                        ui.label("OUT");
                                        let end_response = ui.add(
                                            egui::DragValue::new(&mut end_seconds)
                                                .speed(0.05)
                                                .range(0.0..=359_999.999)
                                                .fixed_decimals(3)
                                                .suffix(" s"),
                                        );
                                        ui.label("IN");
                                        let start_response = ui.add(
                                            egui::DragValue::new(&mut start_seconds)
                                                .speed(0.05)
                                                .range(0.0..=359_999.999)
                                                .fixed_decimals(3)
                                                .suffix(" s"),
                                        );
                                        if start_response.changed() || end_response.changed() {
                                            let start_ms = millis(start_seconds);
                                            let end_ms = millis(end_seconds).max(start_ms.saturating_add(1));
                                            self.session.select(cue.id);
                                            self.command(Command::SetSubtitleTiming {
                                                id: cue.id,
                                                timing: Some(SubtitleTiming { start_ms, end_ms }),
                                            });
                                        }
                                    });
                                });
                                let text_response = ui.add(
                                    egui::TextEdit::multiline(&mut text)
                                        .id_salt(("subtitle-cue-text", cue.id))
                                        .desired_width(f32::INFINITY)
                                        .desired_rows(2)
                                        .hint_text("Type subtitle dialogue…"),
                                );
                                self.control_rects.insert(format!("Subtitle Text {}", cue.id), text_response.rect);
                                if text_response.gained_focus() {
                                    self.session.select(cue.id);
                                }
                                if text_response.changed() {
                                    self.session.select(cue.id);
                                    self.command(Command::SetText { id: cue.id, text });
                                }
                                ui.horizontal(|ui| {
                                    if ui.small_button("← 100 ms").clicked() {
                                        self.nudge_subtitle_cue(cue, false);
                                    }
                                    if ui.small_button("100 ms →").clicked() {
                                        self.nudge_subtitle_cue(cue, true);
                                    }
                                    if let Some(timing) = cue.subtitle_timing {
                                        ui.label(
                                            RichText::new(format!(
                                                "{} – {}",
                                                format_timestamp(timing.start_ms),
                                                format_timestamp(timing.end_ms)
                                            ))
                                            .monospace()
                                            .small()
                                            .color(palette.paper_muted),
                                        );
                                    }
                                });
                            });
                        ui.add_space(7.0);
                    }
                    ui.add_space(18.0);
                    ui.label(
                        RichText::new(
                            "Edit each cue and its in/out points. SRT export keeps these timings and renumbers cues automatically.",
                        )
                        .small()
                        .color(palette.paper_muted),
                    );
                    ui.add_space(20.0);
                });
        });
    }

    fn add_subtitle_cue(&mut self, selected: Option<&Paragraph>) {
        if let Some(cue) = selected
            && cue.text.trim().is_empty()
        {
            if cue.subtitle_timing.is_none() {
                self.command(Command::SetSubtitleTiming {
                    id: cue.id,
                    timing: Some(SubtitleTiming {
                        start_ms: 0,
                        end_ms: DEFAULT_DURATION_MS,
                    }),
                });
            }
            return;
        }
        let after = selected.map(|cue| cue.id).or_else(|| {
            self.session
                .document
                .paragraphs
                .last()
                .map(|paragraph| paragraph.id)
        });
        let start_ms = selected
            .and_then(|cue| cue.subtitle_timing)
            .map(|timing| timing.end_ms.saturating_add(CUE_GAP_MS))
            .or_else(|| {
                self.session
                    .document
                    .paragraphs
                    .iter()
                    .filter_map(|paragraph| paragraph.subtitle_timing)
                    .map(|timing| timing.end_ms)
                    .max()
                    .map(|end| end.saturating_add(CUE_GAP_MS))
            })
            .unwrap_or_default();
        self.command(Command::InsertSubtitleCue {
            after,
            start_ms,
            end_ms: start_ms.saturating_add(DEFAULT_DURATION_MS),
            text: String::new(),
        });
    }

    fn duplicate_subtitle_cue(&mut self, cue: Option<&Paragraph>) {
        let Some(cue) = cue else { return };
        let timing = cue.subtitle_timing.unwrap_or(SubtitleTiming {
            start_ms: 0,
            end_ms: DEFAULT_DURATION_MS,
        });
        let start_ms = timing.end_ms.saturating_add(CUE_GAP_MS);
        self.command(Command::InsertSubtitleCue {
            after: Some(cue.id),
            start_ms,
            end_ms: start_ms.saturating_add(timing.end_ms.saturating_sub(timing.start_ms)),
            text: cue.text.clone(),
        });
    }

    fn split_subtitle_cue(&mut self, cue: Option<&Paragraph>) {
        let Some(cue) = cue else { return };
        let Some(timing) = cue.subtitle_timing else {
            self.error = Some("Set cue timing before splitting it.".into());
            return;
        };
        let chars: Vec<char> = cue.text.chars().collect();
        let midpoint = chars.len() / 2;
        let split_at = chars
            .iter()
            .enumerate()
            .filter(|(_, character)| character.is_whitespace())
            .min_by_key(|(index, _)| index.abs_diff(midpoint))
            .map(|(index, _)| index)
            .filter(|index| {
                *index > 0
                    && *index < chars.len()
                    && chars[..*index]
                        .iter()
                        .any(|character| !character.is_whitespace())
                    && chars[*index + 1..]
                        .iter()
                        .any(|character| !character.is_whitespace())
            })
            .or_else(|| (midpoint > 0 && midpoint < chars.len()).then_some(midpoint));
        let Some(split_at) = split_at else {
            self.error = Some("Add a word break before splitting this cue.".into());
            return;
        };
        let split_ms = timing.start_ms + (timing.end_ms - timing.start_ms) / 2;
        if split_ms <= timing.start_ms || split_ms >= timing.end_ms {
            self.error = Some("Cue is too short to split into two timed cues.".into());
            return;
        }
        let first = chars[..split_at]
            .iter()
            .collect::<String>()
            .trim()
            .to_string();
        let second_start = split_at + usize::from(chars[split_at].is_whitespace());
        let second = chars[second_start..]
            .iter()
            .collect::<String>()
            .trim()
            .to_string();
        self.command_batch(vec![
            Command::SetText {
                id: cue.id,
                text: first,
            },
            Command::SetSubtitleTiming {
                id: cue.id,
                timing: Some(SubtitleTiming {
                    start_ms: timing.start_ms,
                    end_ms: split_ms,
                }),
            },
            Command::InsertSubtitleCue {
                after: Some(cue.id),
                start_ms: split_ms,
                end_ms: timing.end_ms,
                text: second,
            },
        ]);
    }

    fn merge_subtitle_cue(&mut self, cues: &[Paragraph], cue: Option<&Paragraph>) {
        let Some(cue) = cue else { return };
        let Some(index) = cues.iter().position(|next| next.id == cue.id) else {
            return;
        };
        let Some(next) = cues.get(index + 1) else {
            return;
        };
        let current_timing = cue.subtitle_timing.unwrap_or(SubtitleTiming {
            start_ms: 0,
            end_ms: DEFAULT_DURATION_MS,
        });
        let next_timing = next.subtitle_timing.unwrap_or(SubtitleTiming {
            start_ms: current_timing.end_ms,
            end_ms: current_timing.end_ms.saturating_add(DEFAULT_DURATION_MS),
        });
        let text = [cue.text.trim(), next.text.trim()]
            .into_iter()
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        self.command_batch(vec![
            Command::SetText { id: cue.id, text },
            Command::SetSubtitleTiming {
                id: cue.id,
                timing: Some(SubtitleTiming {
                    start_ms: current_timing.start_ms.min(next_timing.start_ms),
                    end_ms: current_timing.end_ms.max(next_timing.end_ms),
                }),
            },
            Command::Delete { id: next.id },
        ]);
    }

    fn nudge_subtitle_cue(&mut self, cue: &Paragraph, later: bool) {
        self.session.select(cue.id);
        let timing = cue.subtitle_timing.unwrap_or(SubtitleTiming {
            start_ms: 0,
            end_ms: DEFAULT_DURATION_MS,
        });
        let start_ms = if later {
            timing.start_ms.saturating_add(NUDGE_MS)
        } else {
            timing.start_ms.saturating_sub(NUDGE_MS)
        };
        let end_ms = if later {
            timing.end_ms.saturating_add(NUDGE_MS)
        } else {
            timing
                .end_ms
                .saturating_sub(NUDGE_MS)
                .max(start_ms.saturating_add(1))
        };
        self.session.end_typing_group();
        self.command(Command::SetSubtitleTiming {
            id: cue.id,
            timing: Some(SubtitleTiming { start_ms, end_ms }),
        });
    }

    fn shift_subtitle_timings(&mut self, cues: &[Paragraph], later: bool) {
        let commands = cues
            .iter()
            .filter_map(|cue| {
                let timing = cue.subtitle_timing?;
                let start_ms = if later {
                    timing.start_ms.saturating_add(SHIFT_MS)
                } else {
                    timing.start_ms.saturating_sub(SHIFT_MS)
                };
                let end_ms = if later {
                    timing.end_ms.saturating_add(SHIFT_MS)
                } else {
                    timing
                        .end_ms
                        .saturating_sub(SHIFT_MS)
                        .max(start_ms.saturating_add(1))
                };
                Some(Command::SetSubtitleTiming {
                    id: cue.id,
                    timing: Some(SubtitleTiming { start_ms, end_ms }),
                })
            })
            .collect();
        self.command_batch(commands);
    }

    fn fix_subtitle_overlaps(&mut self, cues: &[Paragraph]) {
        let mut ordered: Vec<&Paragraph> = cues
            .iter()
            .filter(|cue| cue.subtitle_timing.is_some())
            .collect();
        ordered.sort_by_key(|cue| {
            cue.subtitle_timing
                .map_or(u64::MAX, |timing| timing.start_ms)
        });
        let mut commands = Vec::new();
        let mut previous_end = 0_u64;
        for cue in ordered {
            let Some(timing) = cue.subtitle_timing else {
                continue;
            };
            let start_ms = timing.start_ms.max(previous_end);
            let end_ms = timing
                .end_ms
                .max(start_ms.saturating_add(timing.end_ms.saturating_sub(timing.start_ms).max(1)));
            previous_end = end_ms;
            if start_ms != timing.start_ms || end_ms != timing.end_ms {
                commands.push(Command::SetSubtitleTiming {
                    id: cue.id,
                    timing: Some(SubtitleTiming { start_ms, end_ms }),
                });
            }
        }
        self.command_batch(commands);
    }
}

fn millis(seconds: f64) -> u64 {
    if seconds.is_finite() {
        (seconds.max(0.0) * 1_000.0).round() as u64
    } else {
        0
    }
}

pub(crate) fn format_timestamp(milliseconds: u64) -> String {
    let hours = milliseconds / 3_600_000;
    let minutes = (milliseconds / 60_000) % 60;
    let seconds = (milliseconds / 1_000) % 60;
    let millis = milliseconds % 1_000;
    format!("{hours:02}:{minutes:02}:{seconds:02}.{millis:03}")
}

fn cue_issues(cues: &[Paragraph]) -> Vec<(Id, String)> {
    let mut issues = Vec::new();
    let mut previous: Option<(u64, Id)> = None;
    for cue in cues {
        let mut cue_issues = Vec::new();
        if cue.text.trim().is_empty() {
            cue_issues.push("Empty cue".to_string());
        }
        let lines: Vec<&str> = cue.text.lines().collect();
        if lines.len() > 2 {
            cue_issues.push("More than two lines".to_string());
        }
        if lines.iter().any(|line| line.chars().count() > 42) {
            cue_issues.push("Line longer than 42 characters".to_string());
        }
        match cue.subtitle_timing {
            None => cue_issues.push("Timing missing".to_string()),
            Some(timing) => {
                let duration = timing.end_ms.saturating_sub(timing.start_ms);
                if duration < 800 {
                    cue_issues.push("Very short duration".to_string());
                } else if duration > 7_000 {
                    cue_issues.push("Long duration".to_string());
                }
                if duration > 0 {
                    let cps = cue.text.chars().count() as f64 * 1_000.0 / duration as f64;
                    if cps > 25.0 {
                        cue_issues.push("Very fast reading speed".to_string());
                    } else if cps > 20.0 {
                        cue_issues.push("Fast reading speed".to_string());
                    }
                }
                if let Some((previous_end, previous_id)) = previous
                    && timing.start_ms < previous_end
                    && previous_id != cue.id
                {
                    cue_issues.push("Overlaps previous cue".to_string());
                }
                previous = Some((timing.end_ms, cue.id));
            }
        }
        if !cue_issues.is_empty() {
            issues.push((cue.id, cue_issues.join(" · ")));
        }
    }
    issues
}
