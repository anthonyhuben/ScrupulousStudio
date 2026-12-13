//! Review paragraphs extracted from scanned documents before they are added to the workspace.
use egui::{Color32, RichText, Sense};
use scrupulous_studio_doc::{Document, Element, Id, TitlePage};
use std::collections::{BTreeMap, BTreeSet};

const ROW_HEIGHT: f32 = 42.0;
const MAX_UNDO: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfImportReviewAction {
    Import,
    Cancel,
}

#[derive(Clone, Debug)]
struct ReviewRow {
    id: Id,
    page: Option<usize>,
    kind: Element,
    original_kind: Element,
    text: String,
    original_text: String,
    type_locked: bool,
}

#[derive(Clone, Copy, Debug)]
struct KindChange {
    row: usize,
    before: Element,
}

/// A cancellable editing surface for the paragraphs reconstructed from a PDF.
pub struct PdfImportReview {
    filename: String,
    title_page: TitlePage,
    rows: Vec<ReviewRow>,
    selected: BTreeSet<usize>,
    bulk_kind: Element,
    changed_only: bool,
    undo: Vec<Vec<KindChange>>,
}

impl PdfImportReview {
    pub fn new(filename: String, document: &Document, pages: &[(Id, usize)]) -> Self {
        let page_by_id: BTreeMap<_, _> = pages.iter().copied().collect();
        let rows = document
            .paragraphs
            .iter()
            .filter(|paragraph| paragraph.kind != Element::PageBreak)
            .map(|paragraph| ReviewRow {
                id: paragraph.id,
                page: page_by_id.get(&paragraph.id).copied(),
                kind: paragraph.kind,
                original_kind: paragraph.kind,
                text: paragraph.text.clone(),
                original_text: paragraph.text.clone(),
                type_locked: paragraph.dual,
            })
            .collect();
        Self {
            filename,
            title_page: document.title_page.clone(),
            rows,
            selected: BTreeSet::new(),
            bulk_kind: Element::Action,
            changed_only: false,
            undo: Vec::new(),
        }
    }

