//! Shared Inspector-style chrome and controls for document settings windows.
use crate::{
    ControlRects,
    icons::{self, Icon},
    theme::Palette,
};
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};

const HEADER_HEIGHT: f32 = 56.0;
const TAB_HEIGHT: f32 = 56.0;
const CONTEXT_HEIGHT: f32 = 28.0;
const FOOTER_HEIGHT: f32 = 52.0;

#[derive(Clone, Copy)]
pub(crate) struct SettingsWindow {
    pub width: f32,
    body_height: f32,
    top: f32,
}

impl SettingsWindow {
    pub fn new(ctx: &egui::Context, max_width: f32, max_body_height: f32) -> Self {
        let screen = ctx.content_rect();
        let width = (screen.width() - 48.0).clamp(280.0, max_width);
        let chrome_height = HEADER_HEIGHT + TAB_HEIGHT + CONTEXT_HEIGHT + FOOTER_HEIGHT;
        let body_height = (screen.height() - chrome_height - 48.0).clamp(100.0, max_body_height);
        let top = ((screen.height() - chrome_height - body_height) / 2.0).max(12.0);
        Self {
            width,
            body_height,
            top,
        }
    }

    pub fn modal(self, ctx: &egui::Context, id: &str, palette: Palette) -> egui::Modal {
        let id = egui::Id::unique(id);
        egui::Modal::new(id)
            .area(
                egui::Modal::default_area(id).anchor(Align2::CENTER_TOP, Vec2::new(0.0, self.top)),
            )
            .frame(frame(ctx, palette))
    }

    pub fn begin(self, ui: &mut egui::Ui, palette: Palette, accent: Color32) {
        ui.set_width(self.width);
        ui.set_max_width(self.width);
        style(ui, palette, accent);
        ui.spacing_mut().item_spacing = Vec2::ZERO;
    }

    pub fn body(self, ui: &mut egui::Ui) -> Rect {
        ui.allocate_exact_size(Vec2::new(self.width, self.body_height), Sense::hover())
            .0
    }
}

pub(crate) fn frame(ctx: &egui::Context, palette: Palette) -> egui::Frame {
    egui::Frame::popup(&ctx.style_of(ctx.theme()))
        .fill(palette.chrome)
        .inner_margin(0)
        .stroke(Stroke::new(1.0, palette.line))
        .corner_radius(0)
}

pub(crate) fn style(ui: &mut egui::Ui, palette: Palette, accent: Color32) {
    let style = ui.style_mut();
    style.wrap_mode = Some(egui::TextWrapMode::Wrap);
    for (text_style, size) in [
        (egui::TextStyle::Body, 11.5),
        (egui::TextStyle::Button, 11.0),
        (egui::TextStyle::Small, 10.0),
    ] {
        style
            .text_styles
            .insert(text_style, FontId::proportional(size));
    }
    style.spacing.interact_size.y = 26.0;
    style.spacing.button_padding = Vec2::new(10.0, 5.0);
    style.spacing.icon_width = 16.0;
    style.spacing.icon_width_inner = 10.0;
    style.visuals.override_text_color = Some(palette.ink);
    let (selection_fill, selection_ink) = if palette.follows_page {
        (palette.ui_fill(0.18), palette.ink)
    } else {
        (accent, palette.chrome)
    };
    style.visuals.selection.bg_fill = selection_fill;
    style.visuals.selection.stroke = Stroke::new(1.5, selection_ink);
    for widget in [
        &mut style.visuals.widgets.inactive,
        &mut style.visuals.widgets.hovered,
        &mut style.visuals.widgets.active,
    ] {
        widget.corner_radius = egui::CornerRadius::ZERO;
    }
    style.visuals.widgets.active.bg_fill = selection_fill;
}

