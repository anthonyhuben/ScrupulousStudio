//! A paper-first title-page editor, matching the supplied title-page reference.
use crate::{
    chrome,
    icons::{self, FormattingIcon, Icon},
    *,
};
use egui::{Align, Align2, Pos2, Rect, Sense, Stroke, StrokeKind};
use scrupulous_studio_doc::{TitleAlignment, TitleField, TitleImage, TitleImageAlignment};
use std::hash::{Hash, Hasher};

fn button(
    ui: &mut egui::Ui,
    rect: Rect,
    label: &str,
    active: bool,
    p: theme::Palette,
) -> egui::Response {
    let response = ui.interact(
        rect,
        egui::Id::unique(("title-control", label)),
        Sense::click(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let dark = p.chrome.r() < 128;
    let engaged = active || response.hovered() || response.is_pointer_button_down_on();
    let fill = if active {
        if dark {
            Color32::from_white_alpha(28)
        } else {
            Color32::from_black_alpha(12)
        }
    } else if response.is_pointer_button_down_on() {
        if dark {
            Color32::from_white_alpha(28)
        } else {
            Color32::from_black_alpha(16)
        }
    } else if response.hovered() {
        if dark {
            Color32::from_white_alpha(18)
        } else {
            Color32::from_black_alpha(9)
        }
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect.shrink(0.5), 5.0, fill);
    if engaged {
        let line = if dark {
            Color32::from_gray(104)
        } else {
            Color32::from_gray(174)
        };
        ui.painter().rect_stroke(
            rect.shrink(0.5),
            5.0,
            Stroke::new(0.8, line),
            StrokeKind::Inside,
        );
    }
    response
}
fn alignment_hover_progress(ui: &egui::Ui, response: &egui::Response) -> f32 {
    const PREPARE: f32 = 0.20;
    const MOVE: f32 = 1.20;
    let now = ui.input(|i| i.time);
    let animations_enabled = ui.style().animation_time > 0.0 && response.enabled();
    let started = ui.ctx().data_mut(|data| {
        let (was_hovered, started) = data
            .get_temp_mut_or_default::<(bool, Option<f64>)>(response.id.with("alignment-preview"));
        if animations_enabled && response.hovered() && !*was_hovered && started.is_none() {
            *started = Some(now);
        }
        *was_hovered = response.hovered();
        if !animations_enabled
            || started.is_some_and(|start| now - start >= f64::from(PREPARE + MOVE))
        {
            *started = None;
        }
        *started
    });
    let Some(started) = started else {
        return 1.0;
    };
    ui.ctx().request_repaint();
    let elapsed = (now - started).max(0.0) as f32;
    if elapsed < PREPARE {
        // Briefly set up the opposite alignment without jumping from the idle icon.
        1.0 - egui::emath::ease_in_ease_out(elapsed / PREPARE)
    } else {
        ((elapsed - PREPARE) / MOVE).clamp(0.0, 1.0)
    }
}

impl ScriptApp {
    pub(crate) fn title_toolbar(&mut self, ui: &mut egui::Ui) {
        let p = self.palette();
        let icon_tint = self.toolbar_icon_tint(p, true);
        let (bar, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::hover());
        let ratio = (bar.width() / 794.0).min(1.0);
        for (label, icon, x) in [
            ("Print", Icon::Print, 0.023),
            ("Insert Image", Icon::Image, 0.101),
            ("Open Peeps", Icon::ElementCharacter, 0.145),
        ] {
            let rect = Rect::from_center_size(
                Pos2::new(bar.left() + bar.width() * x, bar.center().y),
                Vec2::splat(34.0 * ratio),
            );
            let response = button(ui, rect, label, false, p).on_hover_text(label);
            let icon_rect = Rect::from_center_size(
                rect.center(),
                Vec2::splat(chrome::TITLE_TOOLBAR_ICON_SIZE * ratio),
            );
            if icon == Icon::Print {
                icons::draw_print(
                    ui.painter(),
                    icon_rect,
                    icon_tint,
                    p.chrome,
                    chrome::print_hover_progress(ui, &response),
                );
            } else {
                icons::draw(ui.painter(), icon_rect, icon, icon_tint, p.chrome);
            }
            self.control_rects.insert(label.into(), rect);
            if response.clicked() {
                match label {
                    "Print" => self.file_action = Some(FileAction::PrintTitlePage),
                    "Insert Image" => self.file_action = Some(FileAction::InsertTitleImage),
                    _ => {
                        self.open_peeps_picker = true;
                        self.open_peeps_selection = None;
                    }
                }
            }
            if label == "Insert Image" {
                response.context_menu(|ui| {
                    let mut title = self.session.document.title_page.clone();
                    let mut changed = false;
                    if let Some(image) = title.image.as_mut() {
                        ui.label("Image size");
                        changed |= ui
                            .add(egui::Slider::new(&mut image.scale_percent, 25..=200).suffix("%"))
                            .changed();
                        ui.label("Position");
                        ui.horizontal(|ui| {
                            for (label, alignment) in [
                                ("Left", TitleImageAlignment::Left),
                                ("Center", TitleImageAlignment::Center),
                                ("Right", TitleImageAlignment::Right),
                            ] {
                                changed |= ui
                                    .selectable_value(&mut image.alignment, alignment, label)
                                    .changed();
                            }
                        });
                        ui.separator();
                    }
                    if ui
                        .add_enabled(title.image.is_some(), egui::Button::new("Remove image"))
                        .clicked()
                    {
                        title.image = None;
                        changed = true;
                        ui.close();
                    }
                    if changed {
                        self.command(Command::SetTitle {
                            title,
                            include: true,
                        });
                    }
                });
                response.on_hover_text("Insert or edit title image · right-click for options");
            }
        }
        let mut title = self.session.document.title_page.clone();
        let field = self.title_field;
        let mut format = title.format(field);
        let mut edited = false;
        let width = 38.0 * ratio;
        let formatting_start = bar.left() + bar.width() * 0.412 - width * 2.5;
        for (i, label, icon, active) in [
            (0, "Bold", FormattingIcon::Bold, format.style.bold),
            (1, "Italic", FormattingIcon::Italic, format.style.italic),
            (
                2,
                "Underline",
                FormattingIcon::Underline,
                format.style.underline,
            ),
            (3, "Uppercase", FormattingIcon::Uppercase, format.uppercase),
            (
                4,
                "Strikethrough",
                FormattingIcon::Strikethrough,
                format.strikethrough,
            ),
        ] {
            let rect = Rect::from_min_size(
                Pos2::new(formatting_start + i as f32 * width, bar.center().y - 14.0),
                Vec2::new(width, 28.0),
            );
            let response = button(ui, rect, label, active, p);
            chrome::draw_formatting_icon(
                ui,
                &response,
                Rect::from_center_size(
                    rect.center(),
                    Vec2::splat(chrome::TITLE_TOOLBAR_FORMAT_ICON_SIZE * ratio),
                ),
                icon,
                icon_tint,
                active,
            );
            let shortcut = match i {
                0 => Some(egui::Key::B),
                1 => Some(egui::Key::I),
                2 => Some(egui::Key::U),
                _ => None,
            };
            if response.clicked()
                || shortcut.is_some_and(|key| {
                    ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, key))
                })
            {
                let field_id = egui::Id::unique(("title-field", field));
                let sel = egui::text_edit::TextEditState::load(ui.ctx(), field_id)
                    .and_then(|s| s.cursor.char_range())
                    .map(|r| {
                        (
                            r.primary.index.0.min(r.secondary.index.0),
                            r.primary.index.0.max(r.secondary.index.0),
                        )
                    })
                    .filter(|(a, b)| a < b);
                if let Some((a, b)) = sel {
                    let (new_text, new_a, new_b) = match i {
                        0 => writing::toggle_inline_marker(title.text(field), a, b, "**"),
                        1 => writing::toggle_inline_marker(title.text(field), a, b, "*"),
                        2 => writing::toggle_inline_marker(title.text(field), a, b, "_"),
                        3 => writing::toggle_selection_case(title.text(field), a, b),
                        _ => writing::toggle_inline_marker(title.text(field), a, b, "~~"),
                    };
                    *title.text_mut(field) = new_text;
                    if let Some(mut state) =
                        egui::text_edit::TextEditState::load(ui.ctx(), field_id)
                    {
                        state
                            .cursor
                            .set_char_range(Some(egui::text::CCursorRange::two(
                                egui::text::CCursor::new(new_a),
                                egui::text::CCursor::new(new_b),
                            )));
                        state.store(ui.ctx(), field_id);
                    }
                    edited = true;
                } else {
                    match i {
                        0 => format.style.bold = !format.style.bold,
                        1 => format.style.italic = !format.style.italic,
                        2 => format.style.underline = !format.style.underline,
                        3 => {
                            format.uppercase = !format.uppercase;
                            if format.uppercase {
                                *title.text_mut(field) = title.text(field).to_uppercase();
                            }
                        }
                        _ => format.strikethrough = !format.strikethrough,
                    }
                    edited = true;
                }
            }
            self.control_rects.insert(label.into(), rect);
            response.on_hover_text(format!("{label} · {}", field.name().replace('_', " ")));
        }
        let alignment_start = bar.left() + bar.width() * 0.637 - width * 2.0;
        for (i, label, alignment, icon) in [
            (0, "Align Left", TitleAlignment::Left, Icon::AlignLeft),
            (1, "Align Center", TitleAlignment::Center, Icon::AlignCenter),
            (2, "Align Right", TitleAlignment::Right, Icon::AlignRight),
            (3, "Justify", TitleAlignment::Justify, Icon::AlignJustify),
        ] {
            let rect = Rect::from_min_size(
                Pos2::new(alignment_start + i as f32 * width, bar.center().y - 14.0),
                Vec2::new(width, 28.0),
            );
            let response = button(ui, rect, label, format.alignment == alignment, p);
            icons::draw_alignment(
                ui.painter(),
                Rect::from_center_size(
                    rect.center(),
                    Vec2::splat(chrome::TITLE_TOOLBAR_FORMAT_ICON_SIZE * ratio),
                ),
                icon_tint,
                icon,
                alignment_hover_progress(ui, &response),
            );
            if response.clicked() {
                format.alignment = alignment;
                edited = true;
            }
            self.control_rects.insert(label.into(), rect);
            response.on_hover_text(label);
        }
        let rect = Rect::from_center_size(
            Pos2::new(bar.right() - 26.0 * ratio, bar.center().y),
            Vec2::splat(34.0 * ratio),
        );
        let response = button(ui, rect, "Close Title Page", false, p);
        icons::draw(
            ui.painter(),
            Rect::from_center_size(
                rect.center(),
                Vec2::splat(chrome::TITLE_TOOLBAR_FORMAT_ICON_SIZE * ratio),
            ),
            Icon::CloseCircle,
            icon_tint,
            p.chrome,
        );
        self.control_rects.insert("Close Title Page".into(), rect);
        if response.clicked() {
            self.view = self.title_return_view;
        }
        response.on_hover_text("Close Title Page · Esc");
        let divider = if p.chrome.r() < 128 {
            Color32::from_gray(75)
        } else {
            Color32::from_gray(190)
        };
        let alignment_divider = (formatting_start + 5.0 * width + alignment_start) * 0.5;
        for x in [
            bar.left() + bar.width() * 0.20,
            alignment_divider,
            bar.left() + bar.width() * 0.80,
        ] {
            ui.painter().line_segment(
                [
                    Pos2::new(x, bar.top() + 7.0),
                    Pos2::new(x, bar.bottom() - 7.0),
                ],
                Stroke::new(0.8, divider),
            );
        }
        if edited {
            title.set_format(field, format);
            self.command(Command::SetTitle {
                title,
                include: true,
            });
            ui.ctx().memory_mut(|memory| {
                memory.request_focus(egui::Id::unique(("title-field", field)))
            });
        }
        ui.painter()
            .hline(bar.x_range(), bar.bottom() - 0.5, Stroke::new(0.6, p.line));
        if self.open_peeps_picker {
            self.open_peeps_picker_window(ui.ctx());
        }
    }

    fn open_peeps_picker_window(&mut self, ctx: &egui::Context) {
        const CARD_WIDTH: f32 = 126.0;
        const CARD_HEIGHT: f32 = 138.0;
        const WINDOW_CHROME_HEIGHT: f32 = 190.0;
        let content_rect = ctx.content_rect();
        let max_window_size = Vec2::new(
            (content_rect.width() - 24.0).max(1.0),
            (content_rect.height() - 24.0).max(1.0),
        );
        let gallery_max_height = (max_window_size.y - WINDOW_CHROME_HEIGHT).max(1.0);
        let mut open = self.open_peeps_picker;
        let mut insert_index = None;
        egui::Window::new("Open Peeps")
            .open(&mut open)
            .resizable(true)
            .collapsible(false)
            .max_size(max_window_size)
            .constrain_to(content_rect)
            .default_width(790.0)
            .default_height(640.0)
            .show(ctx, |ui| {
                ui.label("Select a hand-drawn illustration to add to the title page.");
                ui.horizontal(|ui| {
                    ui.label("Filter");
                    ui.add_sized(
                        [220.0, 24.0],
                        egui::TextEdit::singleline(&mut self.open_peeps_search)
                            .hint_text("Try sitting, glasses, or peep-92"),
                    );
                    ui.selectable_value(&mut self.open_peeps_kind, 0, "All");
                    ui.selectable_value(&mut self.open_peeps_kind, 1, "People");
                    ui.selectable_value(&mut self.open_peeps_kind, 2, "Parts");
                });

                let query = self.open_peeps_search.trim().to_lowercase();
                let visible: Vec<usize> = open_peeps::ASSETS
                    .iter()
                    .enumerate()
                    .filter(|(_, asset)| match self.open_peeps_kind {
                        1 => asset.kind == open_peeps::OpenPeepKind::People,
                        2 => asset.kind == open_peeps::OpenPeepKind::Parts,
                        _ => true,
                    })
                    .filter(|(_, asset)| query.is_empty() || asset.search.contains(&query))
                    .map(|(index, _)| index)
                    .collect();
                ui.label(format!("{} illustrations", visible.len()));

                let columns = ((ui.available_width() / CARD_WIDTH).floor() as usize).clamp(1, 8);
                let rows = visible.len().div_ceil(columns);
                egui::ScrollArea::vertical()
                    .id_salt("open-peeps-gallery")
                    .max_height(gallery_max_height)
                    .auto_shrink([false, false])
                    .show_rows(ui, CARD_HEIGHT, rows, |ui, visible_rows| {
                        for row in visible_rows {
                            ui.horizontal(|ui| {
                                for visible_index in
                                    row * columns..((row + 1) * columns).min(visible.len())
                                {
                                    let index = visible[visible_index];
                                    let asset = &open_peeps::ASSETS[index];
                                    let selected = self.open_peeps_selection == Some(index);
                                    let response = ui.allocate_response(
                                        Vec2::new(CARD_WIDTH - 6.0, CARD_HEIGHT - 8.0),
                                        Sense::click(),
                                    );
                                    response.widget_info(|| {
                                        egui::WidgetInfo::labeled(
                                            egui::Role::Button,
                                            true,
                                            format!("{} · {}", asset.name, asset.category),
                                        )
                                    });
                                    let visuals = ui.visuals();
                                    let fill = if selected {
                                        visuals.selection.bg_fill
                                    } else if response.hovered() {
                                        visuals.widgets.hovered.bg_fill
                                    } else {
                                        visuals.widgets.inactive.bg_fill
                                    };
                                    let stroke = if selected {
                                        visuals.selection.stroke
                                    } else {
                                        visuals.widgets.noninteractive.bg_stroke
                                    };
                                    ui.painter().rect_filled(response.rect, 5.0, fill);
                                    ui.painter().rect_stroke(
                                        response.rect,
                                        5.0,
                                        stroke,
                                        StrokeKind::Inside,
                                    );

                                    if let Some(texture) =
                                        self.open_peeps_preview_texture(ctx, index)
                                    {
                                        let available =
                                            Vec2::new(response.rect.width() - 12.0, 86.0);
                                        let image_size = texture.resolution_vec2();
                                        let scale = (available.x / image_size.x)
                                            .min(available.y / image_size.y);
                                        let image_size = image_size * scale;
                                        let image_rect = Rect::from_center_size(
                                            Pos2::new(
                                                response.rect.center().x,
                                                response.rect.top() + 47.0,
                                            ),
                                            image_size,
                                        );
                                        ui.painter().image(
                                            texture.id(),
                                            image_rect,
                                            Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                                            Color32::WHITE,
                                        );
                                    } else {
                                        ui.painter().text(
                                            Pos2::new(
                                                response.rect.center().x,
                                                response.rect.top() + 47.0,
                                            ),
                                            Align2::CENTER_CENTER,
                                            "Preview unavailable",
                                            egui::FontId::proportional(10.0),
                                            visuals.weak_text_color(),
                                        );
                                    }
                                    let clipped_painter =
                                        ui.painter().with_clip_rect(response.rect.shrink(4.0));
                                    clipped_painter.text(
                                        Pos2::new(
                                            response.rect.center().x,
                                            response.rect.top() + 94.0,
                                        ),
                                        Align2::CENTER_TOP,
                                        asset.name,
                                        egui::FontId::proportional(11.0),
                                        visuals.text_color(),
                                    );
                                    clipped_painter.text(
                                        Pos2::new(
                                            response.rect.center().x,
                                            response.rect.top() + 111.0,
                                        ),
                                        Align2::CENTER_TOP,
                                        asset.category,
                                        egui::FontId::proportional(9.0),
                                        visuals.weak_text_color(),
                                    );
                                    let clicked = response.clicked();
                                    response.on_hover_text(format!(
                                        "{}\n{}",
                                        asset.name, asset.category
                                    ));
                                    if clicked {
                                        self.open_peeps_selection = Some(index);
                                    }
                                }
                            });
                        }
                    });

                if visible.is_empty() {
                    ui.label("No illustrations match that filter.");
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if let Some(index) = self.open_peeps_selection {
                        if let Some(asset) = open_peeps::ASSETS.get(index) {
                            ui.label(format!("Selected: {} · {}", asset.name, asset.category));
                        }
                    } else {
                        ui.label("Select an illustration, then insert it into the title page.");
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let insert = ui.add_enabled(
                            self.open_peeps_selection.is_some(),
                            egui::Button::new("Insert into title page"),
                        );
                        if insert.clicked() {
                            insert_index = self.open_peeps_selection;
                        }
                    });
                });
            });

        if let Some(index) = insert_index
            && let Some(asset) = open_peeps::ASSETS.get(index)
        {
            match self.insert_title_svg(asset.svg.to_owned()) {
                Ok(()) => {
                    self.status = format!("Inserted Open Peeps: {}", asset.name);
                    open = false;
                }
                Err(error) => self.error = Some(error),
            }
        }
        self.open_peeps_picker = open;
    }

    fn open_peeps_preview_texture(
        &mut self,
        ctx: &egui::Context,
        index: usize,
    ) -> Option<egui::TextureHandle> {
        if let Some(texture) = self.open_peeps_preview_cache.get(&index) {
            return Some(texture.clone());
        }
        let asset = open_peeps::ASSETS.get(index)?;
        let png = scrupulous_switcher::svg::render_svg_to_png(asset.svg.as_bytes(), 112).ok()?;
        let decoded = image::load_from_memory(&png).ok()?.into_rgba8();
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [decoded.width() as usize, decoded.height() as usize],
            decoded.as_raw(),
        );
        let texture = ctx.load_texture(
            format!("open-peeps-preview-{index}"),
            image,
            egui::TextureOptions::LINEAR,
        );
        self.open_peeps_preview_cache.insert(index, texture.clone());
        Some(texture)
    }
    pub(crate) fn title_page(&mut self, ui: &mut egui::Ui) {
        let p = self.palette();
        ui.visuals_mut().weak_text_color = Some(p.paper_muted);
        ui.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
        ui.style_mut().spacing.scroll.bar_width = 8.0;
        ui.visuals_mut().widgets.inactive.bg_fill = if self.dark {
            Color32::from_gray(128)
        } else {
            Color32::from_gray(194)
        };
        ui.visuals_mut().widgets.hovered.bg_fill = if self.dark {
            Color32::from_gray(151)
        } else {
            Color32::from_gray(174)
        };
        ui.visuals_mut().widgets.active.bg_fill = if self.dark {
            Color32::from_gray(170)
        } else {
            Color32::from_gray(154)
        };
        let scale = (self.title_zoom * 1.25).clamp(0.625, 1.875);
        let (w, h) = self.session.document.paper.size();
        let mut title = self.session.document.title_page.clone();
        if let Some(image) = &title.image {
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            image.png.hash(&mut hash);
            image.svg.hash(&mut hash);
            let hash = hash.finish();
            if self
                .title_image_cache
                .as_ref()
                .is_none_or(|(cached, _)| *cached != hash)
            {
                match open_peeps::title_image_png(image, 2048).and_then(|png| decode_image(&png)) {
                    Ok(pixels) => {
                        self.title_image_cache = Some((
                            hash,
                            ui.ctx().load_texture(
                                "title-page-image",
                                pixels,
                                egui::TextureOptions::LINEAR,
                            ),
                        ))
                    }
                    Err(error) => {
                        self.title_image_cache = None;
                        self.error = Some(error);
                    }
                }
            }
        } else {
            self.title_image_cache = None;
        }
        egui::ScrollArea::both()
            .id_salt("title-page-paper")
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.visuals_mut().text_cursor.stroke = Stroke::new(1.5, p.caret_ink());
                ui.visuals_mut().selection.bg_fill = p.paper_selection();
                ui.visuals_mut().selection.stroke = Stroke::new(1.0, p.paper_ink);
                let width = (w * scale).max(ui.available_width());
                let height = (h * scale).max(ui.available_height());
                let (paper, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
                let page_left = paper.left() + (width - w * scale) * 0.5;
                let page_rect = Rect::from_min_size(
                    Pos2::new(page_left, paper.top()),
                    Vec2::new(w * scale, h * scale),
                );
                ui.painter().rect_filled(paper, 0, p.canvas);
                ui.painter().rect_filled(
                    page_rect.translate(Vec2::new(0.0, 4.0)).expand(4.0),
                    1,
                    Color32::from_rgba_unmultiplied(0, 0, 0, if self.dark { 45 } else { 10 }),
                );
                ui.painter().rect_filled(
                    page_rect.translate(Vec2::new(0.0, 2.0)).expand(2.0),
                    1,
                    Color32::from_rgba_unmultiplied(0, 0, 0, if self.dark { 65 } else { 18 }),
                );
                ui.painter().rect_filled(
                    page_rect.translate(Vec2::new(0.0, 1.0)).expand(0.5),
                    0,
                    Color32::from_rgba_unmultiplied(0, 0, 0, if self.dark { 85 } else { 26 }),
                );
                ui.painter().rect_filled(page_rect, 0, p.paper);
                ui.painter().rect_stroke(
                    page_rect,
                    0,
                    Stroke::new(1.0, p.line),
                    egui::StrokeKind::Inside,
                );
                if let (Some(image), Some((_, texture))) =
                    (title.image.as_ref(), &self.title_image_cache)
                {
                    let image_size = texture.resolution_vec2();
                    let (x, y, image_width, image_height) =
                        image.layout((w, h), (image_size.x, image_size.y));
                    let rect = Rect::from_min_size(
                        Pos2::new(page_left + x * scale, paper.top() + y * scale),
                        Vec2::new(image_width * scale, image_height * scale),
                    );
                    ui.painter().image(
                        texture.id(),
                        rect,
                        Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                for field in TitleField::ALL {
                    let format = title.format(field);
                    let font =
                        document_display_font(&self.session.document, 12.0 * scale, &format.style);
                    let rect = Rect::from_min_size(
                        Pos2::new(
                            page_left + 72.0 * scale,
                            paper.top() + (h * field.position() - 10.0) * scale,
                        ),
                        Vec2::new((w - 144.0) * scale, 14.0 * scale),
                    );
                    let mut value = title.text(field).to_owned();
                    if field == TitleField::Title
                        && (value == "Untitled Screenplay" || value == "Untitled Novel")
                    {
                        value.clear();
                    }
                    let align = match format.alignment {
                        TitleAlignment::Left | TitleAlignment::Justify => Align::Min,
                        TitleAlignment::Center => Align::Center,
                        TitleAlignment::Right => Align::Max,
                    };
                    let mut layouter =
                        |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap_width: f32| {
                            let mut job = egui::text::LayoutJob::single_section(
                                text.as_str().to_owned(),
                                egui::TextFormat {
                                    font_id: font.clone(),
                                    color: p.paper_ink,
                                    underline: if format.style.underline {
                                        Stroke::new(0.7 * scale, p.paper_ink)
                                    } else {
                                        Stroke::NONE
                                    },
                                    strikethrough: if format.strikethrough {
                                        Stroke::new(0.7 * scale, p.paper_ink)
                                    } else {
                                        Stroke::NONE
                                    },
                                    ..Default::default()
                                },
                            );
                            job.wrap.max_width = wrap_width;
                            job.halign = align;
                            job.justify = format.alignment == TitleAlignment::Justify;
                            ui.fonts_mut(|fonts| fonts.layout_job(job))
                        };
                    let mut hint = RichText::new(field.placeholder())
                        .font(font.clone())
                        .color(p.paper_muted);
                    if format.style.underline {
                        hint = hint.underline();
                    }
                    if format.strikethrough {
                        hint = hint.strikethrough();
                    }
                    let edit_id = egui::Id::unique(("title-field", field));
                    let response = ui.put(
                        rect,
                        egui::TextEdit::multiline(&mut value)
                            .id(edit_id)
                            .font(font.clone())
                            .text_color(p.paper_ink)
                            .hint_text(hint)
                            .frame(Frame::NONE)
                            .margin(0)
                            .desired_rows(1)
                            .char_limit(8192)
                            .align(egui::Align2([align, egui::Align::TOP]))
                            .layouter(&mut layouter),
                    );
                    self.control_rects
                        .insert(format!("Title {}", field.name()), response.rect);
                    if response.has_focus() || response.clicked() {
                        self.title_field = field;
                    }
                    if response.changed() {
                        let current_cursor =
                            egui::text_edit::TextEditState::load(ui.ctx(), edit_id)
                                .and_then(|state| state.cursor.char_range())
                                .map(|range| range.primary.index.0)
                                .unwrap_or_else(|| value.chars().count());
                        let (formatted, formatted_cursor) =
                            writing::format_completion_text_with_preferences_at_cursor(
                                Element::Action,
                                &value,
                                &self.session.document.writer_preferences,
                                current_cursor,
                            );
                        value = formatted;
                        if format.uppercase {
                            value = value.to_uppercase();
                        }
                        if formatted_cursor != current_cursor
                            && let Some(mut state) =
                                egui::text_edit::TextEditState::load(ui.ctx(), edit_id)
                        {
                            state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::one(
                                    egui::text::CCursor::new(formatted_cursor),
                                )));
                            state.store(ui.ctx(), edit_id);
                        }
                        *title.text_mut(field) = value;
                    }
                }
                ui.painter().hline(
                    paper.x_range(),
                    paper.bottom() - 0.5,
                    Stroke::new(0.6, p.line),
                );
            });
        if title != self.session.document.title_page {
            self.command(Command::SetTitle {
                title,
                include: true,
            });
        }
    }
    pub(crate) fn title_status_bar(&mut self, ui: &mut egui::Ui) {
        let p = self.palette();
        let icon_tint = self.toolbar_icon_tint(p, true);
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
        let sprint = self.sprint_timing(ui.input(|i| i.time));
        let sprint_width = sprint.map_or(0.0, |timing| {
            let available =
                Rect::from_min_max(r.min + Vec2::new(116.0, 0.0), r.max - Vec2::new(386.0, 0.0));
            self.paint_sprint_status(ui, available, p, timing)
        });
        ui.painter().line_segment(
            [Pos2::new(r.left(), r.top()), Pos2::new(r.right(), r.top())],
            Stroke::new(1.0, p.line),
        );
        ui.painter().text(
            r.min + Vec2::new(28.0, 12.0),
            Align2::LEFT_CENTER,
            "1 of 1",
            FontId::proportional(9.5),
            p.muted,
        );
        if let Some(error) = &self.error {
            let error_rect = if sprint_width > 0.0 {
                let left = r.min + Vec2::new(84.0, 0.0);
                let right = (r.right() - 422.0 - sprint_width).max(left.x);
                Rect::from_min_max(left, Pos2::new(right, r.bottom()))
            } else {
                r
            };
            ui.painter().with_clip_rect(error_rect).text(
                error_rect.center(),
                Align2::CENTER_CENTER,
                error,
                FontId::proportional(10.0),
                Color32::from_rgb(191, 77, 66),
            );
        }
        for (offset, label, icon) in [
            (418.0 + sprint_width, "Soundscapes", Icon::Soundscapes),
            (386.0, "Sprint Timer", Icon::Timer),
        ] {
            let rect = Rect::from_min_size(
                Pos2::new(r.right() - offset, r.top()),
                Vec2::new(26.0, 22.0),
            );
            let active = match icon {
                Icon::Soundscapes => self.soundscapes.enabled || self.soundscapes_open,
                Icon::Timer => sprint.is_some(),
                _ => false,
            };
            let tint = if active { p.accent } else { icon_tint };
            if active {
                ui.painter()
                    .rect_filled(rect.shrink(2.0), 4, p.accent.gamma_multiply(0.16));
            }
            let response = chrome::control_with_icon_tint(ui, rect, label, icon, p, tint, false);
            self.control_rects.insert(label.into(), rect);
            if response.clicked() {
                if label == "Soundscapes" {
                    self.soundscapes_open = !self.soundscapes_open;
                } else {
                    self.sprint_open = !self.sprint_open;
                }
            }
            if label == "Soundscapes" {
                let hover = if self.soundscapes.enabled {
                    format!(
                        "Soundscapes: On (Vol {}%)\nClick to open Soundscapes",
                        (self.soundscapes.master_volume * 100.0).round() as i32
                    )
                } else {
                    "Soundscapes: Muted\nClick to open Soundscapes".to_string()
                };
                response.on_hover_text(hover);
            } else if let Some(timing) = sprint {
                let words = self
                    .session
                    .document
                    .word_count()
                    .saturating_sub(self.sprint_start_words);
                response.on_hover_text(timing.status_text(words));
            } else {
                response.on_hover_text(label);
            }
        }
        self.appearance_status_button(
            ui,
            Rect::from_min_size(Pos2::new(r.right() - 354.0, r.top()), Vec2::new(26.0, 22.0)),
        );
        self.theme_picker_button(
            ui,
            Rect::from_min_size(
                Pos2::new(r.right() - 322.0, r.top() + 1.0),
                Vec2::new(174.0, 22.0),
            ),
        );
        let slider = Rect::from_min_size(
            Pos2::new(r.right() - 143.0, r.top() + 3.0),
            Vec2::new(96.0, 16.0),
        );
        chrome::native_slider(
            ui,
            slider,
            &mut self.title_zoom,
            [0.5, 1.5],
            "Title page zoom",
            p,
        );
        ui.painter().text(
            Pos2::new(r.right() - 15.0, r.center().y),
            Align2::RIGHT_CENTER,
            format!("{}%", (self.title_zoom * 100.0).round() as u32),
            FontId::proportional(9.5),
            p.muted,
        );
    }
    pub fn insert_title_image(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            if bytes.len() > 1024 * 1024 {
                return Err("Choose a PNG image up to 1 MiB".into());
            }
            decode_image(&bytes)?;
            self.set_title_image(TitleImage::from_png(bytes))
        } else {
            let svg = String::from_utf8(bytes)
                .map_err(|_| "Choose a PNG or SVG title-page image".to_owned())?;
            self.insert_title_svg(svg)
        }
    }

    pub fn insert_title_svg(&mut self, svg: String) -> Result<(), String> {
        if svg.len() > 8 * 1024 * 1024 {
            return Err("Choose an SVG image up to 8 MiB".into());
        }
        scrupulous_switcher::svg::render_svg_to_png(svg.as_bytes(), 256)
            .map_err(|error| error.to_string())?;
        self.set_title_image(TitleImage::from_svg(svg))
    }

    fn set_title_image(&mut self, image: TitleImage) -> Result<(), String> {
        let mut title = self.session.document.title_page.clone();
        title.image = Some(image);
        self.session
            .execute(Command::SetTitle {
                title,
                include: true,
            })
            .map_err(|e| e.to_string())?;
        Ok(())
    }
}
fn decode_image(bytes: &[u8]) -> Result<egui::ColorImage, String> {
    let mut reader =
        image::ImageReader::with_format(std::io::Cursor::new(bytes), image::ImageFormat::Png);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let rgba = reader
        .decode()
        .map_err(|e| format!("Unable to read title image: {e}"))?
        .into_rgba8();
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [rgba.width() as usize, rgba.height() as usize],
        rgba.as_raw(),
    ))
}
