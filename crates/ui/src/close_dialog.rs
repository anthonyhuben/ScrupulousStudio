use crate::{
    icons::{self, Icon},
    settings_window,
    theme::Palette,
};
use egui::{Atom, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct CloseDialogState {
    pub title: String,
    pub save_as: String,
    pub tags: String,
    pub where_label: String,
    pub where_dir: PathBuf,
    pub request_pick_folder: bool,
}

impl CloseDialogState {
    pub fn new(title: &str, current_path: Option<&std::path::Path>) -> Self {
        let save_as = if title.trim().is_empty() {
            "Untitled Screenplay".to_string()
        } else {
            title.trim().to_string()
        };
        let (where_label, where_dir) = if let Some(p) = current_path {
            let dir = p
                .parent()
                .unwrap_or(std::path::Path::new("."))
                .to_path_buf();
            let label = dir
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("Documents")
                .to_string();
            (label, dir)
        } else {
            let docs = std::env::var_os("HOME")
                .map(|h| PathBuf::from(h).join("Documents"))
                .unwrap_or_else(|| PathBuf::from("Documents"));
            ("Documents".to_string(), docs)
        };
        Self {
            title: save_as.clone(),
            save_as,
            tags: String::new(),
            where_label,
            where_dir,
            request_pick_folder: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseDialogChoice {
    Save,
    Delete,
    Cancel,
}

pub(crate) fn render_close_dialog(
    ctx: &egui::Context,
    state: &mut CloseDialogState,
    palette: Palette,
    accent: Color32,
    control_rects: &mut crate::ControlRects,
) -> Option<CloseDialogChoice> {
    let screen = ctx.content_rect();
    let width = (screen.width() - 32.0).clamp(250.0, 460.0);
    let body_height = (screen.height() - 140.0).max(72.0);
    let modal = egui::Modal::new(egui::Id::unique("close-without-saving"))
        .frame(settings_window::frame(ctx, palette))
        .backdrop_color(Color32::from_black_alpha(85))
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.set_max_width(width);
            settings_window::style(ui, palette, accent);
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let close = settings_window::header(
                ui,
                "Close Document",
                "Close Document Dialog",
                control_rects,
                palette,
            );

            egui::ScrollArea::vertical()
                .id_salt("close-dialog-content")
                .max_height(body_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::symmetric(20, 14))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 4.0;
                            settings_window::heading(
                                ui,
                                &format!("Keep changes to “{}”?", state.title),
                                "Save your changes or delete this document. Deleting it cannot be undone.",
                                palette,
                            );

                            ui.visuals_mut().text_edit_bg_color = Some(palette.lane);
                            settings_window::field(ui, "Save As", palette, |ui| {
                                if ui.add(dialog_text_edit(&mut state.save_as, "save-as")).changed() {
                                    state.title = state.save_as.clone();
                                }
                            });
                            ui.add_space(4.0);
                            settings_window::field(ui, "Tags", palette, |ui| {
                                ui.add(dialog_text_edit(&mut state.tags, "tags"));
                            });
                            ui.add_space(4.0);
                            settings_window::field(ui, "Where", palette, |ui| {
                                let response = location_button(ui, &state.where_label, palette);
                                control_rects.insert("Close Dialog Save Folder".into(), response.rect);
                                if response.clicked() {
                                    state.request_pick_folder = true;
                                }
                            });
                        });
                });

            let choice = action_footer(ui, control_rects, palette, accent);
            choice.or_else(|| close.then_some(CloseDialogChoice::Cancel))
        });

    control_rects.insert("Backdrop".into(), screen);
    modal.inner.or_else(|| {
        (modal.is_top_modal
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)))
        .then_some(CloseDialogChoice::Cancel)
    })
}

fn dialog_text_edit<'a>(value: &'a mut String, id: &'static str) -> egui::TextEdit<'a> {
    egui::TextEdit::singleline(value)
        .id_salt(id)
        .desired_width(f32::INFINITY)
        .min_size(Vec2::new(0.0, 28.0))
        .margin(egui::Margin::symmetric(8, 4))
}