pub(crate) fn header(
    ui: &mut egui::Ui,
    title: &str,
    close_key: &str,
    controls: &mut ControlRects,
    palette: Palette,
) -> bool {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), HEADER_HEIGHT),
        Sense::hover(),
    );
    ui.painter().text(
        rect.left_center() + Vec2::new(20.0, 0.0),
        Align2::LEFT_CENTER,
        title,
        FontId::proportional(15.0),
        palette.ink,
    );
    let close_rect = Rect::from_center_size(
        Pos2::new(rect.right() - 26.0, rect.center().y),
        Vec2::splat(34.0),
    );
    let response = ui.interact(close_rect, ui.scope_id().with(close_key), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Close {title}"))
    });
    if response.hovered() || response.has_focus() {
        ui.painter().rect_filled(close_rect, 0, palette.lane);
        ui.painter().rect_stroke(
            close_rect,
            0,
            Stroke::new(1.0, palette.line),
            StrokeKind::Inside,
        );
    }
    icons::draw(
        ui.painter(),
        Rect::from_center_size(close_rect.center(), Vec2::splat(22.0)),
        Icon::CloseCircle,
        if response.hovered() {
            palette.ink
        } else {
            palette.muted
        },
        palette.chrome,
    );
    controls.insert(close_key.into(), response.rect);
    hairline(ui, rect, palette);
    response
        .on_hover_text(format!("Close {title} · Esc"))
        .clicked()
}

pub(crate) fn hairline(ui: &egui::Ui, rect: Rect, palette: Palette) {
    ui.painter().hline(
        rect.x_range(),
        rect.bottom(),
        Stroke::new(1.0, palette.line),
    );
}

pub(crate) fn tabs(
    ui: &mut egui::Ui,
    tabs: &[(Icon, &str)],
    selected: &mut usize,
    key_prefix: &str,
    controls: &mut ControlRects,
    palette: Palette,
    accent: Color32,
) {
    let (bar, _) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), TAB_HEIGHT), Sense::hover());
    let width = bar.width() / tabs.len() as f32;
    for (index, (icon, label)) in tabs.iter().enumerate() {
        let rect = Rect::from_min_size(
            bar.min + Vec2::new(index as f32 * width, 0.0),
            Vec2::new(width, TAB_HEIGHT),
        );
        let response = ui.interact(
            rect,
            ui.scope_id().with((key_prefix, index)),
            Sense::click(),
        );
        if response.clicked() {
            *selected = index;
        }
        let active = *selected == index;
        response
            .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, *label));
        if active || response.hovered() {
            ui.painter()
                .rect_filled(rect.shrink2(Vec2::new(4.0, 5.0)), 0, palette.lane);
        }
        let ink = if active {
            accent
        } else if response.hovered() {
            palette.ink
        } else {
            palette.muted
        };
        icons::draw(
            ui.painter(),
            Rect::from_center_size(
                Pos2::new(rect.center().x, rect.top() + 18.0),
                Vec2::splat(18.0),
            ),
            *icon,
            ink,
            palette.chrome,
        );
        ui.painter().text(
            Pos2::new(rect.center().x, rect.top() + 38.0),
            Align2::CENTER_CENTER,
            *label,
            FontId::proportional(10.0),
            ink,
        );
        if active {
            ui.painter().circle_filled(
                Pos2::new(rect.center().x, rect.bottom() - 5.0),
                2.0,
                accent,
            );
        }
        if response.has_focus() {
            ui.painter().rect_stroke(
                rect.shrink(3.0),
                0,
                Stroke::new(1.0, accent),
                StrokeKind::Inside,
            );
        }
        controls.insert(format!("{key_prefix} {label}"), response.rect);
    }
    hairline(ui, bar, palette);
}

pub(crate) fn context(
    ui: &mut egui::Ui,
    label: &str,
    detail: &str,
    palette: Palette,
    accent: Color32,
) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), CONTEXT_HEIGHT),
        Sense::hover(),
    );
    ui.painter().rect_filled(rect, 0, palette.lane);
    ui.painter().text(
        rect.left_center() + Vec2::new(20.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(9.0),
        accent,
    );
    ui.painter().text(
        rect.right_center() - Vec2::new(20.0, 0.0),
        Align2::RIGHT_CENTER,
        detail,
        FontId::proportional(10.0),
        palette.muted,
    );
    hairline(ui, rect, palette);
}

