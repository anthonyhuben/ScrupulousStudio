//! Character assignments and cached, read-only screenplay statistics.
use crate::*;
use scrupulous_studio_doc::{Gender, GenderAnalysis};

pub(crate) struct GenderWindow {
    pub report: GenderAnalysis,
    pub rows: Vec<usize>,
    generation: u64,
    document: Id,
    query: String,
    pub words: bool,
}
impl GenderWindow {
    fn filter(&mut self) {
        let query = self.query.trim().to_uppercase();
        self.rows = self
            .report
            .characters
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.name.contains(&query).then_some(i))
            .collect();
    }
    fn refresh(&mut self, app: &ScriptApp) {
        self.report = scrupulous_studio_engine::gender::analyze(&app.session.document);
        self.generation = app.session.generation;
        self.filter();
    }
}

fn category_color(gender: Gender, dark: bool) -> Color32 {
    match (gender, dark) {
        (Gender::Men, false) => Color32::from_rgb(52, 104, 121),
        (Gender::Men, true) => Color32::from_rgb(120, 187, 203),
        (Gender::Women, false) => Color32::from_rgb(22, 135, 163),
        (Gender::Women, true) => Color32::from_rgb(74, 195, 220),
        (Gender::Unspecified, false) => Color32::from_rgb(129, 102, 132),
        (Gender::Unspecified, true) => Color32::from_rgb(190, 156, 195),
    }
}

