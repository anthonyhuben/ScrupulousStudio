//! Screenplay editor cursor customization and presentation settings.

use crate::theme::Palette;
use crate::{ControlRects, ScriptApp};
use egui::{
    Color32, CornerRadius, FontId, Frame, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CursorStyle {
    Line,
    Block,
    Underline,
    ThickBar,
    HollowBlock,
    RoundedBlock,
    HalfBlock,
    ThickUnderline,
    DoubleUnderline,
    CornerBrackets,
}

impl CursorStyle {
    pub const ALL: [Self; 10] = [
        Self::Line,
        Self::Block,
        Self::Underline,
        Self::ThickBar,
        Self::HollowBlock,
        Self::RoundedBlock,
        Self::HalfBlock,
        Self::ThickUnderline,
        Self::DoubleUnderline,
        Self::CornerBrackets,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Line => "Line (I-Beam)",
            Self::Block => "Block",
            Self::Underline => "Underline",
            Self::ThickBar => "Thick Bar",
            Self::HollowBlock => "Hollow Block",
            Self::RoundedBlock => "Rounded Block",
            Self::HalfBlock => "Half Block",
            Self::ThickUnderline => "Bold Underline",
            Self::DoubleUnderline => "Double Underline",
            Self::CornerBrackets => "Corner Brackets",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CursorBlink {
    Blinking,
    Solid,
}

impl CursorBlink {
    pub const ALL: [Self; 2] = [Self::Blinking, Self::Solid];

    pub fn label(self) -> &'static str {
        match self {
            Self::Blinking => "Blinking",
            Self::Solid => "Solid (No Blink)",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CursorColor {
    Ink,
    TerminalGreen,
    RetroAmber,
    ElectricBlue,
    Crimson,
    Lavender,
}

impl CursorColor {
    pub const ALL: [Self; 6] = [
        Self::Ink,
        Self::TerminalGreen,
        Self::RetroAmber,
        Self::ElectricBlue,
        Self::Crimson,
        Self::Lavender,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Ink => "Theme Caret",
            Self::TerminalGreen => "Terminal Green",
            Self::RetroAmber => "Retro Amber",
            Self::ElectricBlue => "Electric Blue",
            Self::Crimson => "Crimson",
            Self::Lavender => "Lavender",
        }
    }

    pub fn resolve(self, paper_ink: Color32, _is_dark: bool) -> Color32 {
        match self {
            Self::Ink => paper_ink,
            Self::TerminalGreen => Color32::from_rgb(74, 222, 128),
            Self::RetroAmber => Color32::from_rgb(245, 158, 11),
            Self::ElectricBlue => Color32::from_rgb(56, 189, 248),
            Self::Crimson => Color32::from_rgb(239, 68, 68),
            Self::Lavender => Color32::from_rgb(168, 85, 247),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CursorSettings {
    pub style: CursorStyle,
    pub blink: CursorBlink,
    pub blink_speed: f32,
    pub color: CursorColor,
    pub width: f32,
}

impl Default for CursorSettings {
    fn default() -> Self {
        Self {
            style: CursorStyle::Line,
            blink: CursorBlink::Blinking,
            blink_speed: 1.0,
            color: CursorColor::Ink,
            width: 1.5,
        }
    }
}

impl CursorSettings {
    pub fn valid(&self) -> bool {
        self.width.is_finite()
            && self.width >= 0.5
            && self.width <= 12.0
            && self.blink_speed.is_finite()
            && self.blink_speed >= 0.2
            && self.blink_speed <= 5.0
    }

    pub fn blink_visible(&self, now: f64) -> bool {
        match self.blink {
            CursorBlink::Solid => true,
            CursorBlink::Blinking => {
                let period = (self.blink_speed as f64).clamp(0.2, 5.0);
                let phase = (now % period) / period;
                phase < 0.55
            }
        }
    }

    pub fn repaint_delay(&self) -> std::time::Duration {
        match self.blink {
            CursorBlink::Solid => std::time::Duration::from_secs(10),
            CursorBlink::Blinking => {
                let period = self.blink_speed.clamp(0.2, 5.0);
                let ms = ((period * 120.0).round() as u64).clamp(25, 120);
                std::time::Duration::from_millis(ms)
            }
        }
    }

    pub fn next_blink_delay(&self, now: f64) -> std::time::Duration {
        match self.blink {
            CursorBlink::Solid => std::time::Duration::from_secs(10),
            CursorBlink::Blinking => {
                let period = (self.blink_speed as f64).clamp(0.2, 5.0);
                let phase = (now % period) / period;
                let remaining = if phase < 0.55 {
                    (0.55 - phase) * period
                } else {
                    (1.0 - phase) * period
                };
                std::time::Duration::from_secs_f64((remaining + 0.005).max(0.01))
            }
        }
    }
}

pub(crate) fn cursor_options(
    ui: &mut egui::Ui,
    settings: &mut CursorSettings,
    controls: &mut ControlRects,
) {
    ui.label(RichText::new("Cursor Shape").strong());
    ui.horizontal_wrapped(|ui| {
        for style in CursorStyle::ALL {
            let response = ui.selectable_value(&mut settings.style, style, style.label());
            controls.insert(format!("Cursor Shape {}", style.label()), response.rect);
        }
    });
    ui.add_space(6.0);

    ui.label(RichText::new("Blinking Behavior").strong());
    ui.horizontal(|ui| {
        for blink in CursorBlink::ALL {
            let response = ui.selectable_value(&mut settings.blink, blink, blink.label());
            controls.insert(format!("Cursor Blink {}", blink.label()), response.rect);
        }
    });
    ui.add_space(4.0);

    if matches!(settings.blink, CursorBlink::Blinking) {
        ui.horizontal(|ui| {
            ui.label("Blink Speed");
            for (label, speed) in [("Slow", 1.5_f32), ("Normal", 1.0), ("Fast", 0.5)] {
                let selected = (settings.blink_speed - speed).abs() < 0.08;
                let response = ui.selectable_label(selected, label);
                controls.insert(format!("Blink Speed {label}"), response.rect);
                if response.clicked() {
                    settings.blink_speed = speed;
                }
            }
        });
        ui.horizontal(|ui| {
            ui.label("Blink Rate");
            let response = ui.add(
                egui::Slider::new(&mut settings.blink_speed, 0.3..=2.0)
                    .suffix(" s")
                    .max_decimals(2),
            );
            controls.insert("Blink Speed Slider".into(), response.rect);
        });
        ui.add_space(6.0);
    }

    if matches!(settings.style, CursorStyle::Line | CursorStyle::ThickBar) {
        ui.horizontal(|ui| {
            ui.label("Cursor Width");
            let response = ui.add(
                egui::Slider::new(&mut settings.width, 1.0..=6.0)
                    .suffix(" px")
                    .max_decimals(1),
            );
            controls.insert("Cursor Width Slider".into(), response.rect);
        });
        ui.add_space(6.0);
    }

    ui.label(RichText::new("Cursor Color").strong());
    ui.horizontal_wrapped(|ui| {
        for color in CursorColor::ALL {
            let response = ui.selectable_value(&mut settings.color, color, color.label());
            controls.insert(format!("Cursor Color {}", color.label()), response.rect);
        }
    });
}

pub(crate) fn cursor_preview_card(
    ui: &mut egui::Ui,
    settings: &CursorSettings,
    palette: Palette,
    dark: bool,
) {
    ui.label(RichText::new("Live Preview").strong());
    Frame::NONE
        .fill(palette.paper)
        .stroke(Stroke::new(1.0, palette.line))
        .corner_radius(6)
        .inner_margin(12)
        .show(ui, |ui| {
            render_cursor_preview(ui, settings, palette, dark);
        });
    ui.add_space(8.0);
}

fn render_cursor_preview(
    ui: &mut egui::Ui,
    settings: &CursorSettings,
    palette: Palette,
    dark: bool,
) {
    let sample_text = "EXT. WRITING ROOM - NIGHT";
    let preview_width = ui.available_width().min(320.0);
    let font_size = (preview_width - 16.0).max(8.0) / (sample_text.len() as f32 * 0.6);
    let font_id = FontId::monospace(font_size.min(14.0));
    let cursor_char_index = 5; // over "W"
    let now = ui.ctx().input(|i| i.time);

    let show_cursor = settings.blink_visible(now);
    if matches!(settings.blink, CursorBlink::Blinking) {
        ui.ctx()
            .request_repaint_after(settings.next_blink_delay(now));
    }

    let (rect, _) = ui.allocate_exact_size(Vec2::new(preview_width, 36.0), Sense::hover());
    let painter = ui.painter();
    let galley = painter.layout_no_wrap(sample_text.into(), font_id, palette.paper_ink);
    let text_origin = Pos2::new(rect.left() + 8.0, rect.center().y - galley.size().y / 2.0);

    let char_w = galley.size().x / (sample_text.len() as f32);
    let char_h = galley.size().y;
    let cursor_x = text_origin.x + (cursor_char_index as f32) * char_w;
    let cursor_y = text_origin.y;
    let cursor_color = settings.color.resolve(palette.caret_ink(), dark);

    if show_cursor {
        draw_cursor_shape(
            painter,
            settings.style,
            settings.color,
            cursor_color,
            dark,
            settings.width,
            Pos2::new(cursor_x, cursor_y),
            char_w,
            char_h,
        );
    }

    painter.galley(text_origin, galley, palette.paper_ink);
}

impl ScriptApp {
    pub(crate) fn cursor_window(&mut self, ctx: &egui::Context) {
        if !self.cursor_settings_open {
            return;
        }
        let mut close = false;
        let p = self.palette();
        let modal = egui::Modal::new(egui::Id::unique("cursor-settings-window")).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 64.0).clamp(360.0, 520.0));
            ui.heading("Customize Cursor");
            ui.label("Personalize the text insertion cursor in the screenplay editor.");
            ui.separator();

            cursor_preview_card(ui, &self.cursor_settings, p, self.dark);

            cursor_options(ui, &mut self.cursor_settings, &mut self.control_rects);
            ui.separator();

            let r = ui.button("Done");
            self.control_rects
                .insert("Close Cursor Settings".into(), r.rect);
            close = r.clicked();
        });

        self.control_rects
            .insert("Customize Cursor Window".into(), modal.response.rect);
        self.cursor_settings_open = !(close || modal.should_close());
    }

    pub(crate) fn render_screenplay_cursor(
        &mut self,
        ui: &egui::Ui,
        output: &egui::text_edit::TextEditOutput,
    ) {
        if !ui.is_enabled() || !output.response.has_focus() {
            return;
        }
        let range = output
            .cursor_range
            .unwrap_or_else(|| egui::text::CCursorRange::one(output.galley.end()));
        // If selecting text span, don't draw block caret over the selection
        if range.primary != range.secondary {
            return;
        }

        let now = ui.ctx().input(|i| i.time);
        // Restart the blink cycle whenever the caret moves or the text changes
        // (e.g. Enter to start a new line) so it is never hidden mid-typing.
        let activity_id = egui::Id::unique("screenplay-cursor-activity");
        let state = (range.primary.index.0, output.galley.text().len());
        let last_activity = ui.ctx().data_mut(|d| {
            let (prev_state, since): &mut ((usize, usize), f64) =
                d.get_temp_mut_or_insert_with(activity_id, || (state, now));
            if *prev_state != state {
                *prev_state = state;
                *since = now;
            }
            *since
        });
        const SOLID_AFTER_ACTIVITY: f64 = 0.6;
        let recently_active = now - last_activity < SOLID_AFTER_ACTIVITY;
        let is_blinking = matches!(self.cursor_settings.blink, CursorBlink::Blinking);
        if is_blinking {
            if !ui.ctx().input(|i| i.focused) {
                if !self.cursor_settings.blink_visible(now) {
                    return;
                }
            } else if recently_active {
                let remaining = (SOLID_AFTER_ACTIVITY - (now - last_activity)).max(0.01);
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(remaining + 0.005));
            } else {
                ui.ctx()
                    .request_repaint_after(self.cursor_settings.next_blink_delay(now));
                if !self.cursor_settings.blink_visible(now) {
                    return;
                }
            }
        }

        let rect = output
            .galley
            .pos_from_cursor(range.primary)
            .translate(output.galley_pos.to_vec2());

        // Monospace character advance width:
        let next_pos = output
            .galley
            .pos_from_cursor(egui::text::CCursor::new(range.primary.index.0 + 1))
            .translate(output.galley_pos.to_vec2());
        let char_w = if next_pos.min.x > rect.min.x && (next_pos.min.y - rect.min.y).abs() < 2.0 {
            next_pos.min.x - rect.min.x
        } else if range.primary.index.0 > 0 {
            let prev_pos = output
                .galley
                .pos_from_cursor(egui::text::CCursor::new(range.primary.index.0 - 1))
                .translate(output.galley_pos.to_vec2());
            if rect.min.x > prev_pos.min.x && (rect.min.y - prev_pos.min.y).abs() < 2.0 {
                rect.min.x - prev_pos.min.x
            } else {
                (rect.height() * 0.6).round().max(8.0)
            }
        } else {
            (rect.height() * 0.6).round().max(8.0)
        };

        self.control_rects.insert("Screenplay Cursor".into(), rect);

        let painter = ui.painter();
        let p = self.palette();
        let color = self.cursor_settings.color.resolve(p.caret_ink(), self.dark);

        draw_cursor_shape(
            painter,
            self.cursor_settings.style,
            self.cursor_settings.color,
            color,
            self.dark,
            self.cursor_settings.width,
            rect.min,
            char_w,
            rect.height(),
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_cursor_shape(
    painter: &egui::Painter,
    style: CursorStyle,
    color_kind: CursorColor,
    color: Color32,
    dark: bool,
    width: f32,
    min: Pos2,
    char_w: f32,
    char_h: f32,
) {
    let x0 = min.x;
    let x1 = min.x + char_w;
    let y0 = min.y;
    let y1 = min.y + char_h;

    match style {
        CursorStyle::Block => {
            let block_rect = Rect::from_min_size(min, Vec2::new(char_w, char_h));
            let alpha = match color_kind {
                CursorColor::Ink if !dark => 100,
                CursorColor::Ink => 140,
                _ => 160,
            };
            let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha);
            painter.rect_filled(block_rect, CornerRadius::ZERO, fill);
        }
        CursorStyle::HollowBlock => {
            let block_rect = Rect::from_min_size(min, Vec2::new(char_w, char_h));
            painter.rect_stroke(
                block_rect,
                CornerRadius::ZERO,
                Stroke::new(1.5, color),
                StrokeKind::Inside,
            );
        }
        CursorStyle::RoundedBlock => {
            let block_rect = Rect::from_min_size(min, Vec2::new(char_w, char_h));
            let alpha = match color_kind {
                CursorColor::Ink if !dark => 100,
                CursorColor::Ink => 140,
                _ => 160,
            };
            let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha);
            painter.rect_filled(block_rect, CornerRadius::same(3), fill);
        }
        CursorStyle::HalfBlock => {
            let half_h = (char_h * 0.45).round();
            let half_rect = Rect::from_min_max(Pos2::new(x0, y1 - half_h), Pos2::new(x1, y1));
            let alpha = match color_kind {
                CursorColor::Ink if !dark => 120,
                CursorColor::Ink => 150,
                _ => 170,
            };
            let fill = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha);
            painter.rect_filled(half_rect, CornerRadius::ZERO, fill);
        }
        CursorStyle::Underline => {
            let line_h = 2.5;
            let underline_rect = Rect::from_min_max(Pos2::new(x0, y1 - line_h), Pos2::new(x1, y1));
            painter.rect_filled(underline_rect, CornerRadius::ZERO, color);
        }
        CursorStyle::ThickUnderline => {
            let line_h = 4.5;
            let underline_rect = Rect::from_min_max(Pos2::new(x0, y1 - line_h), Pos2::new(x1, y1));
            painter.rect_filled(underline_rect, CornerRadius::ZERO, color);
        }
        CursorStyle::DoubleUnderline => {
            let bar1 = Rect::from_min_max(Pos2::new(x0, y1 - 4.5), Pos2::new(x1, y1 - 3.0));
            let bar2 = Rect::from_min_max(Pos2::new(x0, y1 - 1.5), Pos2::new(x1, y1));
            painter.rect_filled(bar1, CornerRadius::ZERO, color);
            painter.rect_filled(bar2, CornerRadius::ZERO, color);
        }
        CursorStyle::ThickBar => {
            let bar_w = width.max(3.0);
            let bar_rect = Rect::from_min_size(min, Vec2::new(bar_w, char_h));
            painter.rect_filled(bar_rect, CornerRadius::ZERO, color);
        }
        CursorStyle::Line => {
            let bar_w = width.max(1.0);
            let line_rect = Rect::from_min_size(min, Vec2::new(bar_w, char_h));
            painter.rect_filled(line_rect, CornerRadius::ZERO, color);
        }
        CursorStyle::CornerBrackets => {
            let arm = (char_w * 0.32).clamp(3.0, 5.0);
            let stroke = Stroke::new(1.5, color);
            // Top-Left corner
            painter.line_segment([Pos2::new(x0, y0), Pos2::new(x0 + arm, y0)], stroke);
            painter.line_segment([Pos2::new(x0, y0), Pos2::new(x0, y0 + arm)], stroke);
            // Top-Right corner
            painter.line_segment([Pos2::new(x1 - arm, y0), Pos2::new(x1, y0)], stroke);
            painter.line_segment([Pos2::new(x1, y0), Pos2::new(x1, y0 + arm)], stroke);
            // Bottom-Left corner
            painter.line_segment([Pos2::new(x0, y1), Pos2::new(x0 + arm, y1)], stroke);
            painter.line_segment([Pos2::new(x0, y1), Pos2::new(x0, y1 - arm)], stroke);
            // Bottom-Right corner
            painter.line_segment([Pos2::new(x1 - arm, y1), Pos2::new(x1, y1)], stroke);
            painter.line_segment([Pos2::new(x1, y1), Pos2::new(x1, y1 - arm)], stroke);
        }
    }
}
