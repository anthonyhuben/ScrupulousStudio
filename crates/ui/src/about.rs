use crate::{
    ScriptApp,
    icons::Icon,
    settings_window::{self, SettingsWindow},
    theme::Palette,
};
use egui::{RichText, TextureHandle};

const VERSION: &str = concat!("Version ", env!("CARGO_PKG_VERSION"));

impl ScriptApp {
    pub(super) fn about_window(&mut self, ctx: &egui::Context) {
        if !self.about_dialog {
            return;
        }
        let palette = self.palette();
        let accent = self.inspector_accent();
        let window = SettingsWindow::new(ctx, 540.0, 220.0);
        let modal = window
            .modal(ctx, "about-scrupulous-window", palette)
            .show(ctx, |ui| {
                window.begin(ui, palette, accent);
                let close = settings_window::header(
                    ui,
                    "About Scrupulous",
                    "About Close",
                    &mut self.control_rects,
                    palette,
                );
                settings_window::tabs(
                    ui,
                    &[
                        (Icon::ScriptPage, "Overview"),
                        (Icon::Documents, "Credits"),
                        (Icon::BookOpen, "Getting Started"),
                    ],
                    &mut self.about_section,
                    "About",
                    &mut self.control_rects,
                    palette,
                    accent,
                );
                settings_window::context(ui, "APPLICATION", VERSION, palette, accent);

                let body = window.body(ui);
                ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
                    settings_window::scroll(ui, ("about-content", self.about_section), |ui| {
                        match self.about_section {
                            0 => {
                                ui.horizontal(|ui| {
                                    if let Some(icon) = about_icon(ui.ctx()) {
                                        ui.add(
                                            egui::Image::new(&icon)
                                                .alt_text("Scrupulous app icon")
                                                .fit_to_exact_size(egui::vec2(80.0, 80.0)),
                                        );
                                        ui.add_space(8.0);
                                    }
                                    ui.vertical(|ui| {
                                        settings_window::heading(
                                            ui,
                                            "Scrupulous",
                                            "Screenwriting, story planning, production",
                                            palette,
                                        );
                                        ui.label(
                                            RichText::new("Burning Pencils Productions")
                                                .size(10.0)
                                                .color(palette.muted),
                                        );
                                    });
                                });
                            }
                            1 => credits_and_licenses(ui, palette),
                            _ => getting_started(ui, palette),
                        }
                    });
                });
                close
            });

        self.control_rects
            .insert("About Window".into(), modal.response.rect);
        if modal.inner || modal.should_close() {
            self.about_dialog = false;
            self.about_section = 0;
        }
    }
}

fn about_icon(ctx: &egui::Context) -> Option<TextureHandle> {
    let id = egui::Id::unique("scrupulous-about-icon");
    if let Some(texture) = ctx.data(|data| data.get_temp(id)) {
        return Some(texture);
    }
    let rgba = image::load_from_memory(include_bytes!(
        "../../../assets/app-icon/hicolor/128x128/apps/ai.storyteller.scrupulous-studio.png"
    ))
    .ok()?
    .into_rgba8();
    let texture = ctx.load_texture(
        "scrupulous-about-icon",
        egui::ColorImage::from_rgba_unmultiplied(
            [rgba.width() as usize, rgba.height() as usize],
            rgba.as_raw(),
        ),
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|data| data.insert_temp(id, texture.clone()));
    Some(texture)
}

fn credits_and_licenses(ui: &mut egui::Ui, palette: Palette) {
    settings_window::heading(ui, "Credits and Licenses", "MIT OR Apache-2.0", palette);
    ui.label("Original interface. Sample screenplay supplied by Anthony Huben.");
    ui.add_space(8.0);
    ui.collapsing("Noto Color Emoji — SIL Open Font License", |ui| {
        ui.label(include_str!("../../../assets/emoji/ATTRIBUTION.md"));
        ui.label(scrupulous_studio_fonts::EMOJI_COLOR_LICENSE);
        ui.label(scrupulous_studio_fonts::EMOJI_METADATA_LICENSE);
    });
    ui.collapsing("Scrupulous fonts — SIL Open Font License", |ui| {
        ui.label(scrupulous_studio_fonts::LICENSE);
    });
    ui.collapsing("Graphite drawing tools — MIT license", |ui| {
        ui.label(include_str!("../../../docs/licenses/Graphite-MIT.txt"));
    });
}

fn getting_started(ui: &mut egui::Ui, palette: Palette) {
    settings_window::heading(
        ui,
        "Getting Started",
        "Writing shortcuts and workspace files",
        palette,
    );
    ui.label(
        "Enter creates the next element. Tab changes element type. Shift+Enter inserts a line break.",
    );
    ui.add_space(4.0);
    ui.label(
        "Save .scrupulous-project for the full workspace. Use .scrupulous-deck, .scrupulous-board, or .scrupulous-subs for a standalone deck, storyboard, or subtitle track.",
    );
    ui.add_space(4.0);
    ui.label("See docs/parity.md for compatibility limits.");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_icon_is_uploaded_and_drawn_in_each_context() {
        let mut app = ScriptApp::without_document();
        app.about_dialog = true;

        for _ in 0..2 {
            let ctx = egui::Context::default();
            let render = || egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                ..Default::default()
            };
            let mut first = ctx.run_ui(render(), |ui| app.about_window(ui.ctx()));
            let icon = first
                .textures_delta
                .set
                .iter()
                .find(|(_, deltas)| {
                    deltas
                        .iter()
                        .any(|delta| delta.image.resolution() == [128, 128])
                })
                .map(|(id, _)| *id);
            first.textures_delta.clear();
            let icon = icon.expect("the About icon should be uploaded to this context");

            let mut second = ctx.run_ui(render(), |ui| app.about_window(ui.ctx()));
            second.textures_delta.clear();
            let meshes = ctx.tessellate(second.shapes, second.pixels_per_point);
            assert!(meshes.iter().any(|mesh| matches!(
                &mesh.primitive,
                egui::epaint::Primitive::Mesh(mesh) if mesh.texture_id == icon
            )));
        }
    }
}
