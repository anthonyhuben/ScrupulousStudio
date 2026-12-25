use crate::{
    FileAction, ScriptApp, View,
    chrome::draw_toolbar_icon,
    icons::{self, Icon, Symbol},
    theme::Palette,
};
use egui::{
    Align, Color32, CursorIcon, FontFamily, FontId, Layout, Rect, Response, RichText, Role,
    ScrollArea, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, vec2,
};

const COMPACT_WIDTH: f32 = 672.0;

struct Mode {
    title: &'static str,
    description: &'static str,
    icon: Icon,
    action: ModeAction,
}

#[derive(Clone, Copy)]
enum ModeAction {
    New(FileAction),
    TranscriptionLibrary,
}

const MODES: [Mode; 8] = [
    Mode {
        title: "Screenplay",
        description: "Write for film and TV",
        icon: Icon::ScriptPage,
        action: ModeAction::New(FileAction::New),
    },
    Mode {
        title: "Novel",
        description: "Draft long-form fiction",
        icon: Icon::BookOpen,
        action: ModeAction::New(FileAction::NewNovel),
    },
    Mode {
        title: "Academic Writing",
        description: "Write essays with MLA formatting",
        icon: Icon::Documents,
        action: ModeAction::New(FileAction::NewAcademicWriting),
    },
    Mode {
        title: "Multi-Cam Sitcom",
        description: "Script a studio comedy",
        icon: Icon::Television,
        action: ModeAction::New(FileAction::NewMultiCamSitcom),
    },
    Mode {
        title: "Storyboard",
        description: "Sketch and sequence shots",
        icon: Icon::ElementShot,
        action: ModeAction::New(FileAction::NewStoryboard),
    },
    Mode {
        title: "Pitch Deck",
        description: "Pitch with visual slides",
        icon: Icon::Present,
        action: ModeAction::New(FileAction::NewPitchDeck),
    },
    Mode {
        title: "Subtitle Editor",
        description: "Edit dialogue cues",
        icon: Icon::ElementDialogue,
        action: ModeAction::New(FileAction::NewSubtitles),
    },
    Mode {
        title: crate::transcription_library::MODE_NAME,
        description: "Read and search text files",
        icon: Icon::Documents,
        action: ModeAction::TranscriptionLibrary,
    },
];

