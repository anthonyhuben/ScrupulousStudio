use crate::{
    CustomTheme, DocumentTheme, InspectorMode, ScriptApp, ThemeDetails, ThemeGroup, ThemeMode,
    ToolbarIconColor, UiColor, UiColorSource, document_display_font,
    icons::{self, Icon},
    inspector,
    theme::Palette,
};
use egui::{Align2, FontId, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use scrupulous_studio_doc::{Document, Element, Scene};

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
        let screen = ctx.content_rect();
        let width = (screen.width() - 32.0).clamp(260.0, 820.0);
        let height = (screen.height() - 96.0).clamp(200.0, 850.0);
        let wide = width >= 700.0;
        let palette = self.palette();
        let section_id = egui::Id::unique("themes-custom-section");
        let mut customize = ctx
            .data(|data| data.get_temp::<bool>(section_id))
            .unwrap_or(self.document_theme == DocumentTheme::Custom);
        let mut done = false;
        let window = egui::Window::new("Themes")
            .id(egui::Id::unique("document-themes"))
            .title_bar(false)
            .frame(
                egui::Frame::window(&ctx.style_of(ctx.theme()))
                    .corner_radius(12)
                    .inner_margin(12),
            )
            .default_pos(Pos2::new((screen.center().x - width * 0.5).max(8.0), 65.0))
            .resizable(false)
            .collapsible(false)
            .fixed_size(Vec2::new(width, height))
            .show(ctx, |ui| {
                ui.label(RichText::new("Themes").size(20.0).strong());
                ui.separator();
                let body_size = Vec2::new(
                    ui.available_width(),
                    (ui.available_height() - 38.0).max(80.0),
                );
                ui.allocate_ui_with_layout(
                    body_size,
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        if wide {
                            ui.horizontal_top(|ui| {
                                let nav_height = ui.available_height();
                                egui::Frame::new()
                                    .fill(palette.lane)
                                    .corner_radius(7)
                                    .inner_margin(7)
                                    .show(ui, |ui| {
                                        ui.set_width(144.0);
                                        ui.set_min_height((nav_height - 14.0).max(0.0));
                                        ui.with_layout(
                                            egui::Layout::top_down_justified(egui::Align::Min),
                                            |ui| {
                                                self.theme_navigation(ctx, ui, &mut customize);
                                            },
                                        );
                                    });
                                ui.add_space(5.0);
                                ui.vertical(|ui| self.theme_workbench(ctx, ui, customize, palette));
                            });
                        } else {
                            ui.horizontal_wrapped(|ui| {
                                self.theme_navigation(ctx, ui, &mut customize)
                            });
                            ui.separator();
                            self.theme_workbench(ctx, ui, customize, palette);
                        }
                    },
                );
                ui.separator();
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let button = ui.button("Done");
                    self.control_rects
                        .insert("Close Themes".into(), button.rect);
                    done = button.clicked();
                    ui.label(
                        RichText::new("Theme colors apply on screen")
                            .small()
                            .color(palette.muted),
                    );
                });
            });
        ctx.data_mut(|data| data.insert_temp(section_id, customize));
        if let Some(window) = window {
            self.control_rects
                .insert("Theme window".into(), window.response.rect);
        }
        self.themes_open = open && !done;
    }

    fn theme_navigation(&mut self, ctx: &egui::Context, ui: &mut egui::Ui, customize: &mut bool) {
        let custom = ui.add(egui::Button::selectable(*customize, "Customize").corner_radius(5));
        self.control_rects
            .insert("Theme group Custom".into(), custom.rect);
        if custom.clicked() {
            *customize = true;
        }
        let default = ui.add(
            egui::Button::selectable(
                !*customize && self.document_theme == DocumentTheme::Default,
                "Default paper",
            )
            .corner_radius(5),
        );
        self.control_rects
            .insert("Theme Default".into(), default.rect);
        if default.clicked() {
            *customize = false;
            self.set_document_theme(ctx, DocumentTheme::Default);
            ctx.data_mut(|data| {
                data.insert_temp(egui::Id::unique("document-theme-jump"), ThemeGroup::Studio)
            });
        }
        for group in ThemeGroup::ALL
            .into_iter()
            .filter(|group| !matches!(group, ThemeGroup::Match | ThemeGroup::Custom))
        {
            let selected = !*customize && self.document_theme.group() == group;
            let button = ui.add(egui::Button::selectable(selected, group.label()).corner_radius(5));
            self.control_rects
                .insert(format!("Theme group {}", group.label()), button.rect);
            if button.clicked() {
                *customize = false;
                ctx.data_mut(|data| {
                    data.insert_temp(egui::Id::unique("document-theme-jump"), group)
                });
            }
        }
    }

    fn theme_workbench(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        customize: bool,
        palette: Palette,
    ) {
        self.appearance_controls(ctx, ui);
        if ui.available_height() >= 290.0 && ui.available_width() >= 390.0 {
            ui.add_space(6.0);
            let (preview, label) = if customize && self.document_theme != DocumentTheme::Custom {
                (
                    self.theme_palette(DocumentTheme::Custom)
                        .with_ui_color(UiColor {
                            source: UiColorSource::Page,
                            ..UiColor::default()
                        }),
                    "Custom",
                )
            } else {
                (
                    self.document_palette()
                        .with_ui_color(self.effective_ui_color()),
                    self.document_theme.label(),
                )
            };
            self.theme_preview(ui, preview, label);
            ui.add_space(5.0);
        }
        ui.separator();
        let mode = self.theme_mode;
        egui::ScrollArea::vertical()
            .id_salt(if customize {
                "theme-customization"
            } else {
                "document-theme-list"
            })
            .max_height((ui.available_height() - 5.0).max(80.0))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if customize {
                    self.custom_theme_editor(ctx, ui);
                    self.custom_detail_editor(ctx, ui);
                } else {
                    self.theme_gallery(ctx, ui, mode, palette);
                }
            });
    }

    fn theme_gallery(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        mode: ThemeMode,
        palette: Palette,
    ) {
        let jump = ctx.data_mut(|data| {
            let id = egui::Id::unique("document-theme-jump");
            let group = data.get_temp::<ThemeGroup>(id);
            data.remove::<ThemeGroup>(id);
            group
        });
        let width = ui.available_width() - 10.0;
        let columns = ((width / 128.0) as usize).clamp(2, 4);
        let tile_width = (width - 8.0 * (columns - 1) as f32) / columns as f32;
        for group in ThemeGroup::ALL
            .into_iter()
            .filter(|group| !matches!(group, ThemeGroup::Match | ThemeGroup::Custom))
        {
            let header = ui.label(
                RichText::new(group.label())
                    .size(12.0)
                    .strong()
                    .color(palette.muted),
            );
            if jump == Some(group) {
                header.scroll_to_me_animation(
                    Some(egui::Align::TOP),
                    egui::style::ScrollAnimation::none(),
                );
            }
            egui::Grid::new(("document-theme-grid", group.label()))
                .spacing(Vec2::new(8.0, 8.0))
                .show(ui, |ui| {
                    for (index, theme) in DocumentTheme::ALL
                        .into_iter()
                        .filter(|theme| theme.group() == group && theme.matches_appearance(mode))
                        .enumerate()
                    {
                        self.theme_tile(ctx, ui, theme, palette, tile_width);
                        if index % columns == columns - 1 {
                            ui.end_row();
                        }
                    }
                });
            ui.add_space(8.0);
        }
    }

    fn appearance_controls(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label("App appearance");
            for mode in ThemeMode::ALL {
                let r = ui.selectable_label(self.theme_mode == mode, mode.label());
                self.control_rects
                    .insert(format!("Appearance {}", mode.label()), r.rect);
                if r.clicked() {
                    self.switch_to_default_theme(ctx, mode);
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
                    r.on_hover_text("Follow the toolbar’s foreground and disabled colors")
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
                    "Use the page palette for the toolbar, sidebar, text and controls",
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
        let mut details = self.custom_theme_details;
        let mut use_template = false;
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Custom palette").strong());
                let use_custom = ui.add_enabled(
                    self.document_theme != DocumentTheme::Custom,
                    egui::Button::new("Use Custom"),
                );
                self.control_rects
                    .insert("Theme Custom".into(), use_custom.rect);
                if use_custom.clicked() {
                    self.ui_color.source = UiColorSource::Page;
                    self.set_custom_theme(ctx, custom);
                }
            });
            let width = theme_field_width(ui);
            ui.horizontal_wrapped(|ui| {
                for (label, color) in [
                    ("Paper", &mut custom.paper),
                    ("Ink", &mut custom.ink),
                    ("Selection", &mut custom.selection),
                ] {
                    ui.allocate_ui_with_layout(
                        Vec2::new(width, 44.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_min_width(width);
                            self.theme_color_field(ui, label, color, None);
                        },
                    );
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
                self.palette().muted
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
                                details = document.details();
                                use_template = true;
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
                            _ => {
                                details = ThemeDetails::default();
                                CustomTheme::default()
                            }
                        };
                    }
                }
            });
        });
        if use_template || custom != before || details != self.custom_theme_details {
            if use_template && !details.is_automatic() {
                self.ui_color.source = UiColorSource::Page;
            }
            self.custom_theme_details = details;
            self.set_custom_theme(ctx, custom);
        }
    }

    fn custom_detail_editor(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let mut details = self.custom_theme_details;
        let auto =
            Palette::for_appearance(self.theme_mode, DocumentTheme::Custom, &self.custom_theme)
                .with_ui_color(UiColor {
                    source: UiColorSource::Page,
                    ..UiColor::default()
                });
        let sidebar = auto.sidebar();
        let width = theme_field_width(ui);
        for (section, fields) in [
            (
                "Workspace colors",
                [
                    ("Toolbar", &mut details.chrome, auto.chrome),
                    ("Sidebar", &mut details.sidebar, auto.lane),
                    ("Sidebar text", &mut details.sidebar_text, sidebar.ink),
                    ("Accent", &mut details.accent, auto.accent),
                    ("Sidebar accent", &mut details.secondary, sidebar.accent),
                    ("Muted text", &mut details.muted, auto.muted),
                ]
                .as_mut_slice(),
            ),
            (
                "Editor accents",
                [
                    ("Scene headings", &mut details.scene, auto.heading_ink()),
                    ("Notes and links", &mut details.notes, auto.notes_ink()),
                    ("Caret", &mut details.caret, auto.caret_ink()),
                ]
                .as_mut_slice(),
            ),
        ] {
            ui.add_space(6.0);
            ui.separator();
            ui.label(RichText::new(section).strong());
            ui.horizontal_wrapped(|ui| {
                for (label, setting, fallback) in fields {
                    ui.allocate_ui_with_layout(
                        Vec2::new(width, 44.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_min_width(width);
                            let [r, g, b, _] = fallback.to_array();
                            let mut color = setting.unwrap_or([r, g, b]);
                            let before = color;
                            if self.theme_color_field(
                                ui,
                                label,
                                &mut color,
                                Some(setting.is_some()),
                            ) {
                                **setting = None;
                            } else if color != before {
                                **setting = Some(color);
                            }
                        },
                    );
                }
            });
        }
        if details != self.custom_theme_details {
            self.ui_color.source = UiColorSource::Page;
            self.custom_theme_details = details;
            self.set_custom_theme(ctx, self.custom_theme);
        }
    }

    /// Returns whether the automatic color was restored.
    fn theme_color_field(
        &mut self,
        ui: &mut egui::Ui,
        label: &str,
        color: &mut [u8; 3],
        can_reset: Option<bool>,
    ) -> bool {
        let label_response = ui.label(label);
        ui.horizontal(|ui| {
            let hex_id = ui.make_persistent_id(("theme-hex", label));
            let [r, g, b] = *color;
            let mut hex = ui
                .data(|data| data.get_temp::<String>(hex_id))
                .unwrap_or_else(|| format!("#{r:02X}{g:02X}{b:02X}"));
            let field = ui
                .add(
                    egui::TextEdit::singleline(&mut hex)
                        .id(hex_id)
                        .font(egui::TextStyle::Monospace)
                        .char_limit(7)
                        .desired_width(86.0),
                )
                .labelled_by(label_response.id)
                .on_hover_text("Enter a six-digit hex color");
            self.control_rects
                .insert(format!("Custom {label} hex"), field.rect);
            if field.changed() {
                let digits = hex.trim().trim_start_matches('#');
                if digits.len() == 6
                    && digits.bytes().all(|b| b.is_ascii_hexdigit())
                    && let Ok(value) = u32::from_str_radix(digits, 16)
                {
                    let [_, r, g, b] = value.to_be_bytes();
                    *color = [r, g, b];
                }
            }
            let editing = field.has_focus();
            ui.data_mut(|data| {
                if editing {
                    data.insert_temp(hex_id, hex);
                } else {
                    data.remove::<String>(hex_id);
                }
            });
            let swatch = ui
                .color_edit_button_srgb(color)
                .labelled_by(label_response.id);
            self.control_rects
                .insert(format!("Custom {label}"), swatch.rect);
            can_reset.is_some_and(|enabled| {
                ui.add_enabled(enabled, egui::Button::new("Auto").small())
                    .on_hover_text("Use the inherited color")
                    .clicked()
            })
        })
        .inner
    }

    fn theme_preview(&self, ui: &mut egui::Ui, palette: Palette, label: &str) {
        let Some(sample) = preview_script() else {
            return;
        };
        // The second scene opens with a short action, character cue and dialogue.
        let Some(scene) = sample.scenes.get(1).or_else(|| sample.scenes.first()) else {
            return;
        };
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 166.0), Sense::hover());
        let painter = ui.painter_at(rect);
        let (bar, body) = rect.split_top_bottom_at_y(rect.top() + 26.0);
        let panel_width = (body.width() * 0.35).clamp(154.0, 218.0);
        let (canvas, panel) = body.split_left_right_at_x(body.right() - panel_width);

        painter.rect_filled(rect, 8, palette.chrome);
        painter.rect_filled(
            canvas,
            egui::CornerRadius {
                sw: 8,
                ..Default::default()
            },
            palette.canvas,
        );
        let tint = self.toolbar_icon_tint(palette, true);
        let paint_group = |start: Pos2, direction: f32, icons: [Icon; 5]| {
            for (index, icon) in icons.into_iter().enumerate() {
                let center = start + Vec2::new(direction * (15.0 + index as f32 * 22.0), 0.0);
                if matches!(icon, Icon::PageView | Icon::Inspector) {
                    painter.rect_filled(
                        Rect::from_center_size(center, Vec2::splat(20.0)),
                        4,
                        palette.ui_fill(0.12),
                    );
                }
                icons::draw(
                    &painter,
                    Rect::from_center_size(center, Vec2::splat(13.0)),
                    icon,
                    tint,
                    palette.chrome,
                );
            }
        };
        paint_group(
            bar.left_center(),
            1.0,
            [
                Icon::Views,
                Icon::Open,
                Icon::Save,
                Icon::Print,
                Icon::PageView,
            ],
        );
        paint_group(
            bar.right_center(),
            -1.0,
            [
                Icon::Inspector,
                Icon::Eye,
                Icon::Find,
                Icon::Redo,
                Icon::Undo,
            ],
        );
        painter.text(
            bar.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(11.0),
            palette.ink,
        );
        painter.hline(bar.x_range(), bar.bottom(), Stroke::new(1.0, palette.line));

        let paper = canvas.shrink2(Vec2::new(9.0, 6.0));
        painter.rect_filled(paper, 0, palette.paper);
        sample.paint_page(&painter, paper, scene, palette);
        sample.paint_inspector(ui, &painter, panel, scene, palette.sidebar(), self.dark);
        painter.rect_stroke(
            rect,
            8,
            Stroke::new(1.0, palette.line),
            egui::StrokeKind::Inside,
        );
    }

    /// One selectable paper-and-ink preview in the theme picker.
    fn theme_tile(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        document: DocumentTheme,
        ui_palette: Palette,
        width: f32,
    ) {
        let palette = self.theme_palette(document);
        let workspace = palette.with_ui_color(UiColor {
            source: UiColorSource::Page,
            ..UiColor::default()
        });
        let sidebar = workspace.sidebar();
        let selected = self.document_theme == document;
        let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 76.0), Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, selected, document.label())
        });
        self.control_rects
            .insert(format!("Theme {}", document.label()), rect);
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        painter.rect_filled(
            rect,
            6,
            if selected {
                ui_palette.lane
            } else {
                ui_palette.chrome
            },
        );
        let preview =
            Rect::from_min_max(rect.min + Vec2::splat(4.0), rect.max - Vec2::new(4.0, 25.0));
        painter.rect_filled(preview, 3, workspace.chrome);
        let (paper, rail) = preview
            .with_min_y(preview.top() + 7.0)
            .split_left_right_at_fraction(0.76);
        painter.rect_filled(rail, 0, sidebar.chrome);
        painter.rect_filled(paper, 0, palette.paper);
        for (y, width, ink) in [
            (9.0, 0.62, sidebar.accent),
            (16.0, 0.45, sidebar.muted),
            (23.0, 0.52, sidebar.ink),
        ] {
            painter.hline(
                rail.left() + 4.0..=rail.left() + rail.width() * width + 3.0,
                rail.top() + y,
                Stroke::new(1.5, ink),
            );
        }
        // A selected line previews the theme's text-selection color.
        let selection = Rect::from_min_size(
            paper.min + Vec2::new(4.0, 16.0),
            Vec2::new(paper.width() - 10.0, 11.0),
        );
        painter.rect_filled(selection, 1, palette.paper_selection());
        if let Some(preview) = preview_script() {
            let sample = &preview.document;
            let font = document_display_font(sample, 7.0, &Default::default());
            for (index, paragraph) in sample.paragraphs.iter().take(2).enumerate() {
                let ink = if index == 0 {
                    palette.heading_ink()
                } else {
                    palette.paper_ink
                };
                let mut job = egui::text::LayoutJob::simple(
                    paragraph.text.clone(),
                    font.clone(),
                    ink,
                    paper.width() - 10.0,
                );
                job.wrap.max_rows = 1;
                let galley = painter.layout_job(job);
                painter.galley(
                    paper.min + Vec2::new(5.0, 4.0 + 13.0 * index as f32),
                    galley,
                    ink,
                );
            }
        }
        painter.text(
            rect.center_bottom() - Vec2::new(0.0, 12.0),
            Align2::CENTER_CENTER,
            document.label(),
            FontId::proportional(11.0),
            ui_palette.ink,
        );
        painter.rect_stroke(
            rect.shrink(1.0),
            4,
            Stroke::new(
                if selected || response.has_focus() {
                    2.0
                } else {
                    0.7
                },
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

fn theme_field_width(ui: &egui::Ui) -> f32 {
    let width = ui.available_width() - 8.0;
    let columns = (width / 195.0).floor().clamp(1.0, 3.0);
    (width - (columns - 1.0) * ui.spacing().item_spacing.x) / columns
}

struct PreviewScript {
    document: Document,
    scenes: Vec<Scene>,
}

fn preview_script() -> Option<&'static PreviewScript> {
    static SAMPLE: std::sync::OnceLock<Option<PreviewScript>> = std::sync::OnceLock::new();
    SAMPLE
        .get_or_init(|| {
            let document = scrupulous_studio_engine::sample::document().ok()?;
            let scenes = document.scenes();
            Some(PreviewScript { document, scenes })
        })
        .as_ref()
}

impl PreviewScript {
    fn paint_page(&self, painter: &egui::Painter, paper: Rect, scene: &Scene, palette: Palette) {
        let painter = painter.with_clip_rect(paper);
        let margin = paper.width() * 0.10;
        let text = paper.shrink2(Vec2::new(margin, 9.0));
        let size = (text.width() / 18.0).clamp(9.5, 11.5);
        let mut y = text.top();
        for paragraph in self.document.paragraphs[scene.start..scene.end]
            .iter()
            .take(4)
        {
            let heading = paragraph.kind == Element::SceneHeading;
            let ink = if heading {
                palette.heading_ink()
            } else {
                palette.paper_ink
            };
            let style = self.document.paragraph_style(paragraph);
            let font = document_display_font(&self.document, size, &style);
            if heading {
                for x in [paper.left() + margin * 0.5, paper.right() - margin * 0.5] {
                    painter.text(
                        Pos2::new(x, y),
                        Align2::CENTER_TOP,
                        &scene.number,
                        font.clone(),
                        palette.paper_ink,
                    );
                }
            }
            let (left, right) = match paragraph.kind {
                Element::Character => (0.42, 1.0),
                Element::Dialogue => (0.18, 0.74),
                _ => (0.0, 1.0),
            };
            let width = text.width() * (right - left);
            let galley = painter.layout(paragraph.text.trim_end().to_owned(), font, ink, width);
            let top_left = Pos2::new(text.left() + text.width() * left, y);
            if paragraph.kind == Element::Dialogue {
                for row in &galley.rows {
                    painter.rect_filled(
                        row.rect()
                            .translate(top_left.to_vec2())
                            .expand2(Vec2::new(1.0, 0.0)),
                        2,
                        palette.paper_selection(),
                    );
                }
                if let Some(row) = galley.rows.last() {
                    let row = row.rect().translate(top_left.to_vec2());
                    painter.vline(
                        row.right() + 1.0,
                        row.y_range(),
                        Stroke::new(1.5, palette.caret_ink()),
                    );
                }
            }
            y += galley.size().y
                + if paragraph.kind == Element::Character {
                    0.0
                } else {
                    8.0
                };
            painter.galley(top_left, galley, ink);
        }
    }

    fn paint_inspector(
        &self,
        ui: &egui::Ui,
        painter: &egui::Painter,
        panel: Rect,
        current: &Scene,
        palette: Palette,
        dark: bool,
    ) {
        let painter = painter.with_clip_rect(panel);
        painter.rect_filled(
            panel,
            egui::CornerRadius {
                se: 8,
                ..Default::default()
            },
            palette.chrome,
        );
        let line = Stroke::new(1.0, palette.line);
        painter.vline(panel.left(), panel.y_range(), line);
        let (tabs_rect, body) = panel.split_top_bottom_at_y(panel.top() + 27.0);
        let (banner, body) = body.split_top_bottom_at_y(body.top() + 18.0);
        let (list, footer) = body.split_top_bottom_at_y(body.bottom() - 23.0);
        let mode = InspectorMode::Document;
        let tabs = mode.tabs();
        let tab_width = panel.width() / tabs.len() as f32;
        for (index, (icon, _)) in tabs.iter().enumerate() {
            let tab = Rect::from_min_size(
                tabs_rect.min + Vec2::new(index as f32 * tab_width, 0.0),
                Vec2::new(tab_width, tabs_rect.height()),
            );
            inspector::paint_inspector_tab(&painter, tab, *icon, palette, index == 0, false);
        }
        painter.hline(tabs_rect.x_range(), tabs_rect.bottom(), line);
        inspector::paint_inspector_banner(&painter, banner, palette, dark, mode.label(), tabs[0].1);

        let list = list.shrink2(Vec2::new(7.0, 0.0));
        let (header, rows) = list.split_top_bottom_at_y(list.top() + 21.0);
        let small = FontId::proportional(9.0);
        painter.text(
            header.left_center(),
            Align2::LEFT_CENTER,
            format!("{} Scene Headings", self.scenes.len()),
            small.clone(),
            palette.ink,
        );
        let add = header
            .with_min_x(header.right() - 45.0)
            .shrink2(Vec2::new(0.0, 4.0));
        painter.rect_stroke(add, 0, line, egui::StrokeKind::Inside);
        painter.text(
            add.center(),
            Align2::CENTER_CENTER,
            "+ Scene",
            small.clone(),
            palette.ink,
        );
        for (index, scene) in self.scenes.iter().take(2).enumerate() {
            let row = Rect::from_min_size(
                rows.min + Vec2::new(0.0, index as f32 * 25.0),
                Vec2::new(rows.width(), 22.0),
            );
            let frame = inspector::navigator_row_frame(palette, dark, scene.id == current.id);
            painter.rect(row, 0, frame.fill, frame.stroke, egui::StrokeKind::Inside);
            let swatch = Rect::from_center_size(
                row.left_center() + Vec2::new(7.0, 0.0),
                Vec2::new(3.0, 11.0),
            );
            painter.rect_filled(swatch, 0, palette.accent);
            let number = painter.text(
                row.left_center() + Vec2::new(13.0, 0.0),
                Align2::LEFT_CENTER,
                format!("#{}", scene.number),
                small.clone(),
                palette.accent,
            );
            let heading = row
                .with_min_x(number.right() + 5.0)
                .with_max_x(row.right() - 5.0);
            let title = crate::chrome::middle_ellipsize(ui, &scene.heading, heading.width(), 9.0);
            painter.text(
                heading.center(),
                Align2::CENTER_CENTER,
                title,
                small.clone(),
                palette.ink,
            );
        }

        painter.hline(footer.x_range(), footer.top(), line);
        let filter = footer
            .shrink2(Vec2::new(7.0, 4.0))
            .with_max_x(footer.right() - 44.0);
        painter.rect(filter, 0, palette.lane, line, egui::StrokeKind::Inside);
        painter.text(
            filter.left_center() + Vec2::new(5.0, 0.0),
            Align2::LEFT_CENTER,
            "Filter",
            small,
            palette.muted,
        );
        for (offset, icon) in [(31.0, Icon::Eye), (13.0, Icon::PopOut)] {
            let rect = Rect::from_center_size(
                footer.right_center() - Vec2::new(offset, 0.0),
                Vec2::splat(12.0),
            );
            icons::draw(&painter, rect, icon, palette.ink, palette.chrome);
        }
    }
}
