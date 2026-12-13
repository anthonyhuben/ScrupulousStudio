use crate::{ScriptApp, color};
use egui::{Color32, RichText};
use scrupulous_studio_doc::{Document, Element};
use scrupulous_studio_engine::backup::{BackupEntry, BackupVault};
use std::path::PathBuf;

pub(crate) struct BackupVaultWindow {
    screenplay: PathBuf,
    entries: Vec<BackupEntry>,
    selected: Option<PathBuf>,
    preview: Option<(PathBuf, Document)>,
    restore_confirmation: bool,
}

impl BackupVaultWindow {
    fn new(screenplay: PathBuf, entries: Vec<BackupEntry>) -> Self {
        Self {
            selected: entries.first().map(|entry| entry.path.clone()),
            screenplay,
            entries,
            preview: None,
            restore_confirmation: false,
        }
    }

    fn selected_entry(&self) -> Option<&BackupEntry> {
        self.entries
            .iter()
            .find(|entry| Some(entry.path.as_path()) == self.selected.as_deref())
    }

    fn load_preview(&mut self) {
        let Some(entry) = self.selected_entry() else {
            self.preview = None;
            return;
        };
        if self
            .preview
            .as_ref()
            .is_some_and(|(path, _)| path == &entry.path)
        {
            return;
        }
        self.preview = scrupulous_studio_engine::io::read(&entry.path)
            .ok()
            .map(|document| (entry.path.clone(), document));
    }
}

impl ScriptApp {
    pub fn set_backup_vault_root(&mut self, root: PathBuf) {
        self.backup_vault_root = Some(root);
    }

    pub fn open_backup_vault(&mut self) {
        let Some(screenplay) = self.session.path.clone() else {
            self.status = "Save this screenplay before opening its Backup Vault".into();
            return;
        };
        let Some(root) = self.backup_vault_root.clone() else {
            self.error = Some("Backup Vault storage is unavailable".into());
            return;
        };
        match BackupVault::new(root).list(&screenplay) {
            Ok(entries) => {
                self.backup_vault_window = Some(BackupVaultWindow::new(screenplay, entries))
            }
            Err(error) => self.error = Some(format!("Could not read the Backup Vault: {error}")),
        }
    }

    pub fn take_backup_restore_request(&mut self) -> Option<(PathBuf, PathBuf)> {
        self.backup_restore_request.take()
    }

    pub(crate) fn backup_vault_window(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.backup_vault_window.take() else {
            return;
        };
        state.load_preview();
        let palette = self.palette();
        let mut open = true;
        let mut restore_request = None;
        egui::Window::new("Backup Vault")
            .open(&mut open)
            .default_size([820.0, 560.0])
            .min_size([640.0, 420.0])
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(
                        state
                            .screenplay
                            .file_name()
                            .and_then(|name| name.to_str())
                            .unwrap_or("Screenplay"),
                    )
                    .strong(),
                );
                ui.label(
                    RichText::new("Up to 30 pre-save copies and 30 timed autosaves are kept for this file.")
                        .size(10.5)
                        .color(palette.muted),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(245.0);
                        ui.set_max_width(245.0);
                        ui.heading("Restore points");
                        ui.separator();
                        if state.entries.is_empty() {
                            ui.label("No backups yet. Scrupulous creates one before the next save and periodically while you edit.");
                        } else {
                            egui::ScrollArea::vertical()
                                .id_salt("backup-vault-list")
                                .max_height(410.0)
                                .show(ui, |ui| {
                                    for entry in &state.entries {
                                        let timestamp = format_backup_time(entry.timestamp_nanos);
                                        let selected =
                                            state.selected.as_deref() == Some(entry.path.as_path());
                                        let label = format!(
                                            "{}\n{} · {}",
                                            entry.kind.label(),
                                            timestamp,
                                            format_size(entry.bytes)
                                        );
                                        if ui.selectable_label(selected, label).clicked() {
                                            state.selected = Some(entry.path.clone());
                                            state.preview = None;
                                            state.restore_confirmation = false;
                                        }
                                    }
                                });
                        }
                    });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.set_min_width(475.0);
                        ui.set_max_width(520.0);
                        if let Some(entry) = state.selected_entry().cloned() {
                            ui.heading(format!("{} · {}", entry.kind.label(), format_backup_time(entry.timestamp_nanos)));
                            if let Some((_, document)) = state.preview.as_ref() {
                                ui.label(format!(
                                    "{} scenes · {} words · {} characters",
                                    document.scenes().len(),
                                    document.word_count(),
                                    document.characters().len()
                                ));
                                ui.separator();
                                egui::ScrollArea::vertical()
                                    .id_salt("backup-vault-preview")
                                    .max_height(340.0)
                                    .show(ui, |ui| preview_document(ui, document, palette.ink));
                            } else {
                                ui.label("This restore point could not be previewed.");
                            }
                            ui.add_space(8.0);
                            if self.unsaved() {
                                ui.label(
                                    RichText::new("Save or discard current changes before restoring a backup.")
                                        .color(Color32::from_rgb(190, 80, 60)),
                                );
                            } else if state.restore_confirmation {
                                ui.label("The current saved file will also be copied into the vault.");
                                ui.horizontal(|ui| {
                                    if ui.button("Confirm Restore").clicked() {
                                        restore_request = Some(entry.path.clone());
                                    }
                                    if ui.button("Cancel").clicked() {
                                        state.restore_confirmation = false;
                                    }
                                });
                            } else if ui
                                .add_enabled(state.preview.is_some(), egui::Button::new("Restore Selected Backup…"))
                                .clicked()
                            {
                                state.restore_confirmation = true;
                            }
                        } else {
                            ui.label("Select a restore point to preview it.");
                        }
                    });
                });
            });
        if let Some(path) = restore_request {
            self.backup_restore_request = Some((state.screenplay.clone(), path));
        } else if open {
            self.backup_vault_window = Some(state);
        }
    }
}

fn preview_document(ui: &mut egui::Ui, document: &Document, ink: Color32) {
    for paragraph in &document.paragraphs {
        let text = paragraph.display_text();
        if text.trim().is_empty() {
            ui.add_space(4.0);
            continue;
        }
        let label = match paragraph.kind {
            Element::SceneHeading => RichText::new(text)
                .strong()
                .color(color(scrupulous_studio_doc::Color(51, 112, 170))),
            Element::Character => RichText::new(text).strong().color(ink),
            Element::Dialogue | Element::Parenthetical => RichText::new(text).color(ink),
            _ => RichText::new(text).color(ink),
        };
        ui.label(label);
    }
}

fn format_backup_time(timestamp_nanos: u128) -> String {
    let timestamp =
        scrupulous_studio_engine::format_timestamp((timestamp_nanos / 1_000_000_000) as u64);
    let milliseconds = (timestamp_nanos % 1_000_000_000) / 1_000_000;
    format!("{timestamp}.{milliseconds:03} UTC")
}

fn format_size(bytes: u64) -> String {
    if bytes < 1024 * 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}
