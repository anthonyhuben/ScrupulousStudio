use super::*;
use egui::{Key, Modifiers};
use std::time::Duration;

impl DeckWorkspace<'_> {
    pub(super) fn present(&mut self, ui: &mut egui::Ui) {
        let Some(index) = self.state.selected_index(&self.deck.slides) else {
            self.state.stop_presentation();
            self.empty(ui);
            return;
        };
        let now = ui.input(|i| i.time);
        let started = *self.state.presentation_started.get_or_insert(now);
        let keys = |keys: &[Key]| {
            ui.input_mut(|i| keys.iter().any(|key| i.consume_key(Modifiers::NONE, *key)))
        };
        if keys(&[Key::Escape]) {
            self.state.stop_presentation();
            return;
        }
        if keys(&[Key::P]) {
            self.toggle_presenter_view();
        }
        if keys(&[Key::G]) {
            self.state.overview = !self.state.overview;
            self.state.reveal_slide = true;
        }
        for (key, color) in [(Key::B, Color32::BLACK), (Key::W, Color32::WHITE)] {
            if keys(&[key]) {
                self.state.blank_screen = (self.state.blank_screen != Some(color)).then_some(color);
                self.state.overview = false;
            }
        }
        let last = self.deck.slides.len() - 1;
        let next = if keys(&[Key::Home]) {
            Some(0)
        } else if keys(&[Key::End]) {
            Some(last)
        } else if keys(&[Key::ArrowLeft, Key::PageUp, Key::Backspace]) {
            Some(index.saturating_sub(1))
        } else if keys(&[Key::ArrowRight, Key::PageDown, Key::Space, Key::Enter]) {
            Some((index + 1).min(last))
        } else {
            None
        };
        if let Some(i) = next {
            self.state.select(Some(self.deck.slides[i].id));
            self.state.blank_screen = None;
        }
        if self.state.overview {
            self.sorter(ui, true);
            return;
        }
        let index = next.unwrap_or(index);
        let (area, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
        if let Some(color) = self.state.blank_screen {
            ui.painter().rect_filled(area, 0.0, color);
            return;
        }

        let presenter = self.state.presenter_view;
        ui.painter()
            .rect_filled(area, 0.0, Color32::from_rgb(17, 19, 24));
        let footer_height = if area.width() < 640.0 { 75.0 } else { 52.0 };
        let content = Rect::from_min_max(
            area.min + vec2(16.0, 12.0),
            area.max - vec2(16.0, footer_height),
        );
        let mut stage = content;
        if presenter {
            let compact = content.width() < 740.0;
            let details = if compact {
                stage.max.y = content.center().y - 4.0;
                Rect::from_min_max(pos2(content.left(), stage.bottom() + 10.0), content.max)
            } else {
                stage.max.x = content.right() - (content.width() * 0.32).clamp(254.0, 388.0) - 16.0;
                Rect::from_min_max(pos2(stage.right() + 16.0, content.top()), content.max)
            };
            self.presenter_details(ui, details, index, (now - started).max(0.0) as u64, compact);
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
        let width = stage.width().min(stage.height() * ASPECT).max(1.0);
        let rect = Rect::from_center_size(stage.center(), vec2(width, width / ASPECT));
        let slide = &self.deck.slides[index];
        self.controls
            .insert(format!("Pitch Deck Slide Preview {}", slide.id), rect);
        self.paint_slide(ui, slide, rect, false, false);

        let footer = Rect::from_min_max(pos2(area.left() + 12.0, content.bottom() + 8.0), area.max);
        deck_region(ui, "present-footer", footer).horizontal_wrapped(|ui| {
            if ui
                .add_enabled(index > 0, egui::Button::new("Previous"))
                .clicked()
            {
                self.state.select(Some(self.deck.slides[index - 1].id));
            }
            ui.label(RichText::new(format!("{} / {}", index + 1, last + 1)).color(Color32::WHITE));
            if ui
                .add_enabled(index < last, egui::Button::new("Next"))
                .clicked()
            {
                self.state.select(Some(self.deck.slides[index + 1].id));
            }
            if ui.button("Overview").clicked() {
                self.state.overview = true;
                self.state.reveal_slide = true;
            }
            let toggle = ui
                .button(if presenter {
                    "Audience View"
                } else {
                    "Presenter View"
                })
                .on_hover_text("Toggle speaker notes and next-slide preview · P");
            self.controls
                .insert("Pitch Deck Presenter View".into(), toggle.rect);
            if toggle.clicked() {
                self.toggle_presenter_view();
            }
            if area.width() >= 640.0 {
                ui.label(
                    RichText::new("Esc exits · B / W blank the screen")
                        .small()
                        .color(Color32::LIGHT_GRAY),
                );
            }
        });
    }

    fn toggle_presenter_view(&mut self) {
        self.state.presenter_view = !self.state.presenter_view;
        self.state.overview = false;
        self.state.blank_screen = None;
    }

    fn presenter_details(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        index: usize,
        elapsed: u64,
        compact: bool,
    ) {
        ui.painter()
            .rect_filled(rect, 6.0, Color32::from_rgb(31, 35, 44));
        let mut panel = deck_region(ui, "presenter-details", rect.shrink(10.0));
        panel.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{:02}:{:02}", elapsed / 60, elapsed % 60))
                    .monospace()
                    .size(18.0)
                    .strong()
                    .color(Color32::WHITE),
            );
            ui.label(RichText::new("Elapsed").small().color(Color32::LIGHT_GRAY));
            if ui
                .button("Reset")
                .on_hover_text("Reset the presentation timer")
                .clicked()
            {
                self.state.presentation_started = Some(ui.input(|i| i.time));
            }
        });
        panel.add_space(6.0);
        if let Some(next) = self.deck.slides.get(index + 1) {
            let title = next.title.trim();
            let label = if title.is_empty() {
                format!("NEXT · SLIDE {}", index + 2)
            } else {
                format!("NEXT · {title}")
            };
            panel.add(
                egui::Label::new(
                    RichText::new(label)
                        .small()
                        .strong()
                        .color(Color32::LIGHT_GRAY),
                )
                .truncate(),
            );
            let width = panel
                .available_width()
                .min(if compact { 96.0 } else { 220.0 } * ASPECT);
            let (preview, response) =
                panel.allocate_exact_size(vec2(width, width / ASPECT), egui::Sense::click());
            self.controls
                .insert("Pitch Deck Presenter Next".into(), preview);
            self.paint_slide(&mut panel, next, preview, false, true);
            if response
                .on_hover_text("Advance to the next slide")
                .clicked()
            {
                self.state.select(Some(next.id));
            }
        } else {
            panel.label(RichText::new("End of deck").color(Color32::LIGHT_GRAY));
        }

        panel.add_space(8.0);
        panel.label(
            RichText::new("SPEAKER NOTES")
                .small()
                .strong()
                .color(Color32::LIGHT_GRAY),
        );
        let notes = &self.deck.slides[index].notes;
        let hint = if notes.trim().is_empty() {
            "No speaker notes for this slide."
        } else {
            notes
        };
        let notes_rect = panel.available_rect_before_wrap();
        self.controls
            .insert("Pitch Deck Presenter Notes".into(), notes_rect);
        egui::ScrollArea::vertical()
            .id_salt(("presenter-notes", self.deck.slides[index].id))
            .show(&mut panel, |ui| {
                ui.label(
                    RichText::new(hint)
                        .font(slide_font(17.0))
                        .color(Color32::WHITE),
                );
            });
    }
}