fn location_button(ui: &mut egui::Ui, label: &str, palette: Palette) -> egui::Response {
    let folder = egui::IdSalt::new("close-dialog-folder-icon");
    let chevron = egui::IdSalt::new("close-dialog-folder-chevron");
    let button = egui::Button::new((
        Atom::custom(folder, Vec2::splat(14.0)),
        label,
        Atom::grow(),
        Atom::custom(chevron, Vec2::splat(12.0)),
    ))
    .min_size(Vec2::new(ui.available_width(), 28.0))
    .truncate()
    .atom_ui(ui);

    if let Some(rect) = button.rect(folder) {
        icons::draw(ui.painter(), rect, Icon::Open, palette.ink, palette.chrome);
    }
    if let Some(rect) = button.rect(chevron) {
        icons::draw_symbol(
            ui.painter(),
            rect,
            icons::Symbol::ChevronDown,
            palette.muted,
        );
    }
    button.response.on_hover_text("Choose a save folder")
}

fn action_footer(
    ui: &mut egui::Ui,
    control_rects: &mut crate::ControlRects,
    palette: Palette,
    accent: Color32,
) -> Option<CloseDialogChoice> {
    let (footer, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::hover());
    ui.painter().hline(
        footer.x_range(),
        footer.top(),
        Stroke::new(1.0, palette.line),
    );
    let width = ((footer.width() - 56.0) / 3.0).min(88.0);
    let right = footer.right() - 20.0;
    let delete_ink = if palette.chrome.intensity() < 0.5 {
        Color32::from_rgb(255, 151, 142)
    } else {
        Color32::from_rgb(170, 43, 39)
    };
    let mut choice = None;
    for (left, label, icon, ink, action) in [
        (
            footer.left() + 20.0,
            "Delete",
            Icon::Delete,
            delete_ink,
            CloseDialogChoice::Delete,
        ),
        (
            right - 2.0 * width - 8.0,
            "Cancel",
            Icon::Close,
            palette.ink,
            CloseDialogChoice::Cancel,
        ),
        (
            right - width,
            "Save",
            Icon::Save,
            palette.chrome,
            CloseDialogChoice::Save,
        ),
    ] {
        let rect = Rect::from_min_size(
            Pos2::new(left, footer.center().y - 14.0),
            Vec2::new(width, 28.0),
        );
        let response = ui.interact(rect, ui.scope_id().with(label), Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        control_rects.insert(label.into(), rect);
        let background = if action == CloseDialogChoice::Save {
            accent
        } else {
            palette.lane
        };
        let hover_amount = if response.is_pointer_button_down_on() {
            0.16
        } else if response.hovered() {
            0.08
        } else {
            0.0
        };
        let background = background.lerp_to_gamma(ink, hover_amount);
        let border = if response.has_focus() {
            palette.ink
        } else if action == CloseDialogChoice::Save {
            accent
        } else {
            palette.line
        };

        ui.painter().rect_filled(rect, 0, background);
        ui.painter()
            .rect_stroke(rect, 0, Stroke::new(1.0, border), StrokeKind::Inside);
        draw_action_label(ui.painter(), rect, icon, label, ink, background);
        if response.clicked() {
            choice = Some(action);
        }
    }
    choice
}

fn draw_action_label(
    painter: &egui::Painter,
    rect: Rect,
    icon: Icon,
    label: &str,
    ink: Color32,
    background: Color32,
) {
    let icon_size = 14.0;
    let gap = 5.0;
    let galley = painter.layout_no_wrap(label.to_owned(), FontId::proportional(11.0), ink);
    let left = rect.center().x - (icon_size + gap + galley.size().x) * 0.5;
    let icon_rect = Rect::from_center_size(
        Pos2::new(left + icon_size * 0.5, rect.center().y),
        Vec2::splat(icon_size),
    );
    let label_pos = Pos2::new(
        left + icon_size + gap,
        rect.center().y - galley.size().y * 0.5,
    );
    icons::draw(painter, icon_rect, icon, ink, background);
    painter.galley(label_pos, galley, ink);
}
