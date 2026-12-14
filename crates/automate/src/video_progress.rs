use std::{path::Path, time::Instant};

use egui::{Color32, Frame, Id, Margin, Modal, Rect, RichText, Sense, TextureHandle, vec2};

pub(super) struct ShotProgress<'a> {
    pub title: &'a str,
    pub filename: &'a str,
    pub stage: &'a str,
    pub detail: &'a str,
    pub fraction: Option<f32>,
    pub preview: Option<&'a TextureHandle>,
    pub started: Instant,
    pub cancel_label: &'a str,
    pub cancelling: bool,
    pub can_run_in_background: bool,
}

pub(super) enum ProgressAction {
    Cancel,
    RunInBackground,
}

pub(super) fn load_still_texture(
    ctx: &egui::Context,
    name: impl Into<String>,
    path: &Path,
) -> image::ImageResult<TextureHandle> {
    let rgb = crate::subtitle_video::open_review_still(path)?.into_rgb8();
    let size = [rgb.width() as usize, rgb.height() as usize];
    Ok(ctx.load_texture(
        name,
        egui::ColorImage::from_rgb(size, rgb.as_raw()),
        egui::TextureOptions::LINEAR,
    ))
}

impl ShotProgress<'_> {
    pub fn show(&self, ctx: &egui::Context, id: Id) -> Option<ProgressAction> {
        let style = ctx.style_of(ctx.theme());
        let accent = style.visuals.widgets.active.bg_stroke.color;
        let screen = ctx.content_rect();
        let width = (screen.width() - 32.0).clamp(220.0, 680.0);
        let preview_height = (screen.height() - 224.0).clamp(60.0, 320.0);
        let response = Modal::new(id)
            .area(Modal::default_area(id).fade_in(false))
            .frame(Frame::popup(&style).inner_margin(0).corner_radius(6))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.set_max_width(width);
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                let (strip, _) = ui.allocate_exact_size(vec2(width, 3.0), Sense::hover());
                ui.painter().rect_filled(strip, 0.0, accent);

                Frame::NONE
                    .inner_margin(Margin::symmetric(18, 12))
                    .show(ui, |ui| {
                        ui.label(RichText::new(self.title).size(21.0).strong());
                        ui.add(
                            egui::Label::new(RichText::new(self.filename).small().weak())
                                .truncate(),
                        )
                        .on_hover_text(self.filename);
                    });

                Frame::NONE
                    .fill(style.visuals.faint_bg_color)
                    .inner_margin(Margin::symmetric(18, 10))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add(egui::Spinner::new().size(15.0).color(accent));
                            ui.add_space(7.0);
                            ui.strong(self.stage);
                        });
                        ui.add_space(8.0);
                        ui.add(
                            egui::ProgressBar::new(self.fraction.unwrap_or(0.0))
                                .desired_width(ui.available_width())
                                .desired_height(5.0)
                                .fill(accent),
                        );
                        ui.add_space(6.0);
                        let seconds = self.started.elapsed().as_secs();
                        ui.small(format!("{}:{:02} elapsed", seconds / 60, seconds % 60));
                        if !self.detail.is_empty() {
                            ui.small(self.detail);
                        }
                    });

                Frame::NONE
                    .inner_margin(Margin::symmetric(18, 10))
                    .show(ui, |ui| {
                        let (rect, _) = ui.allocate_exact_size(
                            vec2(ui.available_width(), preview_height),
                            Sense::hover(),
                        );
                        if let Some(image) = self.preview {
                            let size = image.resolution_vec2();
                            let scale = (rect.width() / size.x).min(rect.height() / size.y);
                            ui.painter().rect_filled(rect, 3.0, Color32::BLACK);
                            ui.painter().image(
                                image.id(),
                                Rect::from_center_size(rect.center(), size * scale),
                                Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                                Color32::WHITE,
                            );
                        } else {
                            ui.painter()
                                .rect_filled(rect, 3.0, style.visuals.faint_bg_color);
                            ui.put(
                                rect,
                                egui::Label::new(RichText::new("Waiting for a screenshot…").weak()),
                            );
                        }
                    });

                ui.separator();
                Frame::NONE
                    .inner_margin(Margin::symmetric(18, 10))
                    .show(ui, |ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let cancel = ui.add_enabled(
                                !self.cancelling,
                                egui::Button::new(self.cancel_label),
                            );
                            let background = self.can_run_in_background && {
                                ui.add_space(8.0);
                                ui.button("Run in background").clicked()
                            };
                            if cancel.clicked() {
                                Some(ProgressAction::Cancel)
                            } else if background {
                                Some(ProgressAction::RunInBackground)
                            } else {
                                None
                            }
                        })
                        .inner
                    })
                    .inner
            });

        if response.inner.is_some() {
            return response.inner;
        }
        let escape = response.is_top_modal
            && !response.any_popup_open
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if escape && self.can_run_in_background {
            Some(ProgressAction::RunInBackground)
        } else if escape && !self.cancelling {
            Some(ProgressAction::Cancel)
        } else {
            None
        }
    }
}
