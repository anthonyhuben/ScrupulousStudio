use crate::{
    CustomTheme, DocumentTheme, ScriptApp, ThemeGroup, ThemeMode, ToolbarIconColor, UiColorSource,
    document_display_font, theme::Palette,
};
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};

impl ScriptApp {
    pub(crate) fn theme_picker_button(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let palette = self.palette();
        let document_palette = self.document_palette();
        let response = ui.interact(
            rect,
            egui::Id::unique("theme-picker-button"),
            Sense::click(),
        );
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Themes"));
        self.control_rects.insert("Themes".into(), rect);
        if response.hovered() || self.themes_open {
            ui.painter().rect_filled(rect, 0, palette.line);
        }
        let swatch = Rect::from_min_size(rect.min + Vec2::new(7.0, 4.0), Vec2::new(12.0, 14.0));
        ui.painter().rect_filled(swatch, 1, document_palette.paper);
        ui.painter().line_segment(
            [
                swatch.left_top() + Vec2::new(3.0, 5.0),
                swatch.right_top() + Vec2::new(-3.0, 5.0),
            ],
            Stroke::new(1.0, document_palette.paper_ink),
        );
        let label = format!("Themes · {}", self.document_theme.label());
        ui.painter().text(
            rect.left_center() + Vec2::new(25.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(10.0),
            palette.ink,
        );
        if response.clicked() {
            self.themes_open = !self.themes_open;
        }
        response.on_hover_text("Choose app and page colors");
    }

    pub(crate) fn themes_window(&mut self, ctx: &egui::Context) {
        if !self.themes_open {
            return;
        }
        // Escape first dismisses an open color picker or menu, then the window.
        let open =
            !ctx.input(|i| i.key_pressed(egui::Key::Escape)) || egui::Popup::is_any_open(ctx);
        let mut done = false;
        let screen = ctx.content_rect();
        let mode = self.theme_mode;
        let rows: usize = ThemeGroup::ALL
            .into_iter()
            .map(|group| {
                DocumentTheme::ALL
                    .into_iter()
                    .filter(|theme| theme.group() == group && theme.matches_appearance(mode))
                    .count()
                    .div_ceil(4)
            })
            .sum();
        let sections = ThemeGroup::ALL
            .into_iter()
            .filter(|group| {
                DocumentTheme::ALL
                    .into_iter()
                    .any(|theme| theme.group() == *group && theme.matches_appearance(mode))
            })
            .count();
        let height = rows as f32 * 110.0 + sections as f32 * 24.0 + 360.0;
        let jump_id = egui::Id::unique("document-theme-jump");
        let ui_palette = self.palette();
        let window = egui::Window::new("Themes")
            .id(egui::Id::unique("document-themes"))
            .title_bar(false)
            .default_pos(Pos2::new((screen.right() - 640.0).max(12.0), 65.0))
            .resizable(false)
            .collapsible(false)
            .fixed_size(Vec2::new(
                608.0,
                (screen.height() - 105.0).min(height).max(400.0),
            ))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Themes").size(18.0).strong());
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("App appearance");
                    for mode in ThemeMode::ALL {
                        let r = ui.selectable_label(self.theme_mode == mode, mode.label());
                        self.control_rects
                            .insert(format!("Appearance {}", mode.label()), r.rect);
                        if r.clicked() {
                            self.set_theme_mode(ctx, mode);
                        }
                    }
                });
                self.ui_color_picker(ctx, ui);
                let mut icon_color = self.toolbar_icon_color;
                ui.horizontal_wrapped(|ui| {
                    ui.label("Toolbar icons");
                    for (label, setting) in [
                        ("App UI", ToolbarIconColor::App),
                        ("Page theme", ToolbarIconColor::Page),
                        ("Custom", ToolbarIconColor::Custom([0, 0, 0])),
                    ] {
                        let selected = match (icon_color, setting) {
                            (ToolbarIconColor::Custom(_), ToolbarIconColor::Custom(_)) => true,
                            (current, option) => current == option,
                        };
                        let r = ui.selectable_label(selected, label);
                        self.control_rects
                            .insert(format!("Toolbar icon color {label}"), r.rect);
                        let r = if label == "App UI" {
                            r.on_hover_text("Follow the current light or dark app appearance")
                        } else if label == "Page theme" {
                            r.on_hover_text("Match the page ink and adjust for toolbar contrast")
                        } else {
                            r.on_hover_text("Choose a color and adapt it for app theme contrast")
                        };
                        if r.clicked() {
                            icon_color = match setting {
                                ToolbarIconColor::Custom(_) => match icon_color {
                                    ToolbarIconColor::Custom(_) => icon_color,
                                    _ => ToolbarIconColor::Custom([72, 125, 235]),
                                },
                                _ => setting,
                            };
                        }
                    }
                    if let ToolbarIconColor::Custom(mut color) = icon_color {
                        ui.label("Color");
                        let r = ui.color_edit_button_srgb(&mut color);
                        self.control_rects
                            .insert("Toolbar icon custom color".into(), r.rect);
                        icon_color = ToolbarIconColor::Custom(color);
                    }
                });
                if icon_color != self.toolbar_icon_color {
                    self.toolbar_icon_color = icon_color;
                    ctx.request_repaint();
                }
                let available = DocumentTheme::ALL
                    .into_iter()
                    .filter(|theme| {
                        !matches!(theme, DocumentTheme::Default | DocumentTheme::Custom)
                            && theme.matches_appearance(mode)
                    })
                    .count();
                ui.label(
                    RichText::new(format!(
                        "{available} {} paper themes",
                        if mode.has_dark_page() {
                            "dark"
                        } else {
                            "light"
                        }
                    ))
                    .small(),
                );
                // Jump chips scroll the long list to a color family.
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Jump to").small());
                    for (index, group) in ThemeGroup::ALL.into_iter().enumerate() {
                        let present = DocumentTheme::ALL
                            .into_iter()
                            .any(|theme| theme.group() == group && theme.matches_appearance(mode));
                        if group == ThemeGroup::Match || !present {
                            continue;
                        }
                        let r = ui.small_button(group.label());
                        self.control_rects
                            .insert(format!("Theme group {}", group.label()), r.rect);
                        if r.clicked() {
                            ctx.data_mut(|data| data.insert_temp(jump_id, index));
                        }
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical()
                    .id_salt("document-theme-list")
                    .max_height((ui.available_height() - 72.0).max(120.0))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let jump: Option<usize> = ctx.data_mut(|data| data.remove_temp(jump_id));
                        for (group_index, group) in ThemeGroup::ALL.into_iter().enumerate() {
                            let themes: Vec<DocumentTheme> = DocumentTheme::ALL
                                .into_iter()
                                .filter(|theme| {
                                    theme.group() == group && theme.matches_appearance(mode)
                                })
                                .collect();
                            if themes.is_empty() {
                                continue;
                            }
                            ui.add_space(4.0);
                            let header = ui.label(
                                RichText::new(group.label().to_uppercase())
                                    .size(10.0)
                                    .strong()
                                    .color(ui_palette.muted),
                            );
                            if jump == Some(group_index) {
                                header.scroll_to_me_animation(
                                    Some(egui::Align::TOP),
                                    egui::style::ScrollAnimation::none(),
                                );
                            }
                            ui.add_space(2.0);
                            if group == ThemeGroup::Custom {
                                ui.horizontal_top(|ui| {
                                    self.theme_tile(ctx, ui, DocumentTheme::Custom, ui_palette);
                                    ui.add_space(6.0);
                                    self.custom_theme_editor(ctx, ui);
                                });
                                continue;
                            }
                            egui::Grid::new(("document-theme-grid", group.label()))
                                .spacing(Vec2::new(10.0, 10.0))
                                .show(ui, |ui| {
                                    for (index, document) in themes.into_iter().enumerate() {
                                        self.theme_tile(ctx, ui, document, ui_palette);
                                        if index % 4 == 3 {
                                            ui.end_row();
                                        }
                                    }
                                });
                        }
                    });
                ui.separator();
                ui.label(RichText::new(self.document_theme.description()).small());

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Prints and exports keep standard paper and ink.")
                            .small()
                            .color(ui_palette.muted),
                    );
                    let r = ui.button("Done");
                    self.control_rects.insert("Close Themes".into(), r.rect);
                    done = r.clicked();
                });
            });

        if let Some(window) = window {
            self.control_rects
                .insert("Theme window".into(), window.response.rect);
        }
        self.themes_open = open && !done;
    }

    fn ui_color_picker(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let mut settings = self.ui_color;
        ui.horizontal_wrapped(|ui| {
            ui.label("UI color");
            for (source, label, tooltip) in [
                (
                    UiColorSource::Default,
                    "Default",
                    "Use the standard app colors",
                ),
                (
                    UiColorSource::Page,
                    "Page theme",
                    "Use paper colors for app surfaces and ink colors for text and icons",
                ),
                (
                    UiColorSource::Custom,
                    "Custom",
                    "Pick a color for app surfaces and accents",
                ),
            ] {
                let response = ui
                    .selectable_label(settings.source == source, label)
                    .on_hover_text(tooltip);
                self.control_rects
                    .insert(format!("UI color {label}"), response.rect);
                if response.clicked() {
                    settings.source = source;
                }
            }
            if settings.source == UiColorSource::Custom {
                ui.label("Color");
                let response = ui.color_edit_button_srgb(&mut settings.custom);
                self.control_rects
                    .insert("UI custom color".into(), response.rect);
            }
        });
        if settings != self.ui_color {
            self.ui_color = settings;
            self.apply_current_appearance(ctx);
            ctx.request_repaint();
        }
    }

    /// Color pickers for the Custom theme. Any edit selects Custom so the page updates live.
    fn custom_theme_editor(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let mode = self.theme_mode;
        let before = self.custom_theme;
        let mut custom = before;
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                for (label, color) in [
                    ("Paper", &mut custom.paper),
                    ("Ink", &mut custom.ink),
                    ("Selection", &mut custom.selection),
                ] {
                    ui.label(label);
                    let r = ui.color_edit_button_srgb(color);
                    self.control_rects.insert(format!("Custom {label}"), r.rect);
                    ui.add_space(4.0);
                }
            });
            let readable = |ratio: f32| ratio >= CustomTheme::MIN_CONTRAST;
            let ink = custom.ink_contrast();
            let selected = custom.selection_contrast();
            let ok = readable(ink) && readable(selected);
            let text = format!(
                "Ink on paper {ink:.1}:1 · on selection {selected:.1}:1 · {}",
                if ok {
                    "readable"
                } else {
                    "low contrast, aim for 4.5:1"
                }
            );
            ui.label(RichText::new(text).small().color(if ok {
                Color32::from_rgb(74, 171, 39)
            } else {
                self.palette().accent
            }));
            ui.horizontal_wrapped(|ui| {
                let r = egui::ComboBox::from_id_salt("custom-theme-start")
                    .selected_text("Start from…")
                    .width(110.0)
                    .show_ui(ui, |ui| {
                        for document in DocumentTheme::ALL.into_iter().filter(|theme| {
                            !matches!(theme, DocumentTheme::Default | DocumentTheme::Custom)
                                && theme.matches_appearance(mode)
                        }) {
                            if ui.selectable_label(false, document.label()).clicked() {
                                custom = CustomTheme::from_document(mode, document);
                            }
                        }
                    });
                self.control_rects
                    .insert("Custom Start from".into(), r.response.rect);
                for (label, action) in [("Best ink", 0), ("Auto selection", 1), ("Reset", 2)] {
                    let r = ui.small_button(label);
                    self.control_rects.insert(format!("Custom {label}"), r.rect);
                    if r.clicked() {
                        custom = match action {
                            0 => custom.with_best_ink().with_auto_selection(),
                            1 => custom.with_auto_selection(),
                            _ => CustomTheme::default(),
                        };
                    }
                }
            });
        });
        if custom != before {
            self.set_custom_theme(ctx, custom);
        }
    }

    /// One selectable paper-and-ink preview in the theme picker.
    fn theme_tile(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        document: DocumentTheme,
        ui_palette: Palette,
    ) {
        let palette = Palette::for_appearance(self.theme_mode, document, &self.custom_theme);
        let selected = self.document_theme == document;
        let (rect, response) = ui.allocate_exact_size(Vec2::new(136.0, 100.0), Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, selected, document.label())
        });
        self.control_rects
            .insert(format!("Theme {}", document.label()), rect);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        painter.rect_filled(rect, 0, ui_palette.chrome);
        let preview =
            Rect::from_min_max(rect.min + Vec2::splat(3.0), rect.max - Vec2::new(3.0, 28.0));
        painter.rect_filled(preview, 2, palette.canvas);
        let paper = preview.shrink2(Vec2::new(12.0, 6.0));
        painter.rect_filled(paper, 0, palette.paper);
        let font = document_display_font(&self.session.document, 7.5, &Default::default());
        painter.text(
            paper.min + Vec2::new(8.0, 6.0),
            Align2::LEFT_TOP,
            "INT. ROOM - DAY",
            font.clone(),
            palette.paper_ink,
        );
        // A selected line previews the theme's text-selection color.
        let selection = Rect::from_min_size(
            paper.min + Vec2::new(5.0, 21.0),
            Vec2::new(paper.width() - 18.0, 12.0),
        );
        painter.rect_filled(selection, 1, palette.paper_selection());
        painter.text(
            paper.min + Vec2::new(8.0, 23.0),
            Align2::LEFT_TOP,
            "A story begins.",
            font,
            palette.paper_ink,
        );
        painter.line_segment(
            [
                paper.min + Vec2::new(8.0, 42.0),
                paper.min + Vec2::new(65.0, 42.0),
            ],
            Stroke::new(0.7, palette.paper_muted),
        );
        painter.text(
            rect.center_bottom() - Vec2::new(0.0, 14.0),
            Align2::CENTER_CENTER,
            document.label(),
            FontId::proportional(11.0),
            ui_palette.ink,
        );
        painter.rect_stroke(
            rect.shrink(1.0),
            4,
            Stroke::new(
                if selected { 2.0 } else { 0.7 },
                if selected {
                    ui_palette.outline
                } else if response.hovered() {
                    ui_palette.muted
                } else {
                    ui_palette.line
                },
            ),
            egui::StrokeKind::Inside,
        );
        if selected {
            painter.circle_filled(
                preview.right_top() + Vec2::new(-8.0, 8.0),
                4.0,
                ui_palette.outline,
            );
        }
        if response.clicked() {
            self.set_document_theme(ctx, document);
            response.request_focus();
        }
        response.on_hover_text(document.description());
    }
}
