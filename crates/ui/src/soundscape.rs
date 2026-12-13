//! Ambient soundscapes and recorded instrument notes for writing.
use crate::*;
use egui::{
    Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
    epaint::PathShape,
};
use icons::Icon;

const DARK_BG: Color32 = Color32::from_rgb(46, 46, 48);
const DARK_BORDER: Color32 = Color32::from_rgb(72, 72, 76);
const GREEN_BORDER: Color32 = Color32::from_rgb(112, 175, 96);
const GREEN_CURSOR: Color32 = Color32::from_rgb(153, 238, 125);

impl ScriptApp {
    pub fn take_musical_notes(&mut self) -> Vec<MusicalNote> {
        std::mem::take(&mut self.musical_notes)
    }

    pub(crate) fn musical_keys_input(&self, ctx: &egui::Context) -> Vec<MusicalNote> {
        if !self.soundscapes.musical_keys_active() || !self.typing_sound_input_allowed(ctx) {
            return Vec::new();
        }
        ctx.input(|input| {
            input
                .events
                .iter()
                .filter_map(|event| match event {
                    egui::Event::Text(text) | egui::Event::Ime(egui::ImeEvent::Commit(text)) => {
                        Some(text.chars())
                    }
                    _ => None,
                })
                .flatten()
                .filter_map(MusicalNote::for_character)
                .take(16)
                .collect()
        })
    }

    pub fn toggle_soundscapes(&mut self) {
        self.soundscapes.enabled = !self.soundscapes.enabled;
        self.status = if self.soundscapes.enabled {
            "Soundscapes enabled".into()
        } else {
            "Soundscapes muted".into()
        };
    }

    pub(crate) fn render_soundscape_popover(&mut self, ctx: &egui::Context) {
        if !self.soundscapes_open {
            return;
        }

        // Close on Escape
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.soundscapes_open = false;
            return;
        }

        let screen = ctx.content_rect();
        let anchor_rect = self
            .control_rects
            .get("Soundscapes")
            .copied()
            .unwrap_or_else(|| {
                Rect::from_min_size(
                    Pos2::new(screen.right() - 526.0, screen.bottom() - 24.0),
                    Vec2::new(24.0, 22.0),
                )
            });

        // Compute Popover Rect
        let width = 338.0;
        let height = 366.0;
        let arrow_h = 9.0;
        let arrow_w = 10.0;
        let pad_x = 18.0;
        let pad_top = 14.0;
        let pad_bottom = 16.0;

        let anchor_top = anchor_rect.top();
        let bottom = (anchor_top - arrow_h - 2.0).max(height + 10.0);
        let top = bottom - height;
        let left = (anchor_rect.center().x - width / 2.0)
            .clamp(10.0, (screen.right() - width - 10.0).max(10.0));
        let popover_rect = Rect::from_min_size(Pos2::new(left, top), Vec2::new(width, height));
        let arrow_x = anchor_rect
            .center()
            .x
            .clamp(popover_rect.left() + 24.0, popover_rect.right() - 24.0);

        // Outside click to dismiss (excluding popover and anchor button)
        if ctx.input(|i| i.pointer.any_pressed())
            && let Some(pos) = ctx.input(|i| i.pointer.interact_pos())
        {
            let expanded_popover = popover_rect.expand(arrow_h);
            if !expanded_popover.contains(pos) && !anchor_rect.contains(pos) {
                self.soundscapes_open = false;
                return;
            }
        }

        self.control_rects
            .insert("Soundscape Popover".into(), popover_rect);
        self.control_rects
            .insert("Soundscape Settings Window".into(), popover_rect);

