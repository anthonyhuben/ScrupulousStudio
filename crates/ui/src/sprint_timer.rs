//! Writing sprint timer anchored to the status bar stopwatch control.

use crate::{
    ScriptApp, TypewriterSound, UI_BOLD_FONT_FAMILY,
    icons::{self, Icon, Symbol},
    inspector::paint_progress_ring,
    theme::Palette,
};
use egui::{
    Align2, Button, EventFilter, FontFamily, FontId, Id, Key, Modifiers, Pos2, Rect, RichText,
    Sense, Stroke, StrokeKind, TextEdit, WidgetInfo,
    accesskit::{Action, ActionData},
    emath::remap_clamp,
    epaint::PathShape,
    vec2,
};

const WIDTH: f32 = 324.0;
const MAX_MINUTES: u32 = 60;
const MARKERS: [u32; 13] = [1, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50, 55, MAX_MINUTES];

#[derive(Clone, Copy)]
pub(crate) struct SprintTiming {
    elapsed: f64,
    remaining: u32,
    progress: f32,
}

impl SprintTiming {
    fn is_complete(self) -> bool {
        self.remaining == 0
    }

    fn countdown(self) -> String {
        format!("{}:{:02}", self.remaining / 60, self.remaining % 60)
    }

    pub(crate) fn status_text(self, words: usize) -> String {
        if self.is_complete() {
            format!("Sprint Complete! ({words} words written)")
        } else {
            format!(
                "Sprint Timer: {} remaining ({words} words written)",
                self.countdown()
            )
        }
    }
}

impl ScriptApp {
    pub(crate) fn sprint_timing(&self, now: f64) -> Option<SprintTiming> {
        let elapsed = (now - self.sprint_started?).max(0.0);
        let total = f64::from(self.sprint_minutes) * 60.0;
        let remaining = (total - elapsed).max(0.0).ceil() as u32;
        let progress = if remaining == 0 {
            1.0
        } else {
            (elapsed / total) as f32
        };
        Some(SprintTiming {
            elapsed,
            remaining,
            progress,
        })
    }

    pub(crate) fn update_sprint_timer(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let timing = self.sprint_timing(now);
        if let Some(timing) = timing {
            if !timing.is_complete() {
                ctx.request_repaint_after(std::time::Duration::from_millis(250));
            } else if !self.sprint_notified {
                self.sprint_notified = true;
                if self.typewriter.sounds {
                    self.typewriter_sounds.push(TypewriterSound::Return);
                }
            }
        }
        self.render_sprint_timer_popover(ctx, now, timing);
    }

