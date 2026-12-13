use crate::*;
use scrupulous_studio_doc::Id;
use scrupulous_studio_engine::diff::{DiffFilter, DraftDiff, ParagraphDiff, ParagraphDiffKind};

pub struct DraftCompareDialog {
    pub diff: DraftDiff,
    pub filter: DiffFilter,
    pub search_query: String,
    pub restore_version: Option<Id>,
}

impl DraftCompareDialog {
    pub fn new(diff: DraftDiff, restore_version: Option<Id>) -> Self {
        Self {
            diff,
            filter: DiffFilter::ChangedOnly,
            search_query: String::new(),
            restore_version,
        }
    }
}

impl ScriptApp {
    pub(crate) fn draft_compare_window(&mut self, ctx: &egui::Context) {
        let Some(dialog) = self.draft_compare.as_mut() else {
            return;
        };

        let mut open = true;
        let mut close_dialog = false;
        let mut restore_id = None;

        egui::Window::new(format!(
            "Draft Comparison: {} → {}",
            dialog.diff.base_name, dialog.diff.target_name
        ))
        .open(&mut open)
        .default_width(740.0)
        .default_height(600.0)
        .min_width(520.0)
        .min_height(380.0)
        .resizable(true)
        .show(ctx, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Comparing:").size(12.0).color(Color32::GRAY));
                ui.label(RichText::new(&dialog.diff.base_name).strong().size(12.0));
                ui.label("→");
                ui.label(RichText::new(&dialog.diff.target_name).strong().size(12.0));
            });

            ui.add_space(4.0);

            // Statistics Bar
            ui.horizontal_wrapped(|ui| {
                let add_str = format!("+{} Added", dialog.diff.added_count);
                ui.colored_label(Color32::from_rgb(34, 139, 34), add_str);

                let mod_str = format!("~{} Modified", dialog.diff.modified_count);
                ui.colored_label(theme::accent_color(ui.visuals().dark_mode), mod_str);

                let del_str = format!("-{} Deleted", dialog.diff.deleted_count);
                ui.colored_label(Color32::from_rgb(205, 50, 50), del_str);

                let unch_str = format!("={} Unchanged", dialog.diff.unchanged_count);
                ui.colored_label(Color32::from_rgb(120, 120, 120), unch_str);

                ui.separator();

                let delta = dialog.diff.word_delta();
                let delta_sign = if delta >= 0 {
                    format!("+{delta}")
                } else {
                    format!("{delta}")
                };
                ui.label(format!(
                    "Words: {} → {} ({delta_sign})",
                    dialog.diff.base_word_count, dialog.diff.target_word_count
                ));

                ui.label(format!(
                    "Scenes: {} → {}",
                    dialog.diff.base_scene_count, dialog.diff.target_scene_count
                ));
            });

            ui.separator();

            // Filter Bar
            ui.horizontal_wrapped(|ui| {
                ui.label("Filter:");
                for filter_opt in [
                    DiffFilter::ChangedOnly,
                    DiffFilter::All,
                    DiffFilter::AddedOnly,
                    DiffFilter::ModifiedOnly,
                    DiffFilter::DeletedOnly,
                ] {
                    if ui
                        .selectable_label(dialog.filter == filter_opt, filter_opt.label())
                        .clicked()
                    {
                        dialog.filter = filter_opt;
                    }
                }

                ui.add_space(10.0);
                ui.label("Search:");
                ui.add(egui::TextEdit::singleline(&mut dialog.search_query).desired_width(130.0));
            });

            ui.separator();

            // Diff content list
            let query = dialog.search_query.trim().to_lowercase();
            let filtered_paras: Vec<&ParagraphDiff> = dialog
                .diff
                .filter(dialog.filter)
                .into_iter()
                .filter(|p| {
                    if query.is_empty() {
                        true
                    } else {
                        p.text.to_lowercase().contains(&query)
                            || match &p.kind {
                                ParagraphDiffKind::Modified {
                                    old_text, new_text, ..
                                } => {
                                    old_text.to_lowercase().contains(&query)
                                        || new_text.to_lowercase().contains(&query)
                                }
                                _ => false,
                            }
                    }
                })
                .collect();