impl ScriptApp {
    pub(crate) fn home(&mut self, ui: &mut Ui) {
        let top_space = ((ui.available_height() - 470.0) * 0.30).clamp(20.0, 56.0);
        ScrollArea::vertical()
            .id_salt("home")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let width = (ui.available_width() - 12.0).clamp(1.0, 820.0);
                ui.add_space(if width < COMPACT_WIDTH {
                    12.0
                } else {
                    top_space
                });
                ui.with_layout(Layout::top_down(Align::Center), |ui| {
                    ui.allocate_ui_with_layout(
                        vec2(width, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| self.home_content(ui, width),
                    );
                });
            });
    }

    fn home_content(&mut self, ui: &mut Ui, width: f32) {
        let palette = self.palette();
        let icon_ink = self.toolbar_icon_tint(palette, ui.is_enabled());
        let compact = width < COMPACT_WIDTH;
        ui.set_width(width);
        ui.label(
            RichText::new("Scrupulous")
                .font(home_bold(13.0))
                .extra_letter_spacing(2.0)
                .color(palette.outline),
        );
        ui.add_space(4.0);
        ui.heading(
            RichText::new("What are you creating?")
                .font(FontId::new(
                    (width / 12.8).clamp(28.0, 40.0),
                    FontFamily::Name("Scrupulous Novel Bold".into()),
                ))
                .color(palette.ink),
        );
        ui.label(
            RichText::new("Choose a workspace mode.")
                .size(15.0)
                .color(palette.muted),
        );
        ui.add_space(if compact { 11.0 } else { 22.0 });

        let columns = if compact { 1 } else { 3 };
        let gap = if compact { 8.0 } else { 12.0 };
        for (index, row) in MODES.chunks(columns).enumerate() {
            if index > 0 {
                ui.add_space(gap - ui.spacing().item_spacing.y);
            }
            let count = columns as f32;
            let card_width = (width - gap * (count - 1.0)) / count;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for mode in row {
                    let label = match mode.action {
                        ModeAction::New(_) => format!("New {}", mode.title),
                        ModeAction::TranscriptionLibrary => mode.title.to_owned(),
                    };
                    let response =
                        mode_card(ui, mode, &label, card_width, palette, icon_ink, compact);
                    self.control_rects.insert(label, response.rect);
                    if response.clicked() {
                        match mode.action {
                            ModeAction::New(action) => self.file_action = Some(action),
                            ModeAction::TranscriptionLibrary => self.open_transcription_library(),
                        }
                    }
                }
            });
        }

        ui.add_space(if compact { 11.0 } else { 15.0 });
        ui.separator();
        ui.add_space(if compact { 5.0 } else { 8.0 });
        self.home_actions(ui, palette, icon_ink);
        self.home_recent_documents(ui, palette);
        if let Some(error) = &self.error {
            ui.add_space(8.0);
            ui.colored_label(ui.visuals().error_fg_color, error);
        }
        ui.add_space(12.0);
    }

    fn home_actions(&mut self, ui: &mut Ui, palette: Palette, icon_ink: Color32) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            if self.has_document()
                && self.home_action_button(
                    ui,
                    "Continue authoring",
                    Icon::PageView,
                    palette,
                    icon_ink,
                )
            {
                self.view = View::Pages;
            }
            for (label, icon, action) in [
                ("Open Script…", Icon::Open, FileAction::Open),
                (
                    "Import Screenplay…",
                    Icon::Import,
                    FileAction::ImportFormat(scrupulous_switcher::ImportFormat::AnySupported),
                ),
            ] {
                if self.home_action_button(ui, label, icon, palette, icon_ink) {
                    self.file_action = Some(action);
                }
            }
            if self.home_action_button(ui, "Browse Projects", Icon::Documents, palette, icon_ink) {
                self.view = View::Projects;
            }
            if self.home_action_button(ui, "Library", Icon::BookOpen, palette, icon_ink) {
                self.run_menu_action(crate::MenuAction::Library, ui.ctx());
            }
            if self.has_document()
                && self.home_action_button(
                    ui,
                    "Open Project File…",
                    Icon::ProjectFile,
                    palette,
                    icon_ink,
                )
            {
                self.file_action = Some(FileAction::OpenProject);
            }
            if self.recovery_path.is_some()
                && self.home_action_button(ui, "Recover Workspace", Icon::Undo, palette, icon_ink)
            {
                self.file_action = Some(FileAction::Recover);
            }
        });
    }

    fn home_action_button(
        &mut self,
        ui: &mut Ui,
        label: &str,
        icon: Icon,
        palette: Palette,
        icon_ink: Color32,
    ) -> bool {
        let response = ui
            .allocate_response(Vec2::splat(36.0), Sense::click())
            .on_hover_cursor(CursorIcon::PointingHand);
        response.widget_info(|| WidgetInfo::labeled(Role::Button, response.enabled(), label));
        self.control_rects.insert(label.into(), response.rect);
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
        let response = if response.has_focus() && !response.hovered() {
            response.show_tooltip_text(label);
            response
        } else {
            response.on_hover_text(label)
        };

        let visuals = ui.style().interact(&response);
        let border = if response.has_focus() {
            Stroke::new(2.0, palette.outline)
        } else {
            visuals.bg_stroke
        };
        ui.painter().rect(
            response.rect,
            6,
            visuals.bg_fill,
            border,
            StrokeKind::Inside,
        );
        draw_toolbar_icon(
            ui,
            &response,
            Rect::from_center_size(response.rect.center(), Vec2::splat(20.0)),
            icon,
            icon_ink,
            visuals.bg_fill,
        );
        response.clicked()
    }

    fn home_recent_documents(&mut self, ui: &mut Ui, palette: Palette) {
        let mut documents = self
            .library
            .projects
            .iter()
            .filter(|project| !project.archived)
            .flat_map(|project| {
                project
                    .documents
                    .iter()
                    .map(move |document| (project, document))
            })
            .peekable();
        if documents.peek().is_none() {
            return;
        }

        ui.add_space(18.0);
        ui.label(RichText::new("Recent documents").font(home_bold(15.0)));
        let mut selected = None;
        for (project, document) in documents {
            ui.horizontal_wrapped(|ui| {
                if ui.link(&document.title).clicked() {
                    selected = Some((project.id, document.id));
                }
                if project.name != document.title {
                    ui.label(RichText::new(&project.name).size(12.0).color(palette.muted));
                }
            });
        }
        if let Some((project, document)) = selected {
            self.open_script(project, document);
        }
    }
}

