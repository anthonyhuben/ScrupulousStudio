use crate::*;
use egui::{Align2, Pos2, Rect, Sense, Stroke};

const CARD_WIDTH: f32 = 348.0;
const CARD_HEIGHT: f32 = 438.0;
const GAP: f32 = 24.0;
const INSET: f32 = 24.0;

fn mapping_id(scene: Id, field: &str) -> egui::Id {
    egui::Id::unique(("scene-mapping", scene, field))
}

fn line(ui: &egui::Ui, rect: Rect, text: &str, size: f32, color: Color32, bold: bool) {
    let font = ui_font(
        size,
        &scrupulous_studio_doc::TextStyle {
            bold,
            ..Default::default()
        },
    );
    let mut job = egui::text::LayoutJob::simple(text.into(), font, color, rect.width());
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    job.wrap.overflow_character = Some('…');
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(rect.min, galley, color);
}

impl ScriptApp {
    pub(crate) fn scene_mapping(&mut self, ui: &mut egui::Ui) {
        let palette = self.palette();
        let scenes = self.session.document.index_cards();
        let mapped = scenes
            .iter()
            .filter(|scene| {
                self.session
                    .document
                    .scene_mappings
                    .get(&scene.id)
                    .is_some_and(|mapping| {
                        [&mapping.intention, &mapping.obstacle, &mapping.reaction]
                            .iter()
                            .all(|text| !text.trim().is_empty())
                    })
            })
            .count();
        egui::Frame::NONE
            .fill(palette.chrome)
            .inner_margin(egui::Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Scene Mapping").size(18.0).strong());
                    ui.add_space(8.0);
                    ui.label(
                        RichText::new(format!("{mapped} / {} mapped", scenes.len()))
                            .size(11.0)
                            .color(palette.muted),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let response = ui.add_enabled(
                            !scenes.is_empty(),
                            egui::Button::new("Arrange in Script Order"),
                        );
                        self.control_rects
                            .insert("Arrange Scene Mapping".into(), response.rect);
                        if response.clicked() {
                            self.run_menu_action(MenuAction::ArrangeSceneMappings, ui.ctx());
                        }
                    });
                });
                ui.label(
                    RichText::new("Intention · Obstacle · Reaction")
                        .size(11.5)
                        .color(palette.muted),
                );
            });
        if scenes.is_empty() {
            ui.centered_and_justified(|ui| {
                ui.label(
                    RichText::new("Add a Scene Heading in your screenplay to begin mapping.")
                        .color(palette.muted),
                );
            });
            return;
        }
        let zoom = self.scene_mapping_zoom.clamp(0.25, 2.0);
        let columns = (((ui.available_width() / zoom - INSET * 2.0 + GAP) / (CARD_WIDTH + GAP))
            .floor() as usize)
            .clamp(1, 4);
        let positions: Vec<_> = scenes
            .iter()
            .enumerate()
            .map(|(i, scene)| {
                if let Some((id, position)) = self.scene_mapping_drag
                    && id == scene.id
                {
                    position
                } else if let Some(position) = self
                    .session
                    .document
                    .scene_mappings
                    .get(&scene.id)
                    .and_then(|mapping| mapping.position)
                {
                    Pos2::new(position[0], position[1])
                } else {
                    Pos2::new(
                        INSET + (i % columns) as f32 * (CARD_WIDTH + GAP),
                        INSET + (i / columns) as f32 * (CARD_HEIGHT + GAP),
                    )
                }
            })
            .collect();
        let size = Vec2::new(
            positions
                .iter()
                .map(|position| (position.x + CARD_WIDTH + INSET) * zoom)
                .fold(ui.available_width(), f32::max),
            positions
                .iter()
                .map(|position| (position.y + CARD_HEIGHT + INSET) * zoom)
                .fold(ui.available_height(), f32::max),
        );
        let mut changes = Vec::new();
        let mut open_scene = None;
        egui::ScrollArea::both()
            .id_salt(("scene-mapping-board", self.active_document))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let (canvas, response) = ui.allocate_exact_size(size, Sense::click());
                self.control_rects
                    .insert("Scene Mapping canvas".into(), canvas);
                let painter = ui.painter_at(canvas);
                let background = if self.dark {
                    Color32::from_rgb(34, 34, 36)
                } else {
                    Color32::from_rgb(241, 242, 244)
                };
                let grid = if self.dark {
                    Color32::from_rgb(51, 51, 55)
                } else {
                    Color32::from_rgb(222, 224, 228)
                };
                painter.rect_filled(canvas, 0, background);
                let visible = canvas.intersect(ui.clip_rect());
                let step = 32.0 * zoom;
                for x in ((visible.left() - canvas.left()) / step).floor() as i32
                    ..=((visible.right() - canvas.left()) / step).ceil() as i32
                {
                    let x = canvas.left() + x as f32 * step;
                    painter.line_segment(
                        [Pos2::new(x, visible.top()), Pos2::new(x, visible.bottom())],
                        Stroke::new(0.5, grid),
                    );
                }
                for y in ((visible.top() - canvas.top()) / step).floor() as i32
                    ..=((visible.bottom() - canvas.top()) / step).ceil() as i32
                {
                    let y = canvas.top() + y as f32 * step;
                    painter.line_segment(
                        [Pos2::new(visible.left(), y), Pos2::new(visible.right(), y)],
                        Stroke::new(0.5, grid),
                    );
                }
                response.context_menu(|ui| {
                    if ui.button("Arrange in Script Order").clicked() {
                        self.command(Command::ArrangeSceneMappings);
                        ui.close();
                    }
                    ui.checkbox(&mut self.board_snap, "Grid Snapping");
                });
                for (scene, position) in scenes.iter().zip(positions) {
                    let rect = Rect::from_min_size(
                        canvas.min + position.to_vec2() * zoom,
                        Vec2::new(CARD_WIDTH, CARD_HEIGHT) * zoom,
                    );
                    let focused = ui.ctx().memory(|memory| {
                        ["Intention", "Obstacle", "Reaction"]
                            .iter()
                            .any(|field| memory.has_focus(mapping_id(scene.id, field)))
                    });
                    if !ui.is_rect_visible(rect)
                        && !focused
                        && !self
                            .scene_mapping_drag
                            .is_some_and(|(id, _)| id == scene.id)
                    {
                        continue;
                    }
                    self.control_rects
                        .insert(format!("Scene Mapping card {}", scene.id), rect);
                    let selected = self.session.selected == scene.id;
                    let fill = palette.paper;
                    let dark_card = fill.r() < 115;
                    let ink = palette.paper_ink;
                    let muted = palette.paper_muted;
                    painter.rect_filled(rect, 4, fill);
                    painter.rect_stroke(
                        rect,
                        4,
                        Stroke::new(
                            if selected { 1.5 } else { 0.8 },
                            if selected {
                                Color32::from_rgb(70, 132, 194)
                            } else {
                                grid
                            },
                        ),
                        egui::StrokeKind::Inside,
                    );
                    let accent = if scene.omitted {
                        muted
                    } else if dark_card {
                        Color32::from_rgb(112, 169, 223)
                    } else {
                        Color32::from_rgb(70, 132, 194)
                    };
                    painter.rect_filled(
                        Rect::from_min_size(rect.min, Vec2::new(CARD_WIDTH * zoom, 3.0 * zoom)),
                        0,
                        accent,
                    );
                    let local = |x, y, width, height| {
                        Rect::from_min_size(
                            rect.min + Vec2::new(x, y) * zoom,
                            Vec2::new(width, height) * zoom,
                        )
                    };
                    let header = local(14.0, 12.0, CARD_WIDTH - 28.0, 55.0);
                    let drag = ui.interact(
                        header,
                        mapping_id(scene.id, "drag"),
                        Sense::click_and_drag(),
                    );
                    self.control_rects
                        .insert(format!("Scene Mapping header {}", scene.id), header);
                    line(
                        ui,
                        local(14.0, 13.0, CARD_WIDTH - 28.0, 17.0),
                        &format!(
                            "SCENE {}{}",
                            scene.number,
                            if scene.omitted { " · OMITTED" } else { "" }
                        ),
                        10.5 * zoom,
                        muted,
                        false,
                    );
                    line(
                        ui,
                        local(14.0, 32.0, CARD_WIDTH - 28.0, 30.0),
                        if scene.heading.is_empty() {
                            "Untitled Scene"
                        } else {
                            &scene.heading
                        },
                        13.0 * zoom,
                        ink,
                        true,
                    );
                    if drag.clicked() || drag.drag_started() {
                        self.session.select(scene.id);
                    }
                    if drag.double_clicked() {
                        open_scene = Some(scene.id);
                    }
                    if drag.drag_started() {
                        self.session.end_typing_group();
                        self.scene_mapping_drag = Some((scene.id, position));
                    }
                    if drag.dragged()
                        && let Some((id, mut position)) = self.scene_mapping_drag
                        && id == scene.id
                    {
                        position += drag.drag_delta() / zoom;
                        position.x = position.x.clamp(0.0, 99_000.0);
                        position.y = position.y.clamp(0.0, 99_000.0);
                        self.scene_mapping_drag = Some((id, position));
                        ui.ctx().request_repaint();
                    }
                    let mut mapping = self
                        .session
                        .document
                        .scene_mappings
                        .get(&scene.id)
                        .cloned()
                        .unwrap_or_default();
                    let mut changed = false;
                    if drag.drag_stopped()
                        && let Some((id, position)) = self.scene_mapping_drag.take()
                        && id == scene.id
                    {
                        let snap = |coordinate: f32| {
                            if self.board_snap {
                                (coordinate / 16.0).round() * 16.0
                            } else {
                                coordinate
                            }
                        };
                        mapping.position = Some([
                            snap(position.x).clamp(0.0, 99_000.0),
                            snap(position.y).clamp(0.0, 99_000.0),
                        ]);
                        self.session.end_typing_group();
                        changed = true;
                    }
                    drag.on_hover_text("Drag to arrange · Double-click to open scene")
                        .on_hover_cursor(egui::CursorIcon::Grab);
                    for (i, (label, hint, text, accent)) in [
                        (
                            "Intention",
                            "What does the character want, need, or strive for?",
                            &mut mapping.intention,
                            Color32::from_rgb(63, 133, 153),
                        ),
                        (
                            "Obstacle",
                            "What or who stands in the way of that goal?",
                            &mut mapping.obstacle,
                            theme::secondary_accent(ui.visuals().dark_mode),
                        ),
                        (
                            "Reaction",
                            "What do they do as a result, or instead?",
                            &mut mapping.reaction,
                            Color32::from_rgb(137, 108, 180),
                        ),
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        let accent = if dark_card {
                            accent.lerp_to_gamma(Color32::WHITE, 0.35)
                        } else {
                            accent
                        };
                        let top = 76.0 + i as f32 * 105.0;
                        let field = local(14.0, top, CARD_WIDTH - 28.0, 96.0);
                        painter.rect_filled(field, 3, fill.lerp_to_gamma(accent, 0.055));
                        painter.rect_filled(local(14.0, top + 2.0, 2.0, 92.0), 0, accent);
                        line(
                            ui,
                            local(25.0, top + 7.0, CARD_WIDTH - 50.0, 17.0),
                            label,
                            11.0 * zoom,
                            accent,
                            true,
                        );
                        let edit_rect = local(25.0, top + 28.0, CARD_WIDTH - 50.0, 60.0);
                        let response = ui
                            .scope_builder(egui::UiBuilder::new().max_rect(edit_rect), |ui| {
                                ui.set_clip_rect(edit_rect.intersect(ui.clip_rect()));
                                ui.visuals_mut().text_cursor.stroke.color = ink;
                                ui.visuals_mut().weak_text_color = Some(muted);
                                egui::ScrollArea::vertical()
                                    .id_salt(mapping_id(scene.id, label))
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.add(
                                            egui::TextEdit::multiline(text)
                                                .id(mapping_id(scene.id, label))
                                                .font(ui_font(12.0 * zoom, &Default::default()))
                                                .text_color(ink)
                                                .hint_text(hint)
                                                .char_limit(16_384)
                                                .desired_width(edit_rect.width())
                                                .desired_rows(3)
                                                .min_size(edit_rect.size())
                                                .margin(0)
                                                .frame(Frame::NONE),
                                        )
                                    })
                                    .inner
                            })
                            .inner;
                        self.control_rects
                            .insert(format!("Scene Mapping {label} {}", scene.id), edit_rect);
                        if response.has_focus() {
                            self.session.select(scene.id);
                        }
                        if response.gained_focus() || response.lost_focus() {
                            self.session.end_typing_group();
                        }
                        changed |= response.changed();
                    }
                    let complete = [&mapping.intention, &mapping.obstacle, &mapping.reaction]
                        .iter()
                        .filter(|text| !text.trim().is_empty())
                        .count();
                    line(
                        ui,
                        local(16.0, 410.0, 110.0, 20.0),
                        &format!("{complete} of 3 elements"),
                        10.0 * zoom,
                        muted,
                        false,
                    );
                    let link_rect = local(CARD_WIDTH - 150.0, 404.0, 134.0, 27.0);
                    let link = ui.interact(link_rect, mapping_id(scene.id, "open"), Sense::click());
                    painter.text(
                        link_rect.right_center(),
                        Align2::RIGHT_CENTER,
                        format!(
                            "Open Scene · p.{}",
                            self.session.layout.page_for(scene.id).unwrap_or(1)
                        ),
                        FontId::proportional(10.5 * zoom),
                        accent,
                    );
                    self.control_rects
                        .insert(format!("Scene Mapping open {}", scene.id), link_rect);
                    if link.clicked() {
                        open_scene = Some(scene.id);
                    }
                    link.on_hover_cursor(egui::CursorIcon::PointingHand);
                    if changed {
                        changes.push(Command::SetSceneMapping {
                            scene: scene.id,
                            mapping,
                        });
                    }
                }
            });
        for change in changes {
            self.command(change);
        }
        if let Some(id) = open_scene {
            self.select(id);
            self.show_script_view();
        }
    }
}