            if filtered_paras.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(30.0);
                    if dialog.diff.has_changes() {
                        ui.label("No paragraphs match the active filter.");
                    } else {
                        ui.label(
                            RichText::new("Both drafts are identical. No differences found.")
                                .italics(),
                        );
                    }
                    ui.add_space(30.0);
                });
            } else {
                egui::ScrollArea::vertical()
                    .id_salt("draft-diff-scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut last_scene: Option<&str> = None;

                        for p in filtered_paras {
                            if let Some(ref heading) = p.scene_heading
                                && last_scene != Some(heading.as_str())
                            {
                                ui.add_space(8.0);
                                ui.label(
                                    RichText::new(heading)
                                        .strong()
                                        .size(13.0)
                                        .color(Color32::from_rgb(34, 113, 111)),
                                );
                                ui.separator();
                                last_scene = Some(heading.as_str());
                            }

                            match &p.kind {
                                ParagraphDiffKind::Added => {
                                    ui.group(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.colored_label(
                                                Color32::from_rgb(34, 139, 34),
                                                "[+ ADDED]",
                                            );
                                            ui.label(
                                                RichText::new(p.element.label())
                                                    .italics()
                                                    .size(11.0),
                                            );
                                        });
                                        ui.label(
                                            RichText::new(&p.text)
                                                .color(Color32::from_rgb(20, 110, 20)),
                                        );
                                    });
                                }
                                ParagraphDiffKind::Deleted => {
                                    ui.group(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.colored_label(
                                                Color32::from_rgb(205, 50, 50),
                                                "[- DELETED]",
                                            );
                                            ui.label(
                                                RichText::new(p.element.label())
                                                    .italics()
                                                    .size(11.0),
                                            );
                                        });
                                        ui.label(
                                            RichText::new(&p.text)
                                                .strikethrough()
                                                .color(Color32::from_rgb(160, 40, 40)),
                                        );
                                    });
                                }
                                ParagraphDiffKind::Modified {
                                    old_text,
                                    new_text,
                                    old_kind,
                                    new_kind,
                                } => {
                                    ui.group(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.colored_label(
                                                theme::accent_color(ui.visuals().dark_mode),
                                                "[~ MODIFIED]",
                                            );
                                            if old_kind != new_kind {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} → {}",
                                                        old_kind.label(),
                                                        new_kind.label()
                                                    ))
                                                    .italics()
                                                    .size(11.0),
                                                );
                                            } else {
                                                ui.label(
                                                    RichText::new(new_kind.label())
                                                        .italics()
                                                        .size(11.0),
                                                );
                                            }
                                        });
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(
                                                RichText::new("Before:")
                                                    .size(11.0)
                                                    .color(Color32::GRAY),
                                            );
                                            ui.label(
                                                RichText::new(old_text)
                                                    .strikethrough()
                                                    .color(Color32::from_rgb(160, 40, 40)),
                                            );
                                        });
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(
                                                RichText::new("After: ")
                                                    .size(11.0)
                                                    .color(Color32::GRAY),
                                            );
                                            ui.label(
                                                RichText::new(new_text)
                                                    .color(Color32::from_rgb(20, 110, 20)),
                                            );
                                        });
                                    });
                                }
                                ParagraphDiffKind::Unchanged => {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("=").color(Color32::GRAY));
                                        ui.label(
                                            RichText::new(p.element.label())
                                                .italics()
                                                .size(10.0)
                                                .color(Color32::GRAY),
                                        );
                                        ui.label(RichText::new(&p.text).size(12.0));
                                    });
                                }
                            }
                            ui.add_space(2.0);
                        }
                    });
            }

            ui.add_space(6.0);
            ui.separator();

            // Bottom action buttons
            ui.horizontal(|ui| {
                if let Some(ver_id) = dialog.restore_version
                    && ui.button("Restore Base Draft").clicked()
                {
                    restore_id = Some(ver_id);
                    close_dialog = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        close_dialog = true;
                    }
                });
            });
        });

        if close_dialog {
            open = false;
        }

        if let Some(ver_id) = restore_id {
            self.command(Command::RestoreVersion { id: ver_id });
            self.scroll_to = None;
            self.status = "Draft restored".into();
        }

        if !open {
            self.draft_compare = None;
        }
    }
}