        // Render Area
        egui::Area::new(egui::Id::unique("soundscape-popover"))
            .order(egui::Order::Foreground)
            .fixed_pos(popover_rect.min)
            .constrain(false)
            .show(ctx, |ui| {
                ui.set_clip_rect(screen);
                let painter = ui.painter();

                // 1. Shadows
                painter.rect_filled(
                    popover_rect.expand(6.0),
                    CornerRadius::ZERO,
                    Color32::from_black_alpha(30),
                );
                painter.rect_filled(
                    popover_rect.expand(2.0),
                    CornerRadius::ZERO,
                    Color32::from_black_alpha(45),
                );

                // 2. Card background & arrow polygon
                painter.rect_filled(popover_rect, CornerRadius::ZERO, DARK_BG);
                let tip = Pos2::new(arrow_x, popover_rect.bottom() + arrow_h);
                let base_left = Pos2::new(arrow_x - arrow_w, popover_rect.bottom() - 1.0);
                let base_right = Pos2::new(arrow_x + arrow_w, popover_rect.bottom() - 1.0);
                painter.add(PathShape::convex_polygon(
                    vec![base_left, base_right, tip],
                    DARK_BG,
                    Stroke::NONE,
                ));

                // 3. Card stroke
                painter.rect_stroke(
                    popover_rect,
                    CornerRadius::ZERO,
                    Stroke::new(1.0, DARK_BORDER),
                    StrokeKind::Inside,
                );

                // Clear stroke along arrow base
                painter.rect_filled(
                    Rect::from_min_max(
                        Pos2::new(arrow_x - arrow_w + 1.0, popover_rect.bottom() - 2.0),
                        Pos2::new(arrow_x + arrow_w - 1.0, popover_rect.bottom() + 0.5),
                    ),
                    CornerRadius::ZERO,
                    DARK_BG,
                );

                // Draw arrow stroke
                painter.line_segment(
                    [Pos2::new(arrow_x - arrow_w, popover_rect.bottom()), tip],
                    Stroke::new(1.0, DARK_BORDER),
                );
                painter.line_segment(
                    [tip, Pos2::new(arrow_x + arrow_w, popover_rect.bottom())],
                    Stroke::new(1.0, DARK_BORDER),
                );

                // 4. Close '✕' button
                let close_rect = Rect::from_center_size(
                    Pos2::new(popover_rect.right() - 18.0, popover_rect.top() + 18.0),
                    Vec2::new(20.0, 20.0),
                );
                let close_resp =
                    ui.interact(close_rect, egui::Id::unique("soundscape-close"), Sense::click());
                if close_resp.hovered() {
                    painter.circle_filled(close_rect.center(), 10.0, Color32::from_white_alpha(20));
                }
                let icon_color = if close_resp.hovered() {
                    Color32::WHITE
                } else {
                    Color32::from_rgb(140, 140, 145)
                };
                icons::draw(painter, close_rect.shrink(3.0), Icon::Close, icon_color, DARK_BG);
                self.control_rects
                    .insert("Close Soundscape Settings".into(), close_rect);
                self.control_rects
                    .insert("Close Soundscape Popover".into(), close_rect);
                if close_resp.clicked() {
                    self.soundscapes_open = false;
                }

                // Inner UI controls
                ui.horizontal(|ui| {
                    ui.add_space(pad_x);
                    ui.allocate_ui_with_layout(
                        Vec2::new(width - pad_x * 2.0, height - pad_bottom),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.add_space(pad_top);
                            ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.5);
                            ui.spacing_mut().slider_width = 140.0;

                    // Header row: Title + Master ON/OFF toggle
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Soundscapes").color(Color32::WHITE).strong().size(13.5));
                        let (btn_text, btn_color, btn_bg) = if self.soundscapes.enabled {
                            ("ON", GREEN_CURSOR, Color32::from_rgb(45, 75, 42))
                        } else {
                            ("OFF", Color32::from_rgb(160, 160, 165), Color32::from_rgb(52, 52, 56))
                        };
                        let btn = egui::Button::new(RichText::new(btn_text).color(btn_color).size(11.0))
                            .fill(btn_bg)
                            .stroke(Stroke::new(1.0, if self.soundscapes.enabled { GREEN_BORDER } else { DARK_BORDER }));
                        let r = ui.add(btn);
                        self.control_rects.insert("Soundscapes Enabled".into(), r.rect);
                        if r.clicked() {
                            self.toggle_soundscapes();
                        }
                    });

                    // Master volume slider
                    let mut master_pct = self.soundscapes.master_volume * 100.0;
                    ui.horizontal(|ui| {
                        let (prefix_rect, _) =
                            ui.allocate_exact_size(Vec2::new(88.0, 18.0), Sense::hover());
                        let icon_rect = Rect::from_center_size(
                            Pos2::new(prefix_rect.left() + 27.0, prefix_rect.center().y),
                            Vec2::splat(15.0),
                        );
                        let icon_color = if self.soundscapes.enabled {
                            GREEN_CURSOR
                        } else {
                            Color32::from_rgb(120, 120, 125)
                        };
                        icons::draw(
                            ui.painter(),
                            icon_rect,
                            Icon::Soundscapes,
                            icon_color,
                            DARK_BG,
                        );
                        ui.painter().text(
                            Pos2::new(prefix_rect.left() + 40.0, prefix_rect.center().y),
                            Align2::LEFT_CENTER,
                            "Volume",
                            FontId::proportional(11.5),
                            Color32::from_rgb(200, 200, 205),
                        );
                        let r = ui.add(
                            egui::Slider::new(&mut master_pct, 0.0..=100.0)
                                .suffix("%")
                                .max_decimals(0),
                        );
                        if r.changed() {
                            self.soundscapes.master_volume = master_pct / 100.0;
                        }
                        self.control_rects
                            .insert("Soundscapes Master Volume".into(), r.rect);
                    });

                    let label_color = Color32::from_rgb(200, 200, 205);
                    let typing_only = ui.checkbox(
                        &mut self.soundscapes.typing_only,
                        RichText::new("Play only while typing").color(label_color).small(),
                    );
                    self.control_rects
                        .insert("Soundscapes Typing Only".into(), typing_only.rect);

                    ui.horizontal(|ui| {
                        let musical_keys = ui
                            .checkbox(
                                &mut self.soundscapes.musical_keys_enabled,
                                RichText::new("Musical Keys").color(label_color).small(),
                            )
                            .on_hover_text("Play an instrument note for each letter, digit, symbol, or space you type.");
                        self.control_rects
                            .insert("Soundscapes Musical Keys".into(), musical_keys.rect);

                        let instrument = &mut self.soundscapes.musical_keys_instrument;
                        let picker = egui::ComboBox::from_id_salt("musical-keys-instrument")
                            .width(100.0)
                            .selected_text(RichText::new(instrument.label()).small())
                            .show_ui(ui, |ui| {
                                for choice in MusicalInstrument::ALL {
                                    let option = ui.selectable_value(instrument, choice, choice.label());
                                    self.control_rects.insert(
                                        format!("Musical Keys {}", choice.label()),
                                        option.rect,
                                    );
                                }
                            });
                        self.control_rects
                            .insert("Musical Keys Instrument".into(), picker.response.rect);
                        });

                    ui.separator();

                    ui.label(
                        RichText::new("Ambient Layers")
                            .color(Color32::from_rgb(170, 170, 175))
                            .small()
                            .strong(),
                    );

                    let mut layers: [(Icon, &str, &str, Color32, &mut bool, &mut f32); 5] = [
                        (
                            Icon::SoundscapeRain,
                            "Rain",
                            "Soundscapes Rain",
                            Color32::from_rgb(140, 205, 255),
                            &mut self.soundscapes.rain_enabled,
                            &mut self.soundscapes.rain_volume,
                        ),
                        (
                            Icon::SoundscapeCafe,
                            "Cafe",
                            "Soundscapes Cafe",
                            theme::secondary_accent(true),
                            &mut self.soundscapes.cafe_enabled,
                            &mut self.soundscapes.cafe_volume,
                        ),
                        (
                            Icon::SoundscapeFire,
                            "Fire",
                            "Soundscapes Fire",
                            theme::ACCENT_DARK,
                            &mut self.soundscapes.fire_enabled,
                            &mut self.soundscapes.fire_volume,
                        ),
                        (
                            Icon::SoundscapeThunder,
                            "Thunder",
                            "Soundscapes Thunder",
                            Color32::from_rgb(255, 225, 90),
                            &mut self.soundscapes.thunder_enabled,
                            &mut self.soundscapes.thunder_volume,
                        ),
                        (
                            Icon::SoundscapeWind,
                            "Wind",
                            "Soundscapes Wind",
                            Color32::from_rgb(170, 230, 225),
                            &mut self.soundscapes.wind_enabled,
                            &mut self.soundscapes.wind_volume,
                        ),
                    ];

                    for (icon, label, key_prefix, tint, enabled, volume) in &mut layers {
                        ui.horizontal(|ui| {
                            let (toggle_rect, toggle_resp) =
                                ui.allocate_exact_size(Vec2::new(88.0, 18.0), Sense::click());
                            if toggle_resp.clicked() {
                                **enabled = !**enabled;
                            }
                            if toggle_resp.hovered() {
                                ui.painter().rect_filled(
                                    toggle_rect,
                                    3.0,
                                    Color32::from_white_alpha(12),
                                );
                            }

                            let active = **enabled && self.soundscapes.enabled;

                            // 1. Checkbox box
                            let box_rect = Rect::from_center_size(
                                Pos2::new(toggle_rect.left() + 8.0, toggle_rect.center().y),
                                Vec2::splat(14.0),
                            );
                            if **enabled {
                                ui.painter().rect_filled(box_rect, 2.0, Color32::from_rgb(74, 170, 45));
                                ui.painter().rect_stroke(
                                    box_rect,
                                    2.0,
                                    Stroke::new(1.0, Color32::from_rgb(60, 150, 35)),
                                    StrokeKind::Inside,
                                );
                                let p1 = Pos2::new(box_rect.left() + 3.0, box_rect.top() + 7.0);
                                let p2 = Pos2::new(box_rect.left() + 5.5, box_rect.top() + 10.0);
                                let p3 = Pos2::new(box_rect.left() + 11.0, box_rect.top() + 3.5);
                                ui.painter().line_segment([p1, p2], Stroke::new(1.6, Color32::WHITE));
                                ui.painter().line_segment([p2, p3], Stroke::new(1.6, Color32::WHITE));
                            } else {
                                ui.painter().rect_filled(box_rect, 2.0, Color32::from_rgb(38, 38, 40));
                                ui.painter().rect_stroke(
                                    box_rect,
                                    2.0,
                                    Stroke::new(1.0, DARK_BORDER),
                                    StrokeKind::Inside,
                                );
                            }

                            // 2. Sound Effect Icon
                            let icon_rect = Rect::from_center_size(
                                Pos2::new(toggle_rect.left() + 27.0, toggle_rect.center().y),
                                Vec2::splat(15.0),
                            );
                            let icon_color = if active {
                                *tint
                            } else {
                                Color32::from_rgb(120, 120, 125)
                            };
                            icons::draw(ui.painter(), icon_rect, *icon, icon_color, DARK_BG);

                            // 3. Sound Effect Label
                            let text_color = if active {
                                Color32::WHITE
                            } else {
                                Color32::from_rgb(160, 160, 165)
                            };
                            ui.painter().text(
                                Pos2::new(toggle_rect.left() + 40.0, toggle_rect.center().y),
                                Align2::LEFT_CENTER,
                                *label,
                                FontId::proportional(11.5),
                                text_color,
                            );

                            self.control_rects
                                .insert(format!("{key_prefix} Enabled"), toggle_rect);

                            // 4. Volume Slider
                            let mut pct = **volume * 100.0;
                            let r = ui.add_enabled(
                                active,
                                egui::Slider::new(&mut pct, 0.0..=100.0)
                                    .suffix("%")
                                    .max_decimals(0),
                            );
                            if r.changed() {
                                **volume = pct / 100.0;
                            }
                            self.control_rects
                                .insert(format!("{key_prefix} Volume"), r.rect);
                        });
                    }

                    if let Some(message) = &self.soundscapes_audio_status {
                        if message.starts_with("Audio unavailable:") {
                            ui.add_space(4.0);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(message)
                                        .small()
                                        .color(Color32::from_rgb(220, 100, 100)),
                                )
                                .truncate(),
                            )
                            .on_hover_text(message);
                        }
                    }
                });
                });
            });
    }
}