    pub fn apply_to(&self, document: &mut Document) {
        document.title_page = self.title_page.clone();
        for row in &self.rows {
            let Some(paragraph) = document.paragraphs.iter_mut().find(|p| p.id == row.id) else {
                continue;
            };
            paragraph.text.clone_from(&row.text);
            if paragraph.kind != row.kind {
                paragraph.kind = row.kind;
                paragraph.style_override = false;
                paragraph.definition = None;
                if row.kind != Element::SceneHeading {
                    paragraph.scene_number = None;
                    paragraph.omitted = false;
                }
                if row.kind != Element::Character {
                    paragraph.dual = false;
                }
            }
        }
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Option<PdfImportReviewAction> {
        let screen = ctx.content_rect();
        let width = (screen.width() - 40.0).clamp(320.0, 1080.0);
        let height = (screen.height() - 40.0).clamp(280.0, 760.0);
        let id = egui::Id::NULL.with("pdf-import-review-modal");
        let mut action = None;
        egui::Modal::new(id)
            .area(egui::Modal::default_area(id).fade_in(false))
            .frame(
                egui::Frame::popup(&ctx.style_of(ctx.theme()))
                    .fill(ctx.style_of(ctx.theme()).visuals.window_fill)
                    .inner_margin(egui::Margin::same(16))
                    .stroke(egui::Stroke::new(
                        1.0,
                        ctx.style_of(ctx.theme())
                            .visuals
                            .widgets
                            .noninteractive
                            .bg_stroke
                            .color,
                    )),
            )
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.set_max_width(width);
                ui.set_max_height(height);
                ui.horizontal(|ui| {
                    ui.heading("Review imported screenplay");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(&self.filename).small().color(Color32::GRAY));
                    });
                });
                ui.label("Check title-page details, extracted text, and paragraph types before adding this script.");
                ui.add_space(8.0);
                ui.collapsing("Edit title-page details", |ui| {
                    egui::Grid::new("pdf-import-review-title-page")
                        .num_columns(2)
                        .spacing([10.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("Title");
                            ui.add_sized(
                                [ui.available_width().max(180.0), 42.0],
                                egui::TextEdit::multiline(&mut self.title_page.title)
                                    .desired_rows(2),
                            );
                            ui.end_row();
                            ui.label("Credit");
                            ui.add_sized(
                                [ui.available_width().max(180.0), 26.0],
                                egui::TextEdit::singleline(&mut self.title_page.credit),
                            );
                            ui.end_row();
                            ui.label("Author");
                            ui.add_sized(
                                [ui.available_width().max(180.0), 26.0],
                                egui::TextEdit::singleline(&mut self.title_page.author),
                            );
                            ui.end_row();
                            ui.label("Source");
                            ui.add_sized(
                                [ui.available_width().max(180.0), 42.0],
                                egui::TextEdit::multiline(&mut self.title_page.source)
                                    .desired_rows(2),
                            );
                            ui.end_row();
                            ui.label("Draft date");
                            ui.add_sized(
                                [ui.available_width().max(180.0), 26.0],
                                egui::TextEdit::singleline(&mut self.title_page.draft_date),
                            );
                            ui.end_row();
                            ui.label("Contact");
                            ui.add_sized(
                                [ui.available_width().max(180.0), 42.0],
                                egui::TextEdit::multiline(&mut self.title_page.contact)
                                    .desired_rows(2),
                            );
                            ui.end_row();
                        });
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut self.changed_only, "Changed rows only");
                    ui.label(format!(
                        "{} paragraphs · {} scenes · {} characters · {} edited",
                        self.rows.len(),
                        self.rows
                            .iter()
                            .filter(|row| row.kind == Element::SceneHeading)
                            .count(),
                        self.rows
                            .iter()
                            .filter(|row| row.kind == Element::Character)
                            .map(|row| row.text.trim().to_ascii_uppercase())
                            .collect::<BTreeSet<_>>()
                            .len(),
                        self.changed_count()
                    ));
                    if ui.button("Select visible").clicked() {
                        self.selected.extend(self.visible_indices());
                    }
                    if ui.button("Clear selection").clicked() {
                        self.selected.clear();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Set selected type to");
                    egui::ComboBox::from_id_salt("pdf-import-review-bulk-kind")
                        .selected_text(self.bulk_kind.label())
                        .show_ui(ui, |ui| {
                            for kind in Element::EDITABLE {
                                ui.selectable_value(&mut self.bulk_kind, kind, kind.label());
                            }
                        });
                    let apply = ui.add_enabled(
                        !self.selected.is_empty(),
                        egui::Button::new("Apply to selected"),
                    );
                    if apply.clicked() {
                        self.set_selected_kind();
                    }
                    let undo = ui
                        .add_enabled(!self.undo.is_empty(), egui::Button::new("Undo type change"));
                    if undo.clicked() {
                        self.undo_kind_change();
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [66.0, 22.0],
                        egui::Label::new(RichText::new("PAGE").small().strong()),
                    );
                    ui.add_sized(
                        [150.0, 22.0],
                        egui::Label::new(RichText::new("ELEMENT").small().strong()),
                    );
                    ui.label(RichText::new("EXTRACTED TEXT · EDITABLE").small().strong());
                });
                let visible = self.visible_indices();
                egui::ScrollArea::vertical()
                    .id_salt("pdf-import-review-rows")
                    .auto_shrink([false, false])
                    .show_rows(ui, ROW_HEIGHT, visible.len(), |ui, range| {
                        for visible_index in range {
                            let index = visible[visible_index];
                            let was_selected = self.selected.contains(&index);
                            let mut selection = None;
                            let mut kind_change = None;
                            ui.horizontal(|ui| {
                                let row = &mut self.rows[index];
                                let previous_kind = row.kind;
                                let mut selected = was_selected;
                                let checkbox = ui.checkbox(&mut selected, "");
                                if checkbox.changed() {
                                    selection = Some(selected);
                                }
                                ui.add_sized(
                                    [42.0, 30.0],
                                    egui::Label::new(
                                        row.page.map_or("—".to_owned(), |p| p.to_string()),
                                    )
                                    .sense(Sense::hover()),
                                );
                                if row.type_locked {
                                    ui.add_sized([135.0, 30.0], egui::Label::new(row.kind.label()));
                                } else {
                                    egui::ComboBox::from_id_salt((
                                        "pdf-import-review-kind",
                                        row.id,
                                    ))
                                    .width(135.0)
                                    .selected_text(row.kind.label())
                                    .show_ui(ui, |ui| {
                                        for kind in Element::EDITABLE {
                                            ui.selectable_value(&mut row.kind, kind, kind.label());
                                        }
                                    });
                                }
                                ui.add_sized(
                                    [ui.available_width().max(120.0), 30.0],
                                    egui::TextEdit::singleline(&mut row.text)
                                        .hint_text("Imported text"),
                                );
                                if row.kind != previous_kind {
                                    kind_change = Some(previous_kind);
                                }
                            });
                            if let Some(selected) = selection {
                                if selected {
                                    self.selected.insert(index);
                                } else {
                                    self.selected.remove(&index);
                                }
                            }
                            if let Some(previous_kind) = kind_change {
                                self.record_kind_change(index, previous_kind);
                            }
                            ui.add_space(4.0);
                        }
                    });
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Cancel discards these review edits.")
                            .small()
                            .color(Color32::GRAY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Import reviewed script").clicked() {
                            action = Some(PdfImportReviewAction::Import);
                        }
                        if ui.button("Cancel").clicked() {
                            action = Some(PdfImportReviewAction::Cancel);
                        }
                    });
                });
            });
        action.or_else(|| {
            ctx.input(|input| input.key_pressed(egui::Key::Escape))
                .then_some(PdfImportReviewAction::Cancel)
        })
    }

    fn visible_indices(&self) -> Vec<usize> {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                !self.changed_only || row.kind != row.original_kind || row.text != row.original_text
            })
            .map(|(index, _)| index)
            .collect()
    }

    fn changed_count(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| row.kind != row.original_kind || row.text != row.original_text)
            .count()
    }

    fn set_selected_kind(&mut self) {
        let mut changes = Vec::new();
        for index in std::mem::take(&mut self.selected) {
            if let Some(row) = self.rows.get_mut(index)
                && !row.type_locked
                && row.kind != self.bulk_kind
            {
                changes.push(KindChange {
                    row: index,
                    before: row.kind,
                });
                row.kind = self.bulk_kind;
            }
        }
        self.push_undo(changes);
    }

    fn record_kind_change(&mut self, row: usize, before: Element) {
        self.push_undo(vec![KindChange { row, before }]);
    }

    fn push_undo(&mut self, changes: Vec<KindChange>) {
        if changes.is_empty() {
            return;
        }
        self.undo.push(changes);
        if self.undo.len() > MAX_UNDO {
            self.undo.remove(0);
        }
    }

    fn undo_kind_change(&mut self) {
        let Some(changes) = self.undo.pop() else {
            return;
        };
        for change in changes {
            if let Some(row) = self.rows.get_mut(change.row) {
                row.kind = change.before;
            }
        }
    }
}
