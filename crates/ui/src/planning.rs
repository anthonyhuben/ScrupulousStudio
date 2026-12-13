use crate::inspector::{format_count, section_header, stat_grid_row};
use crate::*;
use egui::{Align2, Pos2, Rect, Sense, Stroke};

const BOARD_GRID: f32 = 32.0;
const BEAT_WIDTH: f32 = 288.0;

fn snap(value: f32) -> f32 {
    (value / (BOARD_GRID / 2.0)).round() * (BOARD_GRID / 2.0)
}
fn bold_font(size: f32) -> FontId {
    ui_font(
        size,
        &scrupulous_studio_doc::TextStyle {
            bold: true,
            ..Default::default()
        },
    )
}
fn card_fill(c: Color, palette: theme::Palette) -> Color32 {
    if c == Color::default() || c == Color(255, 255, 255) {
        palette.paper
    } else {
        color(c)
    }
}
fn card_ink(fill: Color32) -> Color32 {
    let brightness = 0.2126 * fill.r() as f32 + 0.7152 * fill.g() as f32 + 0.0722 * fill.b() as f32;
    if brightness < 115.0 {
        Color32::WHITE
    } else {
        INK
    }
}
fn paint_card(painter: &egui::Painter, r: Rect, fill: Color32, selected: bool, dark: bool) {
    painter.rect_filled(r, 0, fill);
    painter.rect_stroke(
        r,
        0,
        Stroke::new(
            if selected { 2.0 } else { 0.8 },
            if selected {
                card_ink(fill)
            } else if dark {
                Color32::from_gray(100)
            } else {
                Color32::from_gray(182)
            },
        ),
        egui::StrokeKind::Inside,
    );
}
fn text_line(painter: &egui::Painter, rect: Rect, text: &str, font: FontId, ink: Color32) {
    let mut job = egui::text::LayoutJob::simple(text.into(), font, ink, rect.width());
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = painter.layout_job(job);
    painter.galley(
        Pos2::new(rect.left(), rect.center().y - galley.size().y / 2.0),
        galley,
        ink,
    );
}
#[allow(clippy::too_many_arguments)]
fn card_text_edit(
    ui: &mut egui::Ui,
    rect: Rect,
    text: &mut String,
    id: egui::Id,
    singleline: bool,
    font: FontId,
    ink: Color32,
    hint: &str,
) -> egui::Response {
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        ui.set_clip_rect(rect.intersect(ui.clip_rect()));
        ui.visuals_mut().text_cursor.stroke.color = ink;
        // egui derives hint colors from the chrome unless this is explicit.
        ui.visuals_mut().weak_text_color = Some(if ink == Color32::WHITE {
            Color32::from_gray(180)
        } else {
            Color32::from_gray(110)
        });
        let edit = if singleline {
            egui::TextEdit::singleline(text)
        } else {
            egui::TextEdit::multiline(text)
        };
        ui.add(
            edit.id(id)
                .font(font)
                .text_color(ink)
                .hint_text(hint)
                .desired_width(rect.width())
                .desired_rows(1)
                .min_size(rect.size())
                .margin(0)
                .align(Align2([
                    egui::Align::LEFT,
                    if singleline {
                        egui::Align::Center
                    } else {
                        egui::Align::TOP
                    },
                ]))
                .frame(Frame::NONE),
        )
    })
    .inner
}
fn card_color_menu(ui: &mut egui::Ui, current: Color) -> Option<Color> {
    const COLORS: [(&str, Color); 14] = [
        ("None", Color(255, 255, 255)),
        ("Pink", Color(221, 156, 221)),
        ("Red", Color(231, 92, 119)),
        ("Orange", Color(244, 171, 96)),
        ("Yellow", Color(233, 207, 109)),
        ("Olive", Color(143, 150, 26)),
        ("Green", Color(148, 193, 107)),
        ("Turquoise", Color(136, 200, 184)),
        ("Blue", Color(101, 167, 231)),
        ("Slate", Color(158, 175, 216)),
        ("Purple", Color(175, 151, 228)),
        ("Brown", Color(177, 140, 129)),
        ("Gray", Color(192, 192, 192)),
        ("Black", Color(45, 45, 45)),
    ];
    ui.separator();
    let mut chosen = None;
    for row in COLORS.chunks(7) {
        ui.horizontal(|ui| {
            for (name, c) in row {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(19.0), Sense::hover());
                let response =
                    ui.interact(r, egui::Id::unique(("card-color", *name)), Sense::click());
                ui.painter().circle_filled(r.center(), 6.0, color(*c));
                ui.painter().circle_stroke(
                    r.center(),
                    6.0,
                    Stroke::new(0.5, Color32::from_gray(145)),
                );
                if current == *c || (*name == "None" && current == Color::default()) {
                    ui.painter().circle_stroke(
                        r.center(),
                        8.0,
                        Stroke::new(1.0, ui.visuals().selection.stroke.color),
                    );
                }
                if response.clicked() {
                    chosen = Some(*c);
                    ui.close();
                }
                response.on_hover_text(*name);
            }
        });
    }
    ui.horizontal(|ui| {
        ui.label("Custom Color");
        let mut rgb = [current.0, current.1, current.2];
        if ui.color_edit_button_srgb(&mut rgb).changed() {
            chosen = Some(doc_color(rgb));
        }
    });
    chosen
}

impl ScriptApp {
    pub(crate) fn add_board_beat(&mut self, position: Pos2) {
        let position = if self.board_snap {
            Pos2::new(snap(position.x), snap(position.y))
        } else {
            position
        };
        self.command(Command::AddBeat {
            title: String::new(),
            body: String::new(),
            color: Color(255, 255, 255),
            x: position.x.clamp(0.0, 99_000.0),
            y: position.y.clamp(0.0, 99_000.0),
        });
        self.beat_selected = self.session.document.beats.last().map(|b| b.id);
    }