impl ScriptApp {
    pub fn open_gender_analysis(&mut self) {
        if !self.has_document() || self.gender_analysis.is_some() {
            return;
        }
        let mut state = GenderWindow {
            report: GenderAnalysis::default(),
            rows: Vec::new(),
            generation: 0,
            document: self.active_document,
            query: String::new(),
            words: false,
        };
        state.refresh(self);
        self.completion_active = None;
        self.gender_analysis = Some(state);
    }
    pub fn gender_analysis_pdf(&self) -> Result<Vec<u8>, String> {
        if !self.has_document() || self.gender_analysis.is_none() {
            return Err("Open Gender Analysis for a screenplay first.".into());
        }
        let document = scrupulous_switcher::typography::export_document(&self.session.document)
            .map_err(|error| error.to_string())?;
        let report = scrupulous_studio_engine::gender::analyze(&document);
        scrupulous_switcher::gender_report::pdf(&document.title_page.title, &report)
            .map_err(|e| e.to_string())
    }
    pub(crate) fn gender_window(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.gender_analysis.take() else {
            return;
        };
        if !self.has_document() || state.document != self.active_document {
            return;
        }
        if state.generation != self.session.generation {
            state.refresh(self);
        }
        let screen = ctx.content_rect();
        let width = (screen.width() - 64.0).clamp(650.0, 1080.0);
        let height = (screen.height() - 230.0).clamp(290.0, 570.0);
        let mut close = false;
        let mut assignment = None;
        let mut undo = false;
        let mut redo = false;
        let modal = egui::Modal::new(egui::Id::unique("gender-analysis-window")).show(ctx, |ui| {
            ui.set_width(width);
            ui.heading("Gender Analysis");
            ui.label(RichText::new("Role words are detected automatically. You can change any assignment.").small().color(self.palette().muted));
            ui.separator();
            ui.allocate_ui_with_layout(Vec2::new(width, height), egui::Layout::left_to_right(egui::Align::Min), |ui| {
                let left = (width - 24.0) * 0.54;
                ui.allocate_ui_with_layout(Vec2::new(left, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(left);
                    assignment = self.gender_character_list(ui, &mut state, height);
                });
                ui.add_space(16.0);
                ui.allocate_ui_with_layout(Vec2::new(width - left - 24.0, height), egui::Layout::top_down(egui::Align::Min), |ui| {
                    ui.set_width(width - left - 24.0);
                    egui::ScrollArea::vertical().id_salt("gender-summary").max_height(height).auto_shrink([false, false]).show(ui, |ui| {
                        self.gender_breakdown(ui, "CHARACTERS", state.report.totals.each_ref().map(|t| t.characters));
                        ui.add_space(15.0);
                        ui.separator();
                        ui.label(RichText::new("DIALOGUE").strong().color(self.palette().muted));
                        ui.horizontal(|ui| {
                            let r = ui.radio_value(&mut state.words, false, "Lines");
                            self.control_rects.insert("Gender Lines".into(), r.rect);
                            let r = ui.radio_value(&mut state.words, true, "Words Spoken");
                            self.control_rects.insert("Gender Words Spoken".into(), r.rect);
                        });
                        self.gender_breakdown(ui, "", state.report.totals.each_ref().map(|t| if state.words { t.words } else { t.lines }));
                        ui.add_space(15.0);
                        ui.separator();
                        ui.label(RichText::new("INTERACTIONS").strong().color(self.palette().muted));
                        let n = state.report.scenes_with_women;
                        ui.label(format!("{n} {} with two or more women speaking", if n == 1 { "scene" } else { "scenes" }))
                            .on_hover_text("Counts scenes where at least two distinct characters assigned to Women have dialogue.");
                        ui.label(RichText::new(format!("{} scenes analyzed", state.report.scenes)).small().color(self.palette().muted));
                    });
                });
            });
            ui.separator();
            ui.label(RichText::new("Lines count dialogue paragraphs. Omitted scenes are excluded.").small().color(self.palette().muted));
            ui.horizontal(|ui| {
                let r = ui.add_enabled(self.session.can_undo(), egui::Button::new("Undo"));
                self.control_rects.insert("Gender Undo".into(), r.rect); undo = r.clicked();
                let r = ui.add_enabled(self.session.can_redo(), egui::Button::new("Redo"));
                self.control_rects.insert("Gender Redo".into(), r.rect); redo = r.clicked();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = ui.button("Close");
                    self.control_rects.insert("Close Gender Analysis".into(), r.rect); close = r.clicked();
                    let r = ui.button("Generate PDF…");
                    self.control_rects.insert("Gender Generate PDF".into(), r.rect);
                    if r.clicked() { self.file_action = Some(FileAction::ExportGenderAnalysis); }
                });
            });
        });
        self.control_rects
            .insert("Gender Analysis Window".into(), modal.response.rect);
        if let Some(command) = assignment {
            self.command(command);
            state.refresh(self);
        }
        if undo {
            self.session.undo();
            state.refresh(self);
        }
        if redo {
            self.session.redo();
            state.refresh(self);
        }
        if !close && !modal.should_close() {
            self.gender_analysis = Some(state);
        }
    }

    fn gender_character_list(
        &mut self,
        ui: &mut egui::Ui,
        state: &mut GenderWindow,
        height: f32,
    ) -> Option<Command> {
        let mut assignment = None;
        let response = ui.add(
            egui::TextEdit::singleline(&mut state.query)
                .id(egui::Id::unique("gender-filter"))
                .hint_text("Filter characters…")
                .desired_width(ui.available_width())
                .char_limit(256),
        );
        self.control_rects
            .insert("Gender Filter".into(), response.rect);
        if response.changed() {
            state.filter();
        }
        let choice_width = 76.0;
        let name_width = (ui.available_width() - choice_width * 3.0 - 24.0).max(60.0);
        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                Vec2::new(name_width, 24.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.set_min_width(name_width);
                    ui.label(RichText::new("Character").strong());
                },
            );
            for gender in Gender::ALL {
                ui.add_sized(
                    [choice_width, 24.0],
                    egui::Label::new(RichText::new(gender.label()).small().strong()),
                );
            }
        });
        ui.separator();
        if state.report.characters.is_empty() {
            ui.label("Add Character and Dialogue elements to analyze your screenplay.");
        } else if state.rows.is_empty() {
            ui.label("No characters match this filter.");
        }
        egui::ScrollArea::vertical()
            .id_salt("gender-characters")
            .max_height((height - 96.0).max(100.0))
            .auto_shrink([false, false])
            .show_rows(ui, 28.0, state.rows.len(), |ui, range| {
                for index in range {
                    let character = &state.report.characters[state.rows[index]];
                    ui.push_id(&character.name, |ui| {
                        ui.horizontal(|ui| {
                            let r = ui
                                .allocate_ui_with_layout(
                                    Vec2::new(name_width, 28.0),
                                    egui::Layout::left_to_right(egui::Align::Center),
                                    |ui| {
                                        ui.set_min_width(name_width);
                                        ui.add(egui::Label::new(&character.name).truncate())
                                    },
                                )
                                .inner;
                            self.control_rects
                                .insert(format!("Gender Character {}", character.name), r.rect);
                            let source = if self
                                .session
                                .document
                                .character_genders
                                .contains_key(&character.name)
                            {
                                "Assigned"
                            } else {
                                "Automatic"
                            };
                            r.on_hover_text(format!(
                                "{} · {} lines · {} words · {source}",
                                character.name, character.lines, character.words
                            ))
                            .context_menu(|ui| {
                                let r = ui.button("Use Automatic Detection");
                                self.control_rects
                                    .insert(format!("Gender Auto {}", character.name), r.rect);
                                if r.clicked() {
                                    assignment = Some(Command::ResetCharacterGender {
                                        name: character.name.clone(),
                                    });
                                    ui.close();
                                }
                            });
                            for gender in Gender::ALL {
                                ui.allocate_ui_with_layout(
                                    Vec2::new(choice_width, 28.0),
                                    egui::Layout::centered_and_justified(
                                        egui::Direction::LeftToRight,
                                    ),
                                    |ui| {
                                        let r =
                                            ui.radio(character.gender == gender, "").on_hover_text(
                                                format!("{}: {}", character.name, gender.label()),
                                            );
                                        self.control_rects.insert(
                                            format!("Gender {} {}", character.name, gender.label()),
                                            r.rect,
                                        );
                                        if r.clicked() && character.gender != gender {
                                            assignment = Some(Command::SetCharacterGender {
                                                name: character.name.clone(),
                                                gender,
                                            });
                                        }
                                    },
                                );
                            }
                        });
                    });
                }
            });
        ui.label(
            RichText::new(format!(
                "{} characters · Assignments save with the screenplay",
                state.report.characters.len()
            ))
            .small()
            .color(self.palette().muted),
        );
        assignment
    }

    fn gender_breakdown(&mut self, ui: &mut egui::Ui, heading: &str, values: [usize; 3]) {
        if !heading.is_empty() {
            ui.label(RichText::new(heading).strong().color(self.palette().muted));
        }
        let total: usize = values.iter().sum();
        let percentages = GenderAnalysis::percentages(values);
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 23.0), egui::Sense::hover());
        ui.painter().rect_filled(rect, 2, self.palette().line);
        let mut x = rect.left();
        for gender in Gender::ALL {
            let width = if total == 0 {
                0.0
            } else {
                rect.width() * values[gender.index()] as f32 / total as f32
            };
            ui.painter().rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(x, rect.top()),
                    Vec2::new(width, rect.height()),
                ),
                0,
                category_color(gender, self.dark),
            );
            x += width;
        }
        for gender in Gender::ALL {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(gender.label())
                        .strong()
                        .color(category_color(gender, self.dark)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_sized(
                        [42.0, 22.0],
                        egui::Label::new(format!("{}%", percentages[gender.index()])),
                    );
                    ui.add_sized(
                        [58.0, 22.0],
                        egui::Label::new(values[gender.index()].to_string()),
                    );
                });
            });
        }
    }
}