pub(crate) fn scroll(
    ui: &mut egui::Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    content: impl FnOnce(&mut egui::Ui),
) {
    egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(ui.available_height())
        .auto_shrink([false, false])
        .show(ui, |ui| {
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(20, 14))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 4.0);
                    content(ui);
                });
        });
}

pub(crate) fn heading(ui: &mut egui::Ui, title: &str, description: &str, palette: Palette) {
    ui.label(RichText::new(title).size(17.0).strong().color(palette.ink));
    ui.label(RichText::new(description).size(11.0).color(palette.muted));
    ui.add_space(4.0);
}

pub(crate) fn error(ui: &mut egui::Ui, message: Option<&str>) {
    if let Some(message) = message {
        egui::Frame::NONE
            .inner_margin(egui::Margin::symmetric(20, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(message)
                        .size(11.0)
                        .color(Color32::from_rgb(216, 92, 82)),
                );
            });
    }
}

pub(crate) fn footer(
    ui: &mut egui::Ui,
    key_suffix: &str,
    controls: &mut ControlRects,
    palette: Palette,
    accent: Color32,
) -> (bool, bool) {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), FOOTER_HEIGHT),
        Sense::hover(),
    );
    ui.painter()
        .hline(rect.x_range(), rect.top(), Stroke::new(1.0, palette.line));
    let apply_rect = Rect::from_min_size(
        Pos2::new(rect.right() - 110.0, rect.center().y - 14.0),
        Vec2::new(90.0, 28.0),
    );
    let cancel_rect = apply_rect.translate(Vec2::new(-98.0, 0.0));
    let cancel = ui.put(cancel_rect, egui::Button::new("Cancel").corner_radius(0));
    let apply = ui.put(
        apply_rect,
        egui::Button::new(RichText::new("Apply").color(palette.chrome))
            .fill(accent)
            .corner_radius(0),
    );
    controls.insert(format!("Cancel {key_suffix}"), cancel.rect);
    controls.insert(format!("Apply {key_suffix}"), apply.rect);
    (cancel.clicked(), apply.clicked())
}

pub(crate) fn field<R>(
    ui: &mut egui::Ui,
    label: &str,
    palette: Palette,
    content: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.vertical(|ui| {
        ui.label(RichText::new(label).size(10.5).color(palette.muted));
        content(ui)
    })
    .inner
}

pub(crate) fn checkbox(
    ui: &mut egui::Ui,
    value: &mut bool,
    label: &str,
    key: &str,
    controls: &mut ControlRects,
) {
    let response = ui.checkbox(value, label);
    controls.insert(key.into(), response.rect);
}

pub(crate) fn list_item(
    ui: &mut egui::Ui,
    label: &str,
    selected: bool,
    palette: Palette,
    accent: Color32,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
    if selected || response.hovered() {
        ui.painter().rect_filled(
            rect,
            0,
            if selected {
                accent.gamma_multiply(0.16)
            } else {
                palette.lane
            },
        );
    }
    if selected {
        ui.painter().rect_filled(
            Rect::from_min_size(rect.min, Vec2::new(2.0, rect.height())),
            0,
            accent,
        );
    }
    if response.has_focus() {
        ui.painter()
            .rect_stroke(rect, 0, Stroke::new(1.0, accent), StrokeKind::Inside);
    }
    ui.scope_builder(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(10.0, 0.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
        |ui| {
            ui.add(
                egui::Label::new(RichText::new(label).size(11.5).color(if selected {
                    accent
                } else {
                    palette.ink
                }))
                .truncate(),
            );
        },
    );
    response.on_hover_text(label)
}