    pub(crate) fn paint_sprint_status(
        &mut self,
        ui: &mut egui::Ui,
        available: Rect,
        palette: Palette,
        timing: SprintTiming,
    ) -> f32 {
        let width = available.width().min(124.0);
        let (rect, reserved) = if width >= 84.0 {
            (
                Rect::from_min_max(available.right_top() - vec2(width, 0.0), available.max),
                width,
            )
        } else {
            let (row, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
            let width = row.width().min(124.0);
            let right = available.right().clamp(row.left() + width, row.right());
            (
                Rect::from_min_size(
                    Pos2::new(right - width, row.top()),
                    vec2(width, row.height()),
                ),
                0.0,
            )
        };
        let label = timing.countdown();
        let font = FontId::new(11.0, FontFamily::Name(UI_BOLD_FONT_FAMILY.into()));
        let center = rect.center().y;
        let painter = ui.painter();
        let rail = Rect::from_min_max(
            Pos2::new(rect.left() + 8.0, center - 2.5),
            Pos2::new(rect.right() - 48.0, center + 2.5),
        );
        painter.rect_filled(rail, 3, palette.line.lerp_to_gamma(palette.muted, 0.3));
        let filled = Rect::from_min_size(
            rail.min,
            vec2(
                (rail.width() * timing.progress).max(2.0).min(rail.width()),
                rail.height(),
            ),
        );
        painter.rect_filled(filled, 3, palette.accent);
        painter.text(
            Pos2::new(rect.right() - 8.0, center),
            Align2::RIGHT_CENTER,
            &label,
            font,
            palette.ink,
        );
        let response = ui.interact(rect, Id::unique("sprint-status-progress"), Sense::hover());
        response.widget_info(|| {
            let mut info = WidgetInfo::labeled(
                egui::Role::ProgressIndicator,
                true,
                format!("Sprint: {label} remaining"),
            );
            info.value = Some(f64::from(timing.progress) * 100.0);
            info
        });
        self.control_rects
            .insert("Sprint Status Progress".into(), rail);
        reserved
    }

    fn render_sprint_timer_popover(
        &mut self,
        ctx: &egui::Context,
        now: f64,
        timing: Option<SprintTiming>,
    ) {
        if !self.sprint_open || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.sprint_open = false;
            self.sprint_custom_open = false;
            return;
        }

        let is_running = timing.is_some();
        let is_complete = timing.is_some_and(SprintTiming::is_complete);

        let screen = ctx.content_rect();
        let anchor = self
            .control_rects
            .get("Sprint Timer")
            .copied()
            .unwrap_or_else(|| {
                Rect::from_min_size(
                    Pos2::new(screen.right() - 430.0, screen.bottom() - 24.0),
                    vec2(24.0, 22.0),
                )
            });
        let anchor_x = anchor.center().x.clamp(screen.left(), screen.right());
        let height = if is_running { 298.0 } else { 342.0 };
        let bounds = screen.shrink(10.0);
        let arrow_h = 8.0;
        let bottom = (anchor.top() - arrow_h - 2.0).min(bounds.bottom());
        let scale = 1.0_f32
            .min(bounds.width() / WIDTH)
            .min((bottom - bounds.top()) / height);
        if scale <= 0.0 {
            return;
        }
        let size = vec2(WIDTH, height) * scale;
        let right_limit = (bounds.right() - size.x).max(bounds.left());
        let left = (anchor_x - size.x / 2.0).clamp(bounds.left(), right_limit);
        let popover = Rect::from_min_size(Pos2::new(left, bottom - size.y), size);

        if ctx.input(|i| {
            i.pointer.any_pressed()
                && i.pointer.interact_pos().is_some_and(|pos| {
                    !popover.expand(arrow_h).contains(pos) && !anchor.contains(pos)
                })
        }) {
            self.sprint_open = false;
            self.sprint_custom_open = false;
            return;
        }

        let palette = self.palette();
        let point = |x, y| popover.min + vec2(x, y) * scale;
        let slot = |x, y, w, h| Rect::from_center_size(point(x, y), vec2(w, h) * scale);
        let font = |size| FontId::proportional(size * scale);
        let bold = |size| FontId::new(size * scale, FontFamily::Name(UI_BOLD_FONT_FAMILY.into()));
        let input_id = Id::unique("sprint-custom-minutes");
        let center_x = WIDTH / 2.0;
        let arrow_x = anchor_x.clamp(
            popover.left() + 20.0 * scale,
            popover.right() - 20.0 * scale,
        );

        self.control_rects
            .insert("Sprint Timer Popover".into(), popover);
        egui::Area::new(Id::unique("sprint-timer-popover"))
            .order(egui::Order::Foreground)
            .fixed_pos(popover.min)
            .constrain(false)
            .show(ctx, |ui| {
                ui.set_clip_rect(screen);
                ui.set_min_size(size + vec2(0.0, arrow_h));
                let painter = ui.painter().clone();
                let stroke = Stroke::new(1.0, palette.line);
                painter.add(ui.visuals().popup_shadow.as_shape(popover, 0));
                painter.rect(popover, 0, palette.chrome, stroke, StrokeKind::Inside);

                let base = Pos2::new(arrow_x, popover.bottom());
                let arrow_w = 9.0 * scale;
                let arrow_left = base - vec2(arrow_w, 0.5);
                let arrow_right = base + vec2(arrow_w, -0.5);
                let tip = base + vec2(0.0, arrow_h);
                painter.add(PathShape::convex_polygon(
                    vec![arrow_left, tip, arrow_right],
                    palette.chrome,
                    Stroke::NONE,
                ));
                painter.add(PathShape::line(vec![arrow_left, tip, arrow_right], stroke));

                let close_rect = slot(WIDTH - 22.0, 24.0, 26.0, 26.0);
                let close = ui.interact(close_rect, Id::unique("sprint-close"), Sense::click());
                close.widget_info(|| {
                    WidgetInfo::labeled(egui::Role::Button, true, "Close Sprint Timer")
                });
                if close.hovered() || close.has_focus() {
                    painter.rect(close_rect, 0, palette.lane, stroke, StrokeKind::Inside);
                }
                icons::draw(
                    &painter,
                    close_rect.shrink(5.0 * scale),
                    Icon::Close,
                    palette.muted,
                    palette.chrome,
                );
                self.control_rects
                    .insert("Close Sprint Timer".into(), close_rect);
                if close.clicked() {
                    self.sprint_open = false;
                    self.sprint_custom_open = false;
                }

                paint_progress_ring(
                    &painter,
                    point(center_x, 142.0),
                    112.0 * scale,
                    10.0 * scale,
                    timing.map_or(0.0, |timing| timing.progress),
                    palette.line,
                    palette.accent,
                );

                let duration = slot(center_x, 108.0, 126.0, 62.0);
                let sunken = ui.visuals().text_edit_bg_color.unwrap_or(palette.lane);
                let mut open_custom = false;
                let custom_open = self.sprint_custom_open && !is_running;
                self.control_rects
                    .insert("Sprint Minutes Box".into(), duration);
                painter.rect(
                    duration,
                    0,
                    sunken,
                    if custom_open {
                        Stroke::new(1.0, palette.accent)
                    } else {
                        stroke
                    },
                    StrokeKind::Inside,
                );

                if custom_open {
                    let input = ui.place(
                        duration.shrink(2.0 * scale),
                        TextEdit::singleline(&mut self.sprint_input)
                            .id(input_id)
                            .font(bold(45.0))
                            .text_color(palette.accent)
                            .frame(egui::Frame::NONE)
                            .align(Align2::CENTER_CENTER)
                            .char_limit(3),
                    );
                    if input.changed() {
                        self.sprint_input.retain(|ch| ch.is_ascii_digit());
                        if let Ok(minutes) = self.sprint_input.parse::<u32>() {
                            self.sprint_minutes = minutes.clamp(1, MAX_MINUTES);
                        }
                    }
                    if input.lost_focus() {
                        self.sprint_input = self.sprint_minutes.to_string();
                    }

                    for (x, label, delta, key) in [
                        (center_x - 84.0, "−", -1, "Sprint Stepper Minus"),
                        (center_x + 84.0, "+", 1, "Sprint Stepper Plus"),
                    ] {
                        let response = ui.place(
                            slot(x, 108.0, 25.0, 25.0),
                            Button::new(RichText::new(label).font(bold(14.0))),
                        );
                        response.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, key));
                        self.control_rects.insert(key.into(), response.rect);
                        if response
                            .on_hover_text(format!("{delta:+} minute"))
                            .clicked()
                        {
                            self.set_sprint_minutes(
                                self.sprint_minutes.saturating_add_signed(delta),
                            );
                        }
                    }
                } else {
                    if !is_running {
                        let response =
                            ui.interact(duration, Id::unique("sprint-duration"), Sense::click());
                        response.widget_info(|| {
                            WidgetInfo::labeled(egui::Role::Button, true, "Set sprint duration")
                        });
                        if response.hovered() || response.has_focus() {
                            painter.rect_stroke(
                                duration,
                                0,
                                Stroke::new(1.0, palette.accent),
                                StrokeKind::Inside,
                            );
                        }
                        open_custom = response
                            .on_hover_text("Set duration (1–60 minutes)")
                            .clicked();
                    }
                    let display = if is_complete {
                        "Done!".to_string()
                    } else if let Some(timing) = timing {
                        timing.countdown()
                    } else {
                        self.sprint_minutes.to_string()
                    };
                    painter.text(
                        duration.center(),
                        Align2::CENTER_CENTER,
                        display,
                        bold(if is_running { 32.0 } else { 45.0 }),
                        palette.accent,
                    );
                }

                if !is_running && ui.rect_contains_pointer(duration) {
                    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                    if scroll.abs() > 2.0 {
                        self.set_sprint_minutes(
                            self.sprint_minutes.saturating_add_signed(if scroll > 0.0 {
                                1
                            } else {
                                -1
                            }),
                        );
                    }
                }

                let caption = if is_complete {
                    "SPRINT COMPLETE"
                } else if is_running {
                    "TIME LEFT"
                } else {
                    "MINUTES"
                };
                painter.text(
                    point(center_x, 154.0),
                    Align2::CENTER_CENTER,
                    caption,
                    bold(13.0),
                    palette.muted,
                );

                if !is_running || is_complete {
                    let label = if is_complete { "Start Again" } else { "Start" };
                    let y = if is_complete { 185.0 } else { 199.0 };
                    let action = slot(center_x, y, 126.0, 34.0);
                    let start = ui.interact(action, Id::unique("sprint-start-btn"), Sense::click());
                    start.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, label));
                    let fill = if start.hovered() || start.has_focus() {
                        palette.accent.lerp_to_gamma(palette.ink, 0.15)
                    } else {
                        palette.accent
                    };
                    painter.rect_filled(action, 0, fill);
                    let title = painter.layout_no_wrap(
                        label.to_string(),
                        bold(if is_complete { 15.0 } else { 17.0 }),
                        palette.chrome,
                    );
                    let mut text_center = action.center();
                    if !is_complete {
                        let icon_space = 20.0 * scale;
                        let icon_center = text_center - vec2(title.size().x / 2.0, 0.0);
                        icons::draw_symbol(
                            &painter,
                            Rect::from_center_size(icon_center, vec2(icon_space, icon_space)),
                            Symbol::ArrowRight,
                            palette.chrome,
                        );
                        text_center.x += icon_space / 2.0;
                    }
                    painter.galley(text_center - title.size() / 2.0, title, palette.chrome);
                    self.control_rects.insert("Start Sprint".into(), action);
                    if start.clicked() {
                        self.sprint_started = Some(now);
                        self.sprint_start_words = self.session.document.word_count();
                        self.sprint_notified = false;
                        self.sprint_custom_open = false;
                        ctx.request_repaint();
                    }
                }

                if let Some(timing) = timing {
                    let y = if is_complete { 221.0 } else { 199.0 };
                    let end = ui.place(
                        slot(center_x, y, 100.0, if is_complete { 25.0 } else { 34.0 }),
                        Button::new(RichText::new("End Sprint").font(bold(13.0))),
                    );
                    self.control_rects.insert("End Sprint".into(), end.rect);
                    self.control_rects.insert("Stop".into(), end.rect);
                    if end.clicked() {
                        self.sprint_started = None;
                        self.sprint_notified = false;
                        ctx.request_repaint();
                    }

                    let words = self
                        .session
                        .document
                        .word_count()
                        .saturating_sub(self.sprint_start_words);
                    let wpm = if !is_complete && timing.elapsed > 10.0 {
                        (words as f64 * 60.0 / timing.elapsed).round() as usize
                    } else {
                        0
                    };
                    let stats = if wpm > 0 {
                        format!("{words} words written · {wpm} wpm")
                    } else {
                        format!("{words} words written")
                    };
                    painter.text(
                        point(center_x, 278.0),
                        Align2::CENTER_CENTER,
                        stats,
                        font(13.0),
                        palette.muted,
                    );
                } else {
                    painter.line_segment([point(14.0, 278.0), point(WIDTH - 14.0, 278.0)], stroke);
                    self.sprint_timeline(ui, slot(center_x, 300.0, 276.0, 24.0), scale, palette);
                    if open_custom {
                        self.sprint_custom_open = true;
                        self.sprint_input = self.sprint_minutes.to_string();
                        let mut state = TextEdit::load_state(ctx, input_id).unwrap_or_default();
                        state.cursor.set_char_range(Some(
                            egui::text::CCursorRange::select_all_str(&self.sprint_input),
                        ));
                        state.store(ctx, input_id);
                        ctx.memory_mut(|memory| memory.request_focus(input_id));
                        ctx.request_repaint();
                    }
                }
            });
    }

    fn set_sprint_minutes(&mut self, minutes: u32) {
        self.sprint_minutes = minutes.clamp(1, MAX_MINUTES);
        self.sprint_input = self.sprint_minutes.to_string();
    }

    fn sprint_timeline(&mut self, ui: &mut egui::Ui, rail: Rect, scale: f32, palette: Palette) {
        let minute_range = 1.0..=MAX_MINUTES as f32;
        let rail_range = rail.left()..=rail.right();
        let point = |minutes| {
            Pos2::new(
                remap_clamp(minutes as f32, minute_range.clone(), rail_range.clone()),
                rail.center().y,
            )
        };
        let mut slider = ui.interact(
            rail.expand2(vec2(8.0 * scale, 0.0)),
            Id::unique("sprint-duration-timeline"),
            Sense::click_and_drag(),
        );
        let mut minutes = self.sprint_minutes.clamp(1, MAX_MINUTES);
        if let Some(pointer) = slider.interact_pointer_pos() {
            minutes =
                remap_clamp(pointer.x, rail_range.clone(), minute_range.clone()).round() as u32;
            slider.request_focus();
        }

        if slider.has_focus() {
            ui.memory_mut(|memory| {
                memory.set_focus_lock_filter(
                    slider.id,
                    EventFilter {
                        horizontal_arrows: true,
                        ..Default::default()
                    },
                );
            });
            let delta = ui.input_mut(|input| {
                input.count_and_consume_key(Modifiers::NONE, Key::ArrowRight) as i32
                    - input.count_and_consume_key(Modifiers::NONE, Key::ArrowLeft) as i32
            });
            minutes = minutes.saturating_add_signed(delta).clamp(1, MAX_MINUTES);
        }
        minutes = ui.input(|input| {
            let increments =
                input.num_accesskit_action_requests(slider.id, Action::Increment) as i32;
            let decrements =
                input.num_accesskit_action_requests(slider.id, Action::Decrement) as i32;
            input
                .accesskit_action_requests(slider.id, Action::SetValue)
                .filter_map(|request| match request.data {
                    Some(ActionData::NumericValue(value)) if value.is_finite() => {
                        Some(value.round() as u32)
                    }
                    _ => None,
                })
                .last()
                .unwrap_or_else(|| minutes.saturating_add_signed(increments - decrements))
                .clamp(1, MAX_MINUTES)
        });
        self.control_rects.insert("Sprint Timeline".into(), rail);

        let markers = MARKERS.map(|mark| {
            let rect = Rect::from_center_size(
                point(mark) + vec2(0.0, 22.0 * scale),
                vec2(18.0, 19.0) * scale,
            );
            let response = ui.interact(rect, Id::unique(("sprint-marker", mark)), Sense::click());
            response.widget_info(|| {
                WidgetInfo::labeled(egui::Role::Button, true, format!("{mark} minutes"))
            });
            self.control_rects
                .insert(format!("Sprint Marker {mark}"), rect);
            if response.clicked() {
                minutes = mark;
            }
            (mark, response)
        });
        if minutes != self.sprint_minutes {
            self.set_sprint_minutes(minutes);
            slider.mark_changed();
            ui.ctx().request_repaint();
        }
        slider.widget_info(|| {
            WidgetInfo::slider(true, f64::from(minutes), "Sprint duration in minutes")
        });
        ui.ctx().accesskit_node_builder(slider.id, |node| {
            node.set_min_numeric_value(1.0);
            node.set_max_numeric_value(f64::from(MAX_MINUTES));
            node.set_numeric_value_step(1.0);
            node.add_action(Action::SetValue);
            if minutes < MAX_MINUTES {
                node.add_action(Action::Increment);
            }
            if minutes > 1 {
                node.add_action(Action::Decrement);
            }
        });

        let painter = ui.painter();
        let thumb = point(minutes);
        let rail_color = palette.line.lerp_to_gamma(palette.muted, 0.7);
        painter.line_segment(
            [point(1), point(MAX_MINUTES)],
            Stroke::new(3.0 * scale, rail_color),
        );
        painter.line_segment([point(1), thumb], Stroke::new(3.0 * scale, palette.accent));
        for (mark, response) in markers {
            let start = point(mark);
            let color = if mark == minutes || response.hovered() || response.has_focus() {
                palette.accent
            } else {
                palette.muted
            };
            painter.line_segment(
                [
                    start + vec2(0.0, 4.0 * scale),
                    start + vec2(0.0, 10.0 * scale),
                ],
                Stroke::new(scale, color),
            );
            painter.text(
                response.rect.center(),
                Align2::CENTER_CENTER,
                mark.to_string(),
                FontId::proportional(13.0 * scale),
                color,
            );
        }
        if slider.hovered() || slider.has_focus() {
            painter.circle_stroke(thumb, 9.5 * scale, Stroke::new(scale, palette.accent));
        }
        painter.circle_filled(thumb, 7.5 * scale, palette.chrome);
        painter.circle_filled(thumb, 6.0 * scale, palette.accent);
    }
}
