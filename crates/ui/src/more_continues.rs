use crate::ScriptApp;

impl ScriptApp {
    pub(crate) fn more_continues_window(&mut self, ctx: &egui::Context) {
        let manuscript_font = if self.session.document.kind.is_academic_writing() {
            self.session
                .document
                .writer_preferences
                .academic_font
                .family_name()
        } else if self.session.document.kind.is_novel() {
            self.session
                .document
                .writer_preferences
                .novel_font
                .family_name()
        } else {
            "Courier Prime"
        };
        let Some(settings) = self.more_continues_settings.as_mut() else {
            return;
        };
        let mut close = false;
        let mut apply = false;
        let modal =
            egui::Modal::new(egui::Id::unique("mores-and-continues-window")).show(ctx, |ui| {
                ui.set_min_width(360.0);
                ui.heading("Dialogue Breaks");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut settings.dialogue_more, "Bottom of page:");
                    ui.add_enabled(
                        settings.dialogue_more,
                        egui::TextEdit::singleline(&mut settings.dialogue_more_text)
                            .desired_width(132.0),
                    );
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut settings.dialogue_continued, "Top of next page:");
                    ui.add_enabled(
                        settings.dialogue_continued,
                        egui::TextEdit::singleline(&mut settings.dialogue_continued_text)
                            .desired_width(132.0),
                    );
                });
                ui.checkbox(
                    &mut settings.automatic_character_continued,
                    "Automatic Character continueds",
                );

                ui.add_space(8.0);
                ui.heading("Scene Breaks");
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.checkbox(&mut settings.scene_bottom, "Bottom of page:");
                    ui.add_enabled(
                        settings.scene_bottom,
                        egui::TextEdit::singleline(&mut settings.scene_bottom_text)
                            .desired_width(132.0),
                    );
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut settings.scene_top, "Top of next page:");
                    ui.add_enabled(
                        settings.scene_top,
                        egui::TextEdit::singleline(&mut settings.scene_top_text)
                            .desired_width(132.0),
                    );
                });
                ui.checkbox(&mut settings.scene_number, "CONTINUED: (#)");

                ui.add_space(8.0);
                ui.heading("Text Font");
                ui.add_space(6.0);
                ui.vertical_centered(|ui| {
                    ui.label(manuscript_font);
                    if ui.button("Set Font…").clicked() {
                        settings.font_family = manuscript_font.into();
                    }
                });
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.add_space(ui.available_width() - 226.0);
                    if ui.button("Cancel").clicked() {
                        close = true;
                    }
                    if ui.button("OK").clicked() {
                        apply = true;
                    }
                });
            });
        if close || modal.should_close() {
            self.more_continues_settings = None;
        } else if apply && let Some(settings) = self.more_continues_settings.take() {
            self.writer_preferences.automatic_character_continued =
                settings.automatic_character_continued;
            self.command(scrupulous_studio_engine::Command::SetMoreContinuesSettings { settings });
        }
    }
}