    fn beat_menu(
        &mut self,
        ui: &mut egui::Ui,
        beat: &scrupulous_studio_doc::Beat,
        changed: &mut Option<scrupulous_studio_doc::Beat>,
        deleted: &mut Option<Id>,
    ) {
        self.beat_selected = Some(beat.id);
        if let Some(scene) = beat.scene
            && ui.button("Go to Scene").clicked()
        {
            self.select(scene);
            self.view = View::Pages;
            ui.close();
        }
        if let Some(c) = card_color_menu(ui, beat.color) {
            let mut updated = beat.clone();
            updated.color = c;
            *changed = Some(updated);
        }
        ui.separator();
        let r = ui.button("Delete Beat");
        self.control_rects.insert("Delete Beat".into(), r.rect);
        if r.clicked() {
            *deleted = Some(beat.id);
            ui.close();
        }
    }

    pub(crate) fn board(&mut self, ui: &mut egui::Ui) {
        if self.new_beat {
            self.new_beat = false;
            let n = self.session.document.beats.len();
            self.add_board_beat(Pos2::new(
                BOARD_GRID + (n % 3) as f32 * 320.0,
                BOARD_GRID + (n / 3) as f32 * 192.0,
            ));
            if let Some(id) = self.beat_selected {
                ui.ctx()
                    .memory_mut(|m| m.request_focus(egui::Id::unique(("beat-title-edit", id))));
            }
        }
        let palette = self.palette();
        let zoom = self.board_zoom.clamp(0.25, 2.0);
        let beats = self.session.document.beats.clone();
        // Measure the body at its actual wrap width so longer beats grow downwards.
        let heights: Vec<f32> = beats
            .iter()
            .map(|beat| {
                let body = ui.painter().layout(
                    beat.body.clone(),
                    FontId::proportional(13.0 * zoom),
                    INK,
                    (BEAT_WIDTH - 24.0) * zoom,
                );
                (body.size().y / zoom + 52.0).max(128.0)
            })
            .collect();
        let width = beats
            .iter()
            .map(|b| (b.x.max(0.0) + BEAT_WIDTH + BOARD_GRID * 2.0) * zoom)
            .fold(ui.available_width(), f32::max);
        let height = beats
            .iter()
            .zip(&heights)
            .map(|(b, h)| (b.y.max(0.0) + h + BOARD_GRID * 2.0) * zoom)
            .fold(ui.available_height(), f32::max);
        let mut changed = None;
        let mut deleted_id = None;
        let mut new_position = None;
        egui::ScrollArea::both()
            .id_salt("beat-board-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let (canvas, canvas_response) =
                    ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
                self.control_rects.insert("Beat canvas".into(), canvas);
                let painter = ui.painter_at(canvas);
                let background = if self.dark {
                    Color32::from_rgb(34, 34, 36)
                } else {
                    Color32::from_rgb(241, 241, 241)
                };
                let grid = if self.dark {
                    Color32::from_rgb(57, 57, 60)
                } else {
                    Color32::from_rgb(216, 216, 218)
                };
                painter.rect_filled(canvas, 0, background);
                let step = BOARD_GRID * zoom;
                let visible = canvas.intersect(ui.clip_rect());
                // Only paint grid lines inside the viewport, even on a large board.
                let first_x = ((visible.left() - canvas.left()) / step).floor() as i32;
                let last_x = ((visible.right() - canvas.left()) / step).ceil() as i32;
                for x in first_x..=last_x {
                    let x = canvas.left() + x as f32 * step;
                    painter.line_segment(
                        [Pos2::new(x, visible.top()), Pos2::new(x, visible.bottom())],
                        Stroke::new(0.7, grid),
                    );
                }
                let first_y = ((visible.top() - canvas.top()) / step).floor() as i32;
                let last_y = ((visible.bottom() - canvas.top()) / step).ceil() as i32;
                for y in first_y..=last_y {
                    let y = canvas.top() + y as f32 * step;
                    painter.line_segment(
                        [Pos2::new(visible.left(), y), Pos2::new(visible.right(), y)],
                        Stroke::new(0.7, grid),
                    );
                }
                if canvas_response.clicked() {
                    self.beat_selected = None;
                }
                if canvas_response.double_clicked()
                    && let Some(pos) = canvas_response.interact_pointer_pos()
                {
                    let local = (pos - canvas.min) / zoom;
                    new_position = Some(Pos2::new(local.x, local.y));
                }
                canvas_response.context_menu(|ui| {
                    if ui.button("New Beat").clicked() {
                        let pos = egui::Popup::context_menu(&canvas_response)
                            .get_anchor_rect()
                            .map(|r| r.min)
                            .unwrap_or(canvas.min);
                        let local = (pos - canvas.min) / zoom;
                        new_position = Some(Pos2::new(local.x, local.y));
                        ui.close();
                    }
                    ui.checkbox(&mut self.board_snap, "Grid Snapping");
                });
                if beats.is_empty() {
                    painter.text(
                        visible.center(),
                        Align2::CENTER_CENTER,
                        "Double-click to create a beat",
                        FontId::proportional(13.0),
                        palette.muted,
                    );
                }
                for (beat, height) in beats.iter().zip(&heights) {
                    let r = Rect::from_min_size(
                        canvas.min + Vec2::new(beat.x.max(0.0), beat.y.max(0.0)) * zoom,
                        Vec2::new(BEAT_WIDTH, *height) * zoom,
                    );
                    self.control_rects.insert(format!("Beat {}", beat.id), r);
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let fill = card_fill(beat.color, palette);
                    let ink = card_ink(fill);
                    let selected = self.beat_selected == Some(beat.id);
                    paint_card(&painter, r, fill, selected, self.dark);
                    let response =
                        ui.interact(r, egui::Id::unique(("beat-card", beat.id)), Sense::click());
                    if response.clicked() || response.secondary_clicked() {
                        self.beat_selected = Some(beat.id);
                    }
                    response
                        .context_menu(|ui| self.beat_menu(ui, beat, &mut changed, &mut deleted_id));
                    let goal_width = if beat.scene.is_some() { 72.0 } else { 0.0 };
                    let header = Rect::from_min_max(
                        r.min + Vec2::new(12.0, 7.0) * zoom,
                        Pos2::new(
                            r.right() - (12.0 + goal_width) * zoom,
                            r.top() + 32.0 * zoom,
                        ),
                    );
                    let title_id = egui::Id::unique(("beat-title-edit", beat.id));
                    let mut updated = beat.clone();
                    let mut dirty = false;
                    if ui.ctx().memory(|m| m.has_focus(title_id)) {
                        let edit = card_text_edit(
                            ui,
                            header,
                            &mut updated.title,
                            title_id,
                            true,
                            bold_font(14.0 * zoom),
                            ink,
                            "Beat title",
                        );
                        dirty |= edit.changed();
                        edit.context_menu(|ui| {
                            self.beat_menu(ui, beat, &mut changed, &mut deleted_id)
                        });
                    } else {
                        let drag = ui.interact(
                            header,
                            egui::Id::unique(("beat-drag", beat.id)),
                            Sense::click_and_drag(),
                        );
                        self.control_rects
                            .insert(format!("Beat header {}", beat.id), header);
                        text_line(
                            &painter,
                            header,
                            if beat.title.is_empty() {
                                "Beat title"
                            } else {
                                &beat.title
                            },
                            bold_font(14.0 * zoom),
                            ink,
                        );
                        if drag.clicked() || drag.drag_started() {
                            self.beat_selected = Some(beat.id);
                        }
                        if drag.double_clicked() {
                            self.beat_selected = Some(beat.id);
                            ui.ctx().memory_mut(|m| m.request_focus(title_id));
                        }
                        if drag.dragged() {
                            updated.x = (beat.x + drag.drag_delta().x / zoom).clamp(0.0, 99_000.0);
                            updated.y = (beat.y + drag.drag_delta().y / zoom).clamp(0.0, 99_000.0);
                            dirty = true;
                        }
                        if drag.drag_stopped() {
                            if self.board_snap {
                                updated.x = snap(updated.x);
                                updated.y = snap(updated.y);
                                dirty = true;
                            }
                            self.session.end_typing_group();
                        }
                        drag.context_menu(|ui| {
                            self.beat_menu(ui, beat, &mut changed, &mut deleted_id)
                        });
                        drag.on_hover_cursor(egui::CursorIcon::Grab);
                    }
                    if let Some(page) = beat
                        .page
                        .or_else(|| beat.scene.and_then(|id| self.session.layout.page_for(id)))
                    {
                        let goal = Rect::from_min_max(
                            Pos2::new(r.right() - 80.0 * zoom, header.top()),
                            Pos2::new(r.right() - 10.0 * zoom, header.bottom()),
                        );
                        let link = ui.interact(
                            goal,
                            egui::Id::unique(("beat-scene-goto", beat.id)),
                            Sense::click(),
                        );
                        text_line(
                            &painter,
                            goal,
                            &format!("p.{page}"),
                            FontId::proportional(11.0 * zoom),
                            ink,
                        );
                        if link.clicked() {
                            if let Some(id) = beat.scene {
                                self.select(id);
                                self.view = View::Pages;
                            }
                        }
                        link.on_hover_text(if beat.scene.is_some() {
                            "Go to linked scene"
                        } else {
                            "Assigned script page"
                        });
                    }
                    let body_rect = Rect::from_min_max(
                        r.min + Vec2::new(12.0, 36.0) * zoom,
                        r.max - Vec2::new(12.0, 10.0) * zoom,
                    );
                    let body = card_text_edit(
                        ui,
                        body_rect,
                        &mut updated.body,
                        egui::Id::unique(("beat-body-edit", beat.id)),
                        false,
                        FontId::proportional(13.0 * zoom),
                        ink,
                        "Beat text",
                    );
                    self.control_rects
                        .insert(format!("Beat body {}", beat.id), body_rect);
                    dirty |= body.changed();
                    if body.gained_focus() || body.clicked() {
                        self.beat_selected = Some(beat.id);
                    }
                    body.context_menu(|ui| self.beat_menu(ui, beat, &mut changed, &mut deleted_id));
                    if dirty {
                        changed = Some(updated);
                    }
                }
            });
        if let Some(id) = deleted_id {
            self.command(Command::DeleteBeat { id });
            if self.beat_selected == Some(id) {
                self.beat_selected = None;
            }
        } else if let Some(beat) = changed {
            self.command(Command::UpdateBeat { beat });
        }
        if let Some(position) = new_position {
            self.add_board_beat(position);
            if let Some(id) = self.beat_selected {
                ui.ctx()
                    .memory_mut(|m| m.request_focus(egui::Id::unique(("beat-title-edit", id))));
            }
        }
    }

    pub(crate) fn insert_card_scene(&mut self) {
        let scenes = self.session.document.index_cards();
        let after = scenes
            .iter()
            .find(|s| s.id == self.session.selected)
            .and_then(|s| {
                self.session
                    .document
                    .paragraphs
                    .get(s.end.saturating_sub(1))
            })
            .or_else(|| self.session.document.paragraphs.last())
            .map(|p| p.id);
        self.command(Command::Insert {
            after,
            kind: Element::SceneHeading,
            text: String::new(),
        });
    }

    pub(crate) fn card_view_options(&mut self, ui: &mut egui::Ui) {
        for (label, mode) in [
            ("Script View", IndexCardMode::Script),
            ("Summary View", IndexCardMode::Summary),
        ] {
            let response = ui.selectable_label(self.card_mode == mode, label);
            self.control_rects.insert(label.into(), response.rect);
            if response.clicked() {
                self.card_mode = mode;
                ui.close();
            }
        }
        let menu = ui.menu_button("Cards Across", |ui| {
            for columns in 1..=9 {
                let response =
                    ui.selectable_label(self.cards_across == columns, columns.to_string());
                self.control_rects
                    .insert(format!("Cards Across {columns}"), response.rect);
                if response.clicked() {
                    self.cards_across = columns;
                    ui.close();
                }
            }
        });
        self.control_rects
            .insert("Cards Across".into(), menu.response.rect);
    }

    fn card_menu(
        &mut self,
        ui: &mut egui::Ui,
        scene: &scrupulous_studio_doc::Scene,
        n: usize,
        scenes: &[scrupulous_studio_doc::Scene],
    ) {
        self.card_view_options(ui);
        ui.separator();
        if ui.button("Insert New Scene").clicked() {
            self.session.select(scene.id);
            self.insert_card_scene();
            ui.close();
        }
        if ui.button("Go to Scene").clicked() {
            self.select(scene.id);
            self.view = View::Pages;
            ui.close();
        }
        if ui
            .add_enabled(n > 0, egui::Button::new("Move Earlier"))
            .clicked()
        {
            self.command(Command::MoveScene {
                id: scene.id,
                before: scenes.get(n - 1).map(|s| s.id),
            });
            ui.close();
        }
        if ui
            .add_enabled(n + 1 < scenes.len(), egui::Button::new("Move Later"))
            .clicked()
        {
            self.command(Command::MoveScene {
                id: scene.id,
                before: scenes.get(n + 2).map(|s| s.id),
            });
            ui.close();
        }
        if let Some(c) = card_color_menu(ui, scene.color) {
            self.command(Command::SceneMeta {
                id: scene.id,
                synopsis: scene.synopsis.clone(),
                color: c,
                omitted: scene.omitted,
            });
        }
    }

    pub(crate) fn cards(&mut self, ui: &mut egui::Ui) {
        if self.session.document.kind == scrupulous_studio_doc::DocumentKind::Novel {
            self.novel_cards(ui);
            return;
        }
        let palette = self.palette();
        let scenes = self.session.document.index_cards();
        let max_fit = ((ui.available_width() + 12.0) / 210.0).floor().max(1.0) as usize;
        let columns = self.cards_across.clamp(1, 9).min(max_fit);
        egui::ScrollArea::vertical()
            .id_salt("cards-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let width = ((ui.available_width() - 10.0 - (columns - 1) as f32 * 8.0)
                    / columns as f32)
                    .max(50.0);
                let height = (width * 0.6).max(100.0);
                let rows = scenes.len().div_ceil(columns);
                let (canvas, response) = ui.allocate_exact_size(
                    Vec2::new(
                        ui.available_width(),
                        (rows as f32 * (height + 8.0) + 5.0).max(ui.available_height()),
                    ),
                    Sense::click(),
                );
                response.context_menu(|ui| {
                    self.card_view_options(ui);
                    ui.separator();
                    if ui.button("Insert New Scene").clicked() {
                        self.insert_card_scene();
                        ui.close();
                    }
                });
                let painter = ui.painter_at(canvas);
                if scenes.is_empty() {
                    let r = Rect::from_center_size(
                        canvas.intersect(ui.clip_rect()).center(),
                        Vec2::new(280.0, 70.0),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(r), |ui| {
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new("Each scene appears as an index card.")
                                    .color(palette.paper_muted),
                            );
                            let response = ui.button("Insert New Scene");
                            self.control_rects
                                .insert("Insert New Scene".into(), response.rect);
                            if response.clicked() {
                                self.insert_card_scene();
                            }
                        });
                    });
                }
                let mut drop_target = None;
                for (n, scene) in scenes.iter().enumerate() {
                    let r = Rect::from_min_size(
                        canvas.min
                            + Vec2::new(
                                5.0 + (n % columns) as f32 * (width + 8.0),
                                5.0 + (n / columns) as f32 * (height + 8.0),
                            ),
                        Vec2::new(width, height),
                    );
                    self.control_rects
                        .insert(format!("Index card {}", scene.id), r);
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    let fill = card_fill(scene.color, palette);
                    let ink = card_ink(fill);
                    let heading_color = if card_ink(fill) == Color32::WHITE {
                        Color32::from_rgb(139, 166, 255)
                    } else {
                        Color32::from_rgb(0, 0, 153)
                    };
                    let selected = self.session.selected == scene.id;
                    paint_card(&painter, r, fill, selected, self.dark);
                    let response = ui.interact(
                        r,
                        egui::Id::unique(("index-card", scene.id)),
                        Sense::click_and_drag(),
                    );
                    if response.clicked() || response.secondary_clicked() {
                        self.session.select(scene.id);
                    }
                    if response.double_clicked() {
                        self.select(scene.id);
                        self.view = View::Pages;
                    }
                    if response.drag_started() {
                        self.card_dragged = Some(scene.id);
                    }
                    response.context_menu(|ui| self.card_menu(ui, scene, n, &scenes));
                    let inset = (width * 0.018).clamp(5.0, 14.0);
                    let header_h = (height * 0.06).clamp(20.0, 28.0);
                    let header = Rect::from_min_max(
                        r.min + Vec2::new(inset, 6.0),
                        Pos2::new(r.right() - inset, r.top() + 6.0 + header_h),
                    );
                    let page = self.session.layout.page_for(scene.id).unwrap_or(1);
                    painter.text(
                        header.right_center(),
                        Align2::RIGHT_CENTER,
                        format!("p.{page}"),
                        bold_font(12.0),
                        heading_color,
                    );
                    let title_rect = Rect::from_min_max(
                        header.min,
                        Pos2::new(header.right() - 40.0, header.bottom()),
                    );
                    let mut heading = scene.heading.clone();
                    let title_response = card_text_edit(
                        ui,
                        title_rect,
                        &mut heading,
                        egui::Id::unique(("card-heading", scene.id)),
                        true,
                        bold_font(12.0),
                        heading_color,
                        "Add Scene Heading",
                    );
                    self.control_rects
                        .insert(format!("Card heading {}", scene.id), title_rect);
                    if title_response.changed() {
                        self.command(Command::SetText {
                            id: scene.id,
                            text: heading,
                        });
                    }
                    if title_response.gained_focus() {
                        self.session.select(scene.id);
                    }
                    title_response.context_menu(|ui| self.card_menu(ui, scene, n, &scenes));
                    painter.line_segment(
                        [
                            Pos2::new(header.left(), header.bottom()),
                            Pos2::new(header.right(), header.bottom()),
                        ],
                        Stroke::new(1.0, Color32::from_rgb(255, 73, 82)),
                    );
                    let body_rect = Rect::from_min_max(
                        Pos2::new(header.left(), header.bottom() + 5.0),
                        r.max - Vec2::splat(inset),
                    );
                    painter.rect_stroke(
                        body_rect,
                        0,
                        Stroke::new(
                            0.6,
                            if palette.has_dark_paper() {
                                Color32::from_gray(88)
                            } else {
                                Color32::from_gray(226)
                            },
                        ),
                        egui::StrokeKind::Inside,
                    );
                    let text_rect = body_rect.shrink(5.0);
                    if self.card_mode == IndexCardMode::Summary {
                        let mut synopsis = scene.synopsis.clone();
                        let body_response = card_text_edit(
                            ui,
                            text_rect,
                            &mut synopsis,
                            egui::Id::unique(("card-summary", scene.id)),
                            false,
                            FontId::proportional(12.0),
                            ink,
                            "Add Scene Summary",
                        );
                        if body_response.changed() {
                            self.command(Command::SceneMeta {
                                id: scene.id,
                                synopsis,
                                color: scene.color,
                                omitted: scene.omitted,
                            });
                        }
                        if body_response.gained_focus() {
                            self.session.select(scene.id);
                        }
                        body_response.context_menu(|ui| self.card_menu(ui, scene, n, &scenes));
                    } else {
                        let text = self.session.document.paragraphs[scene.start + 1..scene.end]
                            .iter()
                            .filter(|p| p.kind.is_printed())
                            .map(|p| {
                                if p.kind == Element::Character {
                                    p.text.to_uppercase()
                                } else {
                                    p.text.clone()
                                }
                            })
                            .collect::<Vec<_>>()
                            .join("\n\n");
                        let galley = painter.layout(
                            text,
                            FontId::proportional(12.0),
                            ink,
                            text_rect.width(),
                        );
                        painter
                            .with_clip_rect(text_rect.intersect(ui.clip_rect()))
                            .galley(text_rect.min, galley, ink);
                    }
                    if let Some(source) = self.card_dragged
                        && source != scene.id
                        && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
                        && r.contains(pos)
                    {
                        let before = pos.x < r.center().x;
                        let x = if before { r.left() } else { r.right() };
                        painter.line_segment(
                            [Pos2::new(x, r.top()), Pos2::new(x, r.bottom())],
                            Stroke::new(3.0, palette.outline),
                        );
                        drop_target = Some(if before {
                            Some(scene.id)
                        } else {
                            scenes.get(n + 1).map(|s| s.id)
                        });
                    }
                }
                if ui.input(|i| i.pointer.any_released())
                    && let Some(source) = self.card_dragged.take()
                    && let Some(before) = drop_target
                    && before != Some(source)
                {
                    self.command(Command::MoveScene { id: source, before });
                }
            });
    }

    fn novel_cards(&mut self, ui: &mut egui::Ui) {
        let palette = self.palette();
        let scenes = self.session.document.index_cards();
        let chapters = scenes
            .iter()
            .filter(|scene| {
                !self
                    .session
                    .document
                    .paragraphs
                    .get(scene.start)
                    .is_some_and(|p| self.session.document.element_name(p) == "Part Heading")
            })
            .count();

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("Chapter Outline")
                        .size(20.0)
                        .strong()
                        .color(palette.ink),
                );
                ui.label(
                    RichText::new(format!(
                        "{chapters} chapters · notes travel with their pages"
                    ))
                    .size(10.5)
                    .color(palette.muted),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let add = ui.button("+ Chapter");
                self.control_rects.insert("Add Chapter".into(), add.rect);
                if add.clicked() {
                    self.insert_card_scene();
                }
            });
        });
        ui.add_space(10.0);

        let max_fit = ((ui.available_width() + 12.0) / 210.0).floor().max(1.0) as usize;
        let columns = self.cards_across.clamp(1, 9).min(max_fit);
        let card_width = ((ui.available_width() - 12.0 - (columns - 1) as f32 * 12.0)
            / columns as f32)
            .max(180.0);
        let card_height = 218.0;
        let rows = scenes.len().div_ceil(columns).max(1);
        let mut open_chapter = None;
        let mut color_change: Option<(Id, Color, String, bool)> = None;
        let mut reorder = None;
        let mut drop_target = None;
        let mut add_tail = false;

        egui::ScrollArea::vertical()
            .id_salt("novel-outline-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let canvas_size = Vec2::new(
                    ui.available_width(),
                    (rows as f32 * (card_height + 12.0) + 72.0).max(ui.available_height()),
                );
                let (canvas, _) = ui.allocate_exact_size(canvas_size, Sense::hover());
                self.control_rects
                    .insert("Novel Outline Canvas".into(), canvas);
                let painter = ui.painter_at(canvas);
                let mut chapter_number = 0usize;
                let mut part_number = 0usize;

                for (index, scene) in scenes.iter().enumerate() {
                    let is_part = self
                        .session
                        .document
                        .paragraphs
                        .get(scene.start)
                        .is_some_and(|p| self.session.document.element_name(p) == "Part Heading");
                    let section_label = if is_part {
                        part_number += 1;
                        format!("PART {part_number}")
                    } else {
                        chapter_number += 1;
                        format!("CHAPTER {chapter_number:02}")
                    };
                    let rect = Rect::from_min_size(
                        canvas.min
                            + Vec2::new(
                                4.0 + (index % columns) as f32 * (card_width + 12.0),
                                4.0 + (index / columns) as f32 * (card_height + 12.0),
                            ),
                        Vec2::new(card_width, card_height),
                    );
                    self.control_rects
                        .insert(format!("Novel Chapter Card {}", scene.id), rect);
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }

                    let fill =
                        if scene.color != Color::default() && scene.color != Color(255, 255, 255) {
                            card_fill(scene.color, palette)
                        } else if is_part {
                            Color32::from_rgb(231, 225, 208)
                        } else {
                            Color32::from_rgb(250, 248, 241)
                        };
                    let ink = card_ink(fill);
                    let soft_ink = if ink == Color32::WHITE {
                        Color32::from_gray(204)
                    } else {
                        Color32::from_gray(112)
                    };
                    let selected = self.session.selected == scene.id;
                    painter.rect_filled(rect, egui::CornerRadius::same(5), fill);
                    painter.rect_stroke(
                        rect,
                        egui::CornerRadius::same(5),
                        Stroke::new(
                            if selected { 2.0 } else { 0.8 },
                            if selected {
                                palette.accent
                            } else {
                                Color32::from_gray(193)
                            },
                        ),
                        egui::StrokeKind::Inside,
                    );
                    let response = ui.interact(
                        rect,
                        egui::Id::unique(("novel-outline-card", scene.id)),
                        Sense::click_and_drag(),
                    );
                    painter.text(
                        rect.left_top() + Vec2::new(14.0, 14.0),
                        Align2::LEFT_TOP,
                        section_label,
                        ui_font(9.5, &scrupulous_studio_doc::TextStyle::default()),
                        if selected { palette.accent } else { soft_ink },
                    );
                    if let Some(page) = self.session.layout.page_for(scene.id) {
                        painter.text(
                            rect.right_top() + Vec2::new(-14.0, 14.0),
                            Align2::RIGHT_TOP,
                            format!("p. {page}"),
                            ui_font(9.5, &scrupulous_studio_doc::TextStyle::default()),
                            soft_ink,
                        );
                    }

                    let title_rect = Rect::from_min_max(
                        rect.min + Vec2::new(14.0, 31.0),
                        Pos2::new(rect.right() - 14.0, rect.top() + 67.0),
                    );
                    let mut heading = scene.heading.clone();
                    let title_response = card_text_edit(
                        ui,
                        title_rect,
                        &mut heading,
                        egui::Id::unique(("novel-card-title", scene.id)),
                        true,
                        document_display_font(
                            &self.session.document,
                            if is_part { 18.0 } else { 20.0 },
                            &scrupulous_studio_doc::TextStyle {
                                bold: is_part,
                                ..Default::default()
                            },
                        ),
                        ink,
                        if is_part {
                            "Part title"
                        } else {
                            "Chapter title"
                        },
                    );
                    self.control_rects
                        .insert(format!("Novel Chapter Title {}", scene.id), title_rect);
                    if title_response.changed() {
                        self.command(Command::SetText {
                            id: scene.id,
                            text: heading,
                        });
                    }
                    if title_response.gained_focus() {
                        self.session.select(scene.id);
                    }
                    painter.line_segment(
                        [
                            Pos2::new(rect.left() + 14.0, rect.top() + 72.0),
                            Pos2::new(rect.right() - 14.0, rect.top() + 72.0),
                        ],
                        Stroke::new(0.8, Color32::from_rgb(208, 155, 147)),
                    );

                    let note_rect = Rect::from_min_max(
                        Pos2::new(rect.left() + 14.0, rect.top() + 82.0),
                        Pos2::new(rect.right() - 14.0, rect.bottom() - 35.0),
                    );
                    let mut synopsis = scene.synopsis.clone();
                    let note_response = card_text_edit(
                        ui,
                        note_rect,
                        &mut synopsis,
                        egui::Id::unique(("novel-card-note", scene.id)),
                        false,
                        FontId::proportional(12.0),
                        ink,
                        "What changes in this chapter?",
                    );
                    self.control_rects
                        .insert(format!("Novel Chapter Note {}", scene.id), note_rect);
                    if note_response.changed() {
                        color_change = Some((scene.id, scene.color, synopsis, scene.omitted));
                    }
                    let estimated_pages = scene.word_count.div_ceil(250).max(1);
                    painter.text(
                        rect.left_bottom() + Vec2::new(14.0, -14.0),
                        Align2::LEFT_BOTTOM,
                        format!("{} words · about {estimated_pages} pp.", scene.word_count),
                        ui_font(9.5, &scrupulous_studio_doc::TextStyle::default()),
                        soft_ink,
                    );

                    if response.clicked() || response.secondary_clicked() {
                        self.session.select(scene.id);
                    }
                    if response.double_clicked() {
                        open_chapter = Some(scene.id);
                    }
                    if response.drag_started() {
                        self.card_dragged = Some(scene.id);
                    }
                    response.context_menu(|ui| {
                        if ui.button("Open Chapter").clicked() {
                            open_chapter = Some(scene.id);
                            ui.close();
                        }
                        if ui
                            .add_enabled(index > 0, egui::Button::new("Move Earlier"))
                            .clicked()
                        {
                            reorder = Some((scene.id, scenes.get(index - 1).map(|s| s.id)));
                            ui.close();
                        }
                        if ui
                            .add_enabled(index + 1 < scenes.len(), egui::Button::new("Move Later"))
                            .clicked()
                        {
                            reorder = Some((scene.id, scenes.get(index + 2).map(|s| s.id)));
                            ui.close();
                        }
                        if let Some(color) = card_color_menu(ui, scene.color) {
                            color_change =
                                Some((scene.id, color, scene.synopsis.clone(), scene.omitted));
                        }
                    });

                    if let Some(source) = self.card_dragged
                        && source != scene.id
                        && let Some(pos) = ui.input(|i| i.pointer.interact_pos())
                        && rect.contains(pos)
                    {
                        let before = pos.x < rect.center().x;
                        let x = if before { rect.left() } else { rect.right() };
                        painter.line_segment(
                            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
                            Stroke::new(3.0, palette.accent),
                        );
                        drop_target = Some(if before {
                            Some(scene.id)
                        } else {
                            scenes.get(index + 1).map(|s| s.id)
                        });
                    }
                }

                let add_rect = Rect::from_min_size(
                    canvas.min
                        + Vec2::new(
                            4.0 + (scenes.len() % columns) as f32 * (card_width + 12.0),
                            4.0 + (scenes.len() / columns) as f32 * (card_height + 12.0),
                        ),
                    Vec2::new(card_width, 64.0),
                );
                self.control_rects
                    .insert("Novel Add Outline Card".into(), add_rect);
                let add = ui.interact(
                    add_rect,
                    egui::Id::unique("novel-add-outline-card"),
                    Sense::click(),
                );
                painter.rect_stroke(
                    add_rect,
                    egui::CornerRadius::same(5),
                    Stroke::new(1.0, palette.muted.gamma_multiply(0.65)),
                    egui::StrokeKind::Inside,
                );
                painter.text(
                    add_rect.center(),
                    Align2::CENTER_CENTER,
                    "+ Add Chapter",
                    ui_font(12.0, &scrupulous_studio_doc::TextStyle::default()),
                    palette.muted,
                );
                add_tail = add.clicked();

                if ui.input(|i| i.pointer.any_released()) {
                    if let Some(source) = self.card_dragged.take()
                        && let Some(before) = drop_target
                        && before != Some(source)
                    {
                        reorder = Some((source, before));
                    }
                }
            });

        if let Some(id) = open_chapter {
            self.select(id);
            self.view = View::Pages;
        }
        if let Some((id, color, synopsis, omitted)) = color_change {
            self.command(Command::SceneMeta {
                id,
                synopsis,
                color,
                omitted,
            });
        }
        if let Some((id, before)) = reorder {
            self.command(Command::MoveScene { id, before });
        }
        if add_tail {
            self.insert_card_scene();
        }
    }
    pub(crate) fn reports(&mut self, ui: &mut egui::Ui) {
        if self.session.document.kind == scrupulous_studio_doc::DocumentKind::Novel {
            self.novel_reports(ui);
            return;
        }
        let palette = self.palette();
        egui::ScrollArea::vertical()
            .id_salt("reports-scroll")
            .show(ui, |ui| {
                ui.label(
                    RichText::new("A closer look at your story.")
                        .size(20.0)
                        .strong(),
                );
                ui.add_space(16.0);
                ui.horizontal_wrapped(|ui| {
                    for (label, value) in [
                        ("WORDS", self.session.document.word_count()),
                        ("SCRIPT PAGES", self.session.layout.pages.len()),
                        ("SCENES", self.session.document.scenes().len()),
                        ("CHARACTERS", self.session.document.characters().len()),
                    ] {
                        Frame::new()
                            .fill(palette.paper)
                            .corner_radius(0)
                            .inner_margin(18)
                            .show(ui, |ui| {
                                ui.visuals_mut().override_text_color = Some(palette.ink);
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(label).size(10.0).color(palette.muted));
                                    ui.label(RichText::new(value.to_string()).size(24.0).strong());
                                });
                            });
                    }
                });
                ui.add_space(25.0);
                ui.heading("Character report");
                if ui.button("Gender Analysis…").clicked() {
                    self.open_gender_analysis();
                }
                ui.add_space(10.0);
                let stats = scrupulous_studio_engine::character_report::analyze(
                    &self.session.document,
                    &self.session.layout,
                );
                let total = stats
                    .iter()
                    .map(|s| s.dialogue_words)
                    .sum::<usize>()
                    .max(1);
                for character in stats {
                    let average = character
                        .average_words_per_speech()
                        .map(|words| format!("{words:.1}"))
                        .unwrap_or_else(|| "—".into());
                    let summary = format!(
                        "{}   ·   {} speeches   ·   {} dialogue lines   ·   {} words   ·   {} words/speech",
                        character.name,
                        character.speeches,
                        character.dialogue_lines,
                        character.dialogue_words,
                        average,
                    );
                    egui::CollapsingHeader::new(summary)
                        .id_salt(("character-report", &character.name))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(format!("Cues: {}", character.cues));
                                ui.label(format!("Scenes: {}", character.scenes));
                                ui.add(
                                    egui::ProgressBar::new(
                                        character.dialogue_words as f32 / total as f32,
                                    )
                                    .desired_width(190.0)
                                    .fill(TEAL)
                                    .text(format!(
                                        "{}% of dialogue",
                                        character.dialogue_words * 100 / total
                                    )),
                                );
                            });
                            ui.label(format!(
                                "Pages: {}",
                                if character.pages.is_empty() {
                                    "—".into()
                                } else {
                                    character.pages.join(", ")
                                }
                            ));
                            ui.label(format!(
                                "Locations: {}",
                                if character.locations.is_empty() {
                                    "—".into()
                                } else {
                                    character.locations.join(" · ")
                                }
                            ));
                        });
                }
                ui.add_space(25.0);
                ui.heading("Scene report");
                ui.add_space(10.0);
                for s in self.session.document.scenes() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(&s.number).color(color(s.color)));
                        if ui.link(&s.heading).clicked() {
                            self.select(s.id);
                            self.view = View::Pages;
                        }
                        ui.label(
                            RichText::new(format!(
                                "{} words · {}",
                                s.word_count,
                                s.characters.join(", ")
                            ))
                            .size(11.0)
                            .color(palette.muted),
                        );
                    });
                }
                ui.add_space(25.0);
                ui.heading("Production breakdown");
                if ui.button("Export Breakdown CSV").clicked() {
                    self.file_action = Some(FileAction::ExportSchedule);
                }
                for s in self.session.document.scenes() {
                    ui.label(RichText::new(&s.heading).strong());
                    for t in self.session.document.tags.iter().filter(|t| {
                        self.session
                            .document
                            .index(t.paragraph)
                            .is_some_and(|i| i >= s.start && i < s.end)
                    }) {
                        ui.label(format!("{}: {}", t.category, t.item));
                    }
                }
                ui.add_space(25.0);
                ui.heading("Open notes");
                let notes = self.session.document.notes.clone();
                for n in notes.iter().filter(|n| !n.resolved) {
                    if ui.link(&n.text).clicked() {
                        self.select(n.paragraph);
                        self.view = View::Pages;
                    }
                }
                if notes.iter().all(|n| n.resolved) {
                    ui.label(RichText::new("No unresolved notes.").color(palette.muted));
                }
            });
    }

    fn novel_reports(&mut self, ui: &mut egui::Ui) {
        let palette = self.palette();
        let document = &self.session.document;
        let scenes = document.index_cards();
        let chapters = scenes
            .iter()
            .filter(|scene| {
                !document
                    .paragraphs
                    .get(scene.start)
                    .is_some_and(|p| document.element_name(p) == "Part Heading")
            })
            .collect::<Vec<_>>();
        let parts = scenes.len().saturating_sub(chapters.len());
        let total_words = document.word_count();
        let page_count = self.session.layout.pages.len();
        let current_goal = document.page_goal;
        let target_pages = current_goal.max(1);
        let target_words = target_pages.saturating_mul(250);
        let progress = (page_count as f32 / target_pages as f32).clamp(0.0, 1.0);
        let outlined = chapters
            .iter()
            .filter(|scene| !scene.synopsis.trim().is_empty())
            .count();
        let approx_reading_minutes = total_words.div_ceil(250).max(1);

        egui::ScrollArea::vertical()
            .id_salt("novel-writing-stats")
            .show(ui, |ui| {
                ui.label(
                    RichText::new("A clear view of the book taking shape.")
                        .size(21.0)
                        .strong()
                        .color(palette.ink),
                );
                ui.add_space(14.0);
                stat_grid_row(
                    ui,
                    "Words",
                    &format_count(total_words),
                    "Book pages",
                    &format_count(page_count),
                    palette,
                    palette.accent,
                );
                stat_grid_row(
                    ui,
                    "Chapters",
                    &format_count(chapters.len()),
                    "Parts",
                    &format_count(parts),
                    palette,
                    palette.accent,
                );
                stat_grid_row(
                    ui,
                    "Reading time",
                    &format!("~{approx_reading_minutes} min"),
                    "Word estimate",
                    &scrupulous_studio_doc::round_manuscript_words(total_words),
                    palette,
                    palette.accent,
                );

                section_header(ui, "Book Goal", None, palette, palette.accent);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{page_count} of {target_pages} pages"))
                            .size(12.0)
                            .strong()
                            .color(palette.ink),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("about {} words", format_count(target_words)))
                                .size(10.0)
                                .color(palette.muted),
                        );
                    });
                });
                ui.add(
                    egui::ProgressBar::new(progress)
                        .desired_width(ui.available_width())
                        .desired_height(8.0)
                        .fill(palette.accent),
                );
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Page goal").size(9.5).color(palette.muted));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let mut goal = current_goal.clamp(1, 1000);
                        let response = ui.add(
                            egui::DragValue::new(&mut goal)
                                .range(1..=1000)
                                .suffix(" pages")
                                .speed(1),
                        );
                        self.control_rects
                            .insert("Novel Page Goal".into(), response.rect);
                        if response.changed() {
                            self.command(Command::SetGoal { pages: goal });
                        }
                    });
                });

                section_header(ui, "Outline Progress", None, palette, palette.accent);
                ui.label(
                    RichText::new(format!(
                        "{outlined} of {} chapters have an outline note.",
                        chapters.len()
                    ))
                    .size(10.5)
                    .color(palette.muted),
                );
                let outline_progress = if chapters.is_empty() {
                    0.0
                } else {
                    outlined as f32 / chapters.len() as f32
                };
                ui.add(
                    egui::ProgressBar::new(outline_progress)
                        .desired_width(ui.available_width())
                        .desired_height(5.0)
                        .fill(palette.accent.gamma_multiply(0.78)),
                );
                ui.add_space(8.0);
                let outline = ui.button("Open Chapter Outline");
                self.control_rects
                    .insert("Open Novel Chapter Outline".into(), outline.rect);
                if outline.clicked() {
                    self.view = View::Cards;
                    self.card_mode = IndexCardMode::Summary;
                }

                let chapter_count = chapters.len().to_string();
                section_header(
                    ui,
                    "Chapters",
                    Some(&chapter_count),
                    palette,
                    palette.accent,
                );
                let mut open = None;
                for (index, scene) in chapters.iter().enumerate() {
                    let row = egui::Frame::NONE
                        .fill(palette.lane.gamma_multiply(0.48))
                        .stroke(Stroke::new(0.7, palette.line))
                        .inner_margin(egui::Margin::symmetric(9, 7))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("{:02}", index + 1))
                                        .size(10.0)
                                        .strong()
                                        .color(palette.accent),
                                );
                                ui.label(
                                    RichText::new(if scene.heading.trim().is_empty() {
                                        "Untitled chapter"
                                    } else {
                                        scene.heading.as_str()
                                    })
                                    .font(document_display_font(
                                        &self.session.document,
                                        13.0,
                                        &scrupulous_studio_doc::TextStyle {
                                            bold: true,
                                            ..Default::default()
                                        },
                                    ))
                                    .color(palette.ink),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(format!("{} words", scene.word_count))
                                                .size(9.5)
                                                .color(palette.muted),
                                        );
                                    },
                                );
                            });
                            if !scene.synopsis.trim().is_empty() {
                                ui.label(
                                    RichText::new(&scene.synopsis)
                                        .size(9.5)
                                        .color(palette.muted),
                                );
                            }
                        });
                    let response = ui.interact(
                        row.response.rect,
                        egui::Id::unique(("novel-report-chapter", scene.id)),
                        Sense::click(),
                    );
                    self.control_rects.insert(
                        format!("Novel Report Chapter {}", scene.id),
                        row.response.rect,
                    );
                    if response.clicked() {
                        open = Some(scene.id);
                    }
                    ui.add_space(4.0);
                }
                if let Some(id) = open {
                    self.select(id);
                    self.view = View::Pages;
                }
            });
    }
}