fn home_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(crate::UI_BOLD_FONT_FAMILY.into()))
}

fn mode_card(
    ui: &mut Ui,
    mode: &Mode,
    label: &str,
    width: f32,
    palette: Palette,
    icon_ink: Color32,
    compact: bool,
) -> Response {
    const TITLE_GAP: f32 = 4.0;
    const TEXT_TOP: f32 = 75.0;
    let inset = if compact { 12.0 } else { 16.0 };
    let badge_size = if compact { 42.0 } else { 46.0 };
    let (text_left, text_right) = if compact {
        (badge_size + 2.0 * inset, 38.0)
    } else {
        (inset, inset)
    };
    let text_width = (width - text_left - text_right).max(1.0);
    let title = ui
        .painter()
        .layout(mode.title.into(), home_bold(18.0), palette.ink, text_width);
    let description = ui.painter().layout(
        mode.description.into(),
        FontId::proportional(14.0),
        palette.muted,
        text_width,
    );
    let text_height = title.size().y + TITLE_GAP + description.size().y;
    let height = if compact {
        (text_height + 2.0 * inset).max(68.0)
    } else {
        (TEXT_TOP + text_height + inset).max(136.0)
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    if response.gained_focus() {
        response.scroll_to_me(None);
    }
    if !ui.is_rect_visible(rect) {
        return response;
    }

    let surface = if ui.visuals().dark_mode {
        palette.lane
    } else {
        palette.paper
    };
    let hovered = response.hovered();
    let focused = response.has_focus();
    let tint = if response.is_pointer_button_down_on() {
        0.08
    } else if hovered {
        0.04
    } else {
        0.0
    };
    let fill = if palette.follows_page {
        palette.ui_fill(tint)
    } else {
        surface.lerp_to_gamma(palette.ink, tint)
    };
    let border = if focused {
        Stroke::new(2.0, palette.outline)
    } else if hovered {
        Stroke::new(1.0, palette.line.lerp_to_gamma(palette.ink, 0.25))
    } else {
        Stroke::new(1.0, palette.line)
    };

    let painter = ui.painter();
    painter.rect(rect, 14, fill, border, StrokeKind::Inside);
    let badge_top = if compact {
        (height - badge_size) * 0.5
    } else {
        inset
    };
    let badge = Rect::from_min_size(rect.min + vec2(inset, badge_top), Vec2::splat(badge_size));
    painter.rect(
        badge,
        6,
        palette.chrome,
        Stroke::new(0.8, palette.line.gamma_multiply(0.55)),
        StrokeKind::Inside,
    );
    draw_toolbar_icon(
        ui,
        &response,
        Rect::from_center_size(badge.center(), Vec2::splat(24.0)),
        mode.icon,
        icon_ink,
        palette.chrome,
    );
    let arrow_y = if compact {
        rect.center().y
    } else {
        rect.top() + 24.0
    };
    icons::draw_symbol(
        painter,
        Rect::from_center_size(egui::pos2(rect.right() - 24.0, arrow_y), Vec2::splat(16.0)),
        Symbol::ChevronRight,
        if hovered || focused {
            icon_ink
        } else {
            palette.muted
        },
    );
    let text_top = if compact {
        (height - text_height) * 0.5
    } else {
        TEXT_TOP
    };
    let title_position = rect.min + vec2(text_left, text_top);
    let description_position = title_position + vec2(0.0, title.size().y + TITLE_GAP);
    painter.galley(title_position, title, palette.ink);
    painter.galley(description_position, description, palette.muted);
    response
}
