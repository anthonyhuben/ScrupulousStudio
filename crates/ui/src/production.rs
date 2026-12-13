use crate::*;
use scrupulous_studio_doc::{Scene, ScheduleEntry};
impl ScriptApp {
    pub(crate) fn current_scene(&self) -> Option<Scene> {
        let index = self.session.document.index(self.session.selected)?;
        self.session
            .document
            .scenes()
            .into_iter()
            .find(|s| index >= s.start && index < s.end)
    }

    pub(crate) fn schedule_view(&mut self, ui: &mut egui::Ui) {
        ui.heading(format!(
            "{} - Shooting Schedule",
            self.session.document.title_page.title
        ));
        let scenes = self.session.document.scenes();
        let mut rows = self.session.document.schedule.clone();
        let original = rows.clone();
        ui.horizontal(|ui| {
            if ui.button("Generate From Script").clicked() {
                rows = scenes
                    .iter()
                    .filter(|s| !s.omitted)
                    .map(|s| ScheduleEntry::Scene {
                        scene: s.id,
                        day: 1,
                        minutes: 30,
                    })
                    .collect();
            }
            if ui.button("Add Day Break").clicked() {
                let day = rows.last().map_or(1, |r| match r {
                    ScheduleEntry::Scene { day, .. } | ScheduleEntry::Break { day, .. } => *day,
                });
                rows.push(ScheduleEntry::Break {
                    label: "End of day".into(),
                    day,
                    minutes: 0,
                });
            }
            if ui.button("Add Break").clicked() {
                rows.push(ScheduleEntry::Break {
                    label: "Lunch".into(),
                    day: 1,
                    minutes: 60,
                });
            }
            if ui.button("Sort By Set").clicked() {
                rows.sort_by_key(|r| match r {
                    ScheduleEntry::Scene { scene, .. } => scenes
                        .iter()
                        .find(|s| s.id == *scene)
                        .map(|s| s.heading.clone())
                        .unwrap_or_default(),
                    ScheduleEntry::Break { label, .. } => label.clone(),
                });
            }
            if ui.button("Export CSV").clicked() {
                self.file_action = Some(FileAction::ExportSchedule);
            }
        });
        ui.add_space(15.0);
        let mut movement = None;
        let mut remove = None;
        egui::ScrollArea::both().show(ui, |ui| {
            egui::Grid::new("shooting-schedule")
                .striped(true)
                .spacing(Vec2::new(14.0, 12.0))
                .show(ui, |ui| {
                    for label in [
                        "Day",
                        "Scene / Break",
                        "INT/EXT",
                        "Set",
                        "Day/Night",
                        "Studio/Location",
                        "Minutes",
                        "Cast",
                        "Order",
                    ] {
                        ui.label(RichText::new(label).strong());
                    }
                    ui.end_row();
                    for (n, row) in rows.iter_mut().enumerate() {
                        match row {
                            ScheduleEntry::Scene {
                                scene,
                                day,
                                minutes,
                            } => {
                                let Some(s) = scenes.iter().find(|s| s.id == *scene) else {
                                    continue;
                                };
                                let (ie, set, tod) = heading_parts(&s.heading);
                                ui.add(egui::DragValue::new(day).range(1..=100000));
                                if ui.link(&s.number).clicked() {
                                    self.select(s.id);
                                    self.view = View::Pages;
                                }
                                ui.label(ie);
                                ui.label(set);
                                ui.label(tod);
                                ui.label(
                                    if self
                                        .session
                                        .document
                                        .production
                                        .get(scene)
                                        .is_some_and(|m| m.studio)
                                    {
                                        "Studio"
                                    } else {
                                        "Location"
                                    },
                                );
                                ui.add(egui::DragValue::new(minutes).range(0..=1440));
                                ui.label(s.characters.join(", "));
                            }
                            ScheduleEntry::Break {
                                label,
                                day,
                                minutes,
                            } => {
                                ui.add(egui::DragValue::new(day).range(1..=100000));
                                ui.text_edit_singleline(label);
                                for _ in 0..4 {
                                    ui.label("");
                                }
                                ui.add(egui::DragValue::new(minutes).range(0..=1440));
                                ui.label("");
                            }
                        }
                        ui.horizontal(|ui| {
                            if ui.small_button("Up").clicked() && n > 0 {
                                movement = Some((n, n - 1));
                            }
                            if ui.small_button("Down").clicked() {
                                movement = Some((n, n + 1));
                            }
                            let delete =
                                ui.small_button(RichText::new("x").color(Color32::TRANSPARENT));
                            icons::draw(
                                ui.painter(),
                                egui::Rect::from_center_size(
                                    delete.rect.center(),
                                    Vec2::splat(10.0),
                                ),
                                icons::Icon::Close,
                                ui.style().interact(&delete).fg_stroke.color,
                                Color32::TRANSPARENT,
                            );
                            if delete.clicked() {
                                remove = Some(n);
                            }
                        });
                        ui.end_row();
                    }
                });
        });
        if let Some((a, b)) = movement
            && b < rows.len()
        {
            rows.swap(a, b);
        }
        if let Some(n) = remove {
            rows.remove(n);
        }
        if rows != original {
            self.command(Command::SetSchedule { rows });
        }
        if self.session.document.schedule.is_empty() {
            ui.label("Generate a schedule to arrange scenes into shooting days.");
        }
    }
}
pub(crate) fn heading_parts(heading: &str) -> (String, String, String) {
    let (base, time) = heading.rsplit_once(" - ").unwrap_or((heading, ""));
    let (ie, set) = base.split_once(' ').unwrap_or(("", base));
    (ie.trim_end_matches('.').into(), set.into(), time.into())
}
