use crate::*;
use egui::{Align2, Pos2, Rect, Sense, Stroke, StrokeKind, pos2, vec2};
use scrupulous_studio_doc::{DrawingTool, StoryboardScene, StoryboardShot, VectorShape};
use scrupulous_studio_engine::StoryboardEdit;
mod vector;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tool {
    Select,
    Pen,
    Nodes,
    Draw(DrawingTool),
    Erase,
}

pub(crate) struct StoryboardState {
    tool: Tool,
    color: [u8; 3],
    width: f32,
    selected: Option<(Id, usize)>,
    active_shot: Option<Id>,
    editor: vector::DrawingEditor,
    fill: Option<Color>,
    fill_color: [u8; 3],
    opacity: f32,
    smoothing: f32,
    snap: bool,
    grid: bool,
}

impl Default for StoryboardState {
    fn default() -> Self {
        Self {
            tool: Tool::Draw(DrawingTool::Pencil),
            color: [25, 28, 32],
            width: 3.0,
            selected: None,
            active_shot: None,
            editor: vector::DrawingEditor::default(),
            fill: None,
            fill_color: [220, 225, 232],
            opacity: 1.0,
            smoothing: 0.6,
            snap: true,
            grid: false,
        }
    }
}

impl ScriptApp {
    pub(crate) fn cancel_storyboard_gesture(&mut self) {
        self.storyboard_state.editor.clear_selection();
        self.storyboard_state.selected = None;
    }
    pub(crate) fn storyboard_has_pending_drawing(&self) -> bool {
        self.storyboard_state.editor.pending_shot().is_some()
    }

    /// Complete an in-progress pen path before saving, switching documents or closing.
    pub fn finish_storyboard_drawing(&mut self) {
        let Some(shot) = self.storyboard_state.editor.pending_shot() else {
            return;
        };
        if let Some(shapes) = self
            .session
            .document
            .storyboard
            .as_ref()
            .and_then(|board| {
                board
                    .scenes
                    .iter()
                    .flat_map(|scene| &scene.shots)
                    .find(|entry| entry.id == shot)
            })
            .map(|shot| shot.shapes.clone())
            && let Some(shapes) = self.storyboard_state.editor.finish_pen(&shapes, false)
        {
            self.storyboard_edit(StoryboardEdit::SetDrawing { shot, shapes });
        }
    }

    fn storyboard_edit(&mut self, edit: StoryboardEdit) {
        self.command(Command::EditStoryboard { edit });
    }

    pub(crate) fn storyboard_has_active_drawing(&self) -> bool {
        self.active_storyboard_shapes().is_some()
    }

    pub fn active_storyboard_shot(&self) -> Option<Id> {
        self.active_storyboard_shapes().map(|(shot, _)| shot)
    }

    pub fn import_storyboard_svg(&mut self, bytes: &[u8]) -> Result<(usize, Vec<String>), String> {
        let Some(shot) = self.active_storyboard_shot() else {
            return Err("Select a Shot Panel drawing before importing SVG artwork".into());
        };
        self.import_storyboard_svg_for(shot, bytes)
    }

    pub fn import_storyboard_svg_for(
        &mut self,
        expected_shot: Id,
        bytes: &[u8],
    ) -> Result<(usize, Vec<String>), String> {
        let imported = scrupulous_switcher::svg::read_storyboard_drawing(bytes)
            .map_err(|error| error.to_string())?;
        if self.active_storyboard_shot() != Some(expected_shot) {
            return Err("SVG import canceled because the active Shot Panel changed".into());
        }
        self.finish_storyboard_drawing();
        let Some((shot, mut shapes)) = self.active_storyboard_shapes() else {
            return Err("Select a Shot Panel drawing before importing SVG artwork".into());
        };
        if shot != expected_shot {
            return Err("SVG import canceled because the active Shot Panel changed".into());
        }
        if shapes.len().saturating_add(imported.shapes.len()) > 10_000 {
            return Err("The Shot Panel drawing would exceed the 10000 shape limit".into());
        }
        let first_imported = shapes.len();
        let imported_count = imported.shapes.len();
        shapes.extend(imported.shapes);
        let last_imported = shapes.len();
        self.storyboard_edit(StoryboardEdit::SetDrawing { shot, shapes });
        self.storyboard_state.editor.clear_selection();
        for index in first_imported..last_imported {
            self.storyboard_state
                .editor
                .select(shot, index, index > first_imported);
        }
        self.storyboard_state.selected = last_imported.checked_sub(1).map(|index| (shot, index));
        self.storyboard_state.tool = Tool::Select;
        Ok((imported_count, imported.warnings))
    }

    pub fn export_storyboard_svg(&mut self) -> Result<String, String> {
        self.finish_storyboard_drawing();
        let Some((_, shapes)) = self.active_storyboard_shapes() else {
            return Err("Select a Shot Panel drawing before exporting SVG artwork".into());
        };
        Ok(vector::svg(&shapes))
    }

    pub(crate) fn storyboard_toolbar(&mut self, ui: &mut egui::Ui) {
        crate::theme::apply_workspace_accent(ui.visuals_mut(), self.palette());
        let previous_style = (self.storyboard_state.color, self.storyboard_state.width);
        use crate::icons::Icon;
        let blocked = self.close_dialog.is_some() || self.writer_preferences_open;
        ui.add_enabled_ui(!blocked, |ui| {
            let palette = self.palette();
            let compact = ui.available_width() < 960.0;
            let (bar, _) = ui.allocate_exact_size(
                vec2(ui.available_width(), if compact { 92.0 } else { 46.0 }),
                Sense::hover(),
            );
            self.control_rects.insert("Storyboard Toolbar".into(), bar);
            let button = |x: f32, row: f32| {
                Rect::from_min_size(pos2(x, bar.top() + row * 46.0 + 5.0), vec2(32.0, 36.0))
            };
            let mut left = bar.left() + 10.0;
            let views_rect = Rect::from_min_size(button(left, 0.0).min, vec2(44.0, 36.0));
            let views =
                self.workspace_toolbar_button(ui, views_rect, "Views", Icon::Views, true, false);
            egui::Popup::menu(&views).show(|ui| {
                for (label, view) in [
                    ("Storyboard", View::Pages),
                    ("Projects", View::Projects),
                    (
                        crate::transcription_library::MODE_NAME,
                        View::TranscriptionLibrary,
                    ),
                    ("Home", View::Home),
                ] {
                    let response = ui.selectable_label(self.view == view, label);
                    self.control_rects
                        .insert(format!("Views {label}"), response.rect);
                    if response.clicked() {
                        self.run_menu_action(MenuAction::View(view), ui.ctx());
                        ui.close();
                    }
                }
            });
            left += 46.0;
            if self
                .workspace_toolbar_button(
                    ui,
                    button(left, 0.0),
                    "Open Script toolbar",
                    Icon::Open,
                    true,
                    false,
                )
                .on_hover_text("Open Script…")
                .clicked()
            {
                self.file_action = Some(FileAction::Open);
            }
            left += 34.0;
            if self
                .workspace_toolbar_button(ui, button(left, 0.0), "Save", Icon::Save, true, false)
                .clicked()
            {
                self.file_action = Some(FileAction::Save);
            }
            left += 32.0;

            let mut right = bar.right() - 10.0 - 4.0 * 34.0;
            for (label, icon, action) in [
                ("Undo", Icon::Undo, Some(MenuAction::Undo)),
                ("Redo", Icon::Redo, Some(MenuAction::Redo)),
                ("Delete Shape", Icon::Delete, None),
                (
                    "Writer’s Preferences",
                    Icon::WriterPreferences,
                    Some(MenuAction::WriterPreferences),
                ),
            ] {
                let enabled = action.map_or(self.storyboard_state.selected.is_some(), |action| {
                    self.menu_action_state(action, ui.ctx()).enabled
                });
                let rect = button(right, 0.0);
                let response = self.workspace_toolbar_button(ui, rect, label, icon, enabled, false);
                if matches!(label, "Undo" | "Redo") {
                    self.control_rects
                        .insert(format!("Storyboard {label}"), rect);
                }
                if response.clicked() {
                    if let Some(action) = action {
                        self.run_menu_action(action, ui.ctx());
                    } else {
                        self.delete_storyboard_shape();
                    }
                }
                right += 34.0;
            }

            // Match the main toolbar's centered tools, grouped icons and 46-point row.
            let row = if compact { 1.0 } else { 0.0 };
            let mut x = if compact {
                bar.left() + 10.0
            } else {
                (bar.center().x - 290.0).max(left + 16.0)
            };
            let scene_rect = button(x, row);
            let add_scene = self.workspace_toolbar_button(
                ui,
                scene_rect,
                "Add Scene Heading",
                Icon::ElementSceneHeading,
                true,
                false,
            );
            self.control_rects
                .insert("Storyboard Add Scene".into(), scene_rect);
            if add_scene.clicked() {
                self.storyboard_edit(StoryboardEdit::AddScene);
            }
            x += 34.0;
            let target = self.session.document.storyboard.as_ref().and_then(|board| {
                board
                    .scenes
                    .iter()
                    .find_map(|scene| {
                        scene
                            .shots
                            .iter()
                            .find(|shot| Some(shot.id) == self.storyboard_state.active_shot)
                            .map(|shot| (scene.id, Some(shot.id)))
                    })
                    .or_else(|| board.scenes.last().map(|scene| (scene.id, None)))
            });
            let shot_rect = button(x, row);
            let add_shot = self.workspace_toolbar_button(
                ui,
                shot_rect,
                "Add Shot Panel",
                Icon::Plus,
                target.is_some(),
                false,
            );
            self.control_rects
                .insert("Storyboard Add Shot".into(), shot_rect);
            if add_shot.clicked()
                && let Some((scene, after)) = target
            {
                self.storyboard_edit(StoryboardEdit::AddShot { scene, after });
            }
            x += 34.0;
            let tools_separator = x + 4.0;
            x += 10.0;
            for (label, tool, icon) in [
                ("Select / Move", Tool::Select, Icon::Select),
                ("Edit Points", Tool::Nodes, Icon::Nodes),
                ("Pen", Tool::Pen, Icon::Pen),
                ("Pencil", Tool::Draw(DrawingTool::Pencil), Icon::Pencil),
                ("Line", Tool::Draw(DrawingTool::Line), Icon::Line),
                ("Arrow", Tool::Draw(DrawingTool::Arrow), Icon::Arrow),
                (
                    "Rectangle",
                    Tool::Draw(DrawingTool::Rectangle),
                    Icon::Rectangle,
                ),
                ("Ellipse", Tool::Draw(DrawingTool::Ellipse), Icon::Ellipse),
                ("Eraser", Tool::Erase, Icon::Eraser),
            ] {
                let rect = button(x, row);
                let response = self.workspace_toolbar_button(
                    ui,
                    rect,
                    label,
                    icon,
                    true,
                    self.storyboard_state.tool == tool,
                );
                self.control_rects
                    .insert(format!("Storyboard Tool {label}"), rect);
                if response.clicked() {
                    if self.storyboard_state.tool == Tool::Pen && tool != Tool::Pen {
                        self.finish_storyboard_drawing();
                    }
                    self.storyboard_state.tool = tool;
                    self.storyboard_state.editor.cancel();
                }
                x += 34.0;
            }
            let ink_separator = x + 4.0;
            x += 10.0;
            let color_rect =
                Rect::from_min_size(pos2(x, bar.top() + row * 46.0 + 12.0), vec2(32.0, 24.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(color_rect), |ui| {
                ui.spacing_mut().interact_size = vec2(28.0, 22.0);
                let response = ui
                    .color_edit_button_srgb(&mut self.storyboard_state.color)
                    .on_hover_text("Drawing color");
                self.control_rects
                    .insert("Storyboard Ink".into(), response.rect);
            });
            x += 40.0;
            let width_rect =
                Rect::from_min_size(pos2(x, bar.top() + row * 46.0 + 11.0), vec2(140.0, 24.0));
            ui.scope_builder(egui::UiBuilder::new().max_rect(width_rect), |ui| {
                ui.spacing_mut().slider_width = 70.0;
                ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
                let response = ui
                    .add(
                        egui::Slider::new(&mut self.storyboard_state.width, 0.0..=40.0)
                            .text("pt")
                            .fixed_decimals(0),
                    )
                    .on_hover_text("Stroke width");
                self.control_rects
                    .insert("Storyboard Stroke Width".into(), response.rect);
            });
            for separator in [tools_separator, ink_separator] {
                let y = bar.top() + row * 46.0;
                ui.painter().line_segment(
                    [pos2(separator, y + 13.0), pos2(separator, y + 33.0)],
                    Stroke::new(0.8, palette.line.gamma_multiply(0.65)),
                );
            }
            ui.painter()
                .hline(bar.x_range(), bar.bottom(), Stroke::new(1.0, palette.line));
        });
        let current_style = (self.storyboard_state.color, self.storyboard_state.width);
        if previous_style != current_style {
            self.edit_selected_vectors(true, |shape| {
                if previous_style.0 != current_style.0 {
                    shape.color = doc_color(current_style.0);
                }
                if previous_style.1 != current_style.1 {
                    shape.width = current_style.1;
                }
            });
            if ui.input(|input| input.pointer.any_released()) {
                self.session.end_typing_group();
            }
        }
    }

    pub(crate) fn storyboard_status(&mut self, ui: &mut egui::Ui) {
        let palette = self.palette();
        let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
        self.control_rects
            .insert("Storyboard Status Bar".into(), bar);
        ui.painter()
            .hline(bar.x_range(), bar.top(), Stroke::new(1.0, palette.line));
        let content = Rect::from_min_max(bar.min + vec2(8.0, 1.0), bar.max - vec2(40.0, 1.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(content),|ui| {
            ui.spacing_mut().item_spacing=vec2(8.0,0.0);
            ui.style_mut().override_font_id=Some(FontId::proportional(10.0));
            ui.horizontal(|ui| {
                if let Some(board)=&self.session.document.storyboard {ui.label(format!("{} scenes · {} shot panels",board.scenes.len(),board.shot_count()));}
                ui.separator();
                ui.label(if self.session.dirty(){"Unsaved changes"}else if self.session.path.is_none()&&self.library_path.is_none(){"Not saved"}else{"Saved"});
                ui.separator();
                ui.add(egui::Label::new("V Select · A Points · P Pen · Shift constrain · Alt from center · Ctrl/Cmd+wheel zoom · Space drag pan").truncate()).on_hover_text("V Select · A Points · P Pen · Shift constrain · Alt from center · Ctrl/Cmd+wheel zoom · Space drag pan");
            });
        });
        self.appearance_status_button(
            ui,
            Rect::from_min_size(pos2(bar.right() - 30.0, bar.top() + 1.0), vec2(24.0, 22.0)),
        );
    }

    pub(crate) fn storyboard(&mut self, ui: &mut egui::Ui) {
        let Some(board) = self.session.document.storyboard.as_ref() else {
            return;
        };
        let scenes = board.scenes.clone();
        let palette = self.palette();
        crate::theme::apply_workspace_accent(ui.visuals_mut(), palette);
        egui::ScrollArea::vertical().id_salt(("storyboard", self.active_document)).show(ui, |ui| {
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                let mut title = self.session.document.title_page.title.clone();
                let response = ui.add(egui::TextEdit::singleline(&mut title)
                    .id_salt(("storyboard-title", self.active_document))
                    .font(egui::TextStyle::Heading).hint_text("Storyboard title").desired_width(ui.available_width() - 24.0));
                self.control_rects.insert("Storyboard Title".into(), response.rect);
                if response.changed() {
                    let mut page = self.session.document.title_page.clone();
                    page.title = title;
                    self.command(Command::SetTitle { title: page, include: false });
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| { ui.add_space(16.0); ui.add(egui::Label::new(RichText::new("Group shots by location with scene headings. Each panel has its own vector drawing, action and dialogue.").color(palette.muted)).wrap()); });
            ui.add_space(16.0);
            if scenes.is_empty() {
                ui.vertical_centered(|ui| {
                    ui.add_space(50.0);
                    ui.heading("Start a scene");
                    ui.label("Add a scene heading to group your shot panels.");
                    if ui.button("Add Scene Heading").clicked() { self.storyboard_edit(StoryboardEdit::AddScene); }
                });
            }
            for (scene_index, scene) in scenes.iter().enumerate() {
                ui.push_id(scene.id, |ui| {
                    Frame::NONE.fill(palette.lane).inner_margin(12).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(RichText::new(format!("SCENE {:02}", scene_index + 1)).strong().color(palette.accent));
                            let mut heading = scene.heading.clone();
                            let response = ui.add(egui::TextEdit::singleline(&mut heading)
                                .id_salt("heading").desired_width((ui.available_width() - 350.0).max(140.0))
                                .hint_text("Scene Heading · INT. / EXT. LOCATION - DAY"));
                            self.control_rects.insert(format!("Storyboard Scene Heading {}", scene.id), response.rect);
                            if response.gained_focus() { self.session.end_typing_group(); }
                            if response.changed() { self.storyboard_edit(StoryboardEdit::SetHeading { scene: scene.id, heading }); }
                            if response.lost_focus() { self.session.end_typing_group(); }
                            let add = ui.button("+ Shot Panel");
                            self.control_rects.insert(format!("Storyboard Add Shot {}", scene.id), add.rect);
                            if add.clicked() { self.storyboard_edit(StoryboardEdit::AddShot { scene: scene.id, after: None }); }
                            ui.menu_button("Scene options", |ui| {
                                if ui.add_enabled(scene_index > 0, egui::Button::new("Move Scene Up")).clicked() {
                                    self.storyboard_edit(StoryboardEdit::MoveScene { scene: scene.id, before: Some(scenes[scene_index - 1].id) }); ui.close();
                                }
                                if ui.add_enabled(scene_index + 1 < scenes.len(), egui::Button::new("Move Scene Down")).clicked() {
                                    self.storyboard_edit(StoryboardEdit::MoveScene { scene: scene.id, before: scenes.get(scene_index + 2).map(|scene| scene.id) }); ui.close();
                                }
                                if ui.button("Delete Scene and Shots").clicked() {
                                    self.storyboard_edit(StoryboardEdit::DeleteScene { scene: scene.id });
                                    self.storyboard_state.selected = None; self.storyboard_state.editor.cancel(); ui.close();
                                }
                            });
                        });
                    });
                    for (shot_index, shot) in scene.shots.iter().enumerate() {
                        ui.push_id(shot.id, |ui| self.storyboard_shot(ui, scene, shot, scene_index, shot_index, &scenes));
                    }
                    if scene.shots.is_empty() {
                        ui.horizontal(|ui| { ui.add_space(16.0); ui.label("No shots in this scene. Add a Shot Panel to begin."); });
                    }
                    ui.add_space(20.0);
                });
            }
            ui.add_space(20.0);
        });
    }

    fn storyboard_shot(
        &mut self,
        ui: &mut egui::Ui,
        scene: &StoryboardScene,
        shot: &StoryboardShot,
        scene_index: usize,
        shot_index: usize,
        scenes: &[StoryboardScene],
    ) {
        let palette = self.palette();
        Frame::NONE.inner_margin(16).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("SHOT PANEL {}.{}", scene_index + 1, shot_index + 1))
                        .strong(),
                );
                ui.menu_button("Shot options", |ui| {
                    if ui.button("Duplicate Shot").clicked() {
                        self.storyboard_edit(StoryboardEdit::DuplicateShot { shot: shot.id });
                        ui.close();
                    }
                    if ui.button("Insert Shot After").clicked() {
                        self.storyboard_edit(StoryboardEdit::AddShot {
                            scene: scene.id,
                            after: Some(shot.id),
                        });
                        ui.close();
                    }
                    if ui
                        .add_enabled(shot_index > 0, egui::Button::new("Move Shot Up"))
                        .clicked()
                    {
                        self.storyboard_edit(StoryboardEdit::MoveShot {
                            shot: shot.id,
                            scene: scene.id,
                            before: Some(scene.shots[shot_index - 1].id),
                        });
                        ui.close();
                    }
                    if ui
                        .add_enabled(
                            shot_index + 1 < scene.shots.len(),
                            egui::Button::new("Move Shot Down"),
                        )
                        .clicked()
                    {
                        self.storyboard_edit(StoryboardEdit::MoveShot {
                            shot: shot.id,
                            scene: scene.id,
                            before: scene.shots.get(shot_index + 2).map(|shot| shot.id),
                        });
                        ui.close();
                    }
                    if scenes.len() > 1 {
                        ui.menu_button("Move to Scene", |ui| {
                            for (index, target) in scenes
                                .iter()
                                .enumerate()
                                .filter(|(_, target)| target.id != scene.id)
                            {
                                let title = if target.heading.is_empty() {
                                    format!("Scene {}", index + 1)
                                } else {
                                    target.heading.clone()
                                };
                                if ui.button(title).clicked() {
                                    self.storyboard_edit(StoryboardEdit::MoveShot {
                                        shot: shot.id,
                                        scene: target.id,
                                        before: None,
                                    });
                                    ui.close();
                                }
                            }
                        });
                    }
                    ui.separator();
                    if ui
                        .add_enabled(!shot.shapes.is_empty(), egui::Button::new("Clear Drawing"))
                        .clicked()
                    {
                        self.storyboard_edit(StoryboardEdit::SetDrawing {
                            shot: shot.id,
                            shapes: Vec::new(),
                        });
                        self.storyboard_state.selected = None;
                        ui.close();
                    }
                    if ui.button("Delete Shot").clicked() {
                        self.storyboard_edit(StoryboardEdit::DeleteShot { shot: shot.id });
                        self.storyboard_state.selected = None;
                        self.storyboard_state.editor.cancel();
                        ui.close();
                    }
                });
            });
            ui.add_space(7.0);
            let wide = ui.available_width() >= 740.0;
            let width = if wide {
                (ui.available_width() * 0.56).min(640.0)
            } else {
                ui.available_width().min(640.0)
            };
            if wide {
                ui.horizontal_top(|ui| {
                    self.storyboard_canvas(ui, shot, width);
                    ui.add_space(12.0);
                    ui.vertical(|ui| self.storyboard_shot_text(ui, shot));
                });
            } else {
                self.storyboard_canvas(ui, shot, width);
                ui.add_space(10.0);
                self.storyboard_shot_text(ui, shot);
            }
            ui.add_space(10.0);
            ui.painter().hline(
                ui.max_rect().x_range(),
                ui.cursor().top(),
                Stroke::new(1.0, palette.line),
            );
        });
    }

    fn storyboard_shot_text(&mut self, ui: &mut egui::Ui, shot: &StoryboardShot) {
        let mut action = shot.action.clone();
        let mut dialogue = shot.dialogue.clone();
        ui.label(RichText::new("Action Description").strong());
        let a = ui.add(
            egui::TextEdit::multiline(&mut action)
                .id_salt("action")
                .desired_rows(4)
                .desired_width(f32::INFINITY)
                .hint_text("Describe what happens in this shot…"),
        );
        self.control_rects
            .insert(format!("Storyboard Action {}", shot.id), a.rect);
        ui.add_space(8.0);
        ui.label(RichText::new("Dialogue").strong());
        let d = ui.add(
            egui::TextEdit::multiline(&mut dialogue)
                .id_salt("dialogue")
                .desired_rows(4)
                .desired_width(f32::INFINITY)
                .hint_text("Character dialogue for this shot…"),
        );
        self.control_rects
            .insert(format!("Storyboard Dialogue {}", shot.id), d.rect);
        if a.gained_focus() || d.gained_focus() {
            self.storyboard_state.active_shot = Some(shot.id);
            self.session.end_typing_group();
        }
        if a.changed() || d.changed() {
            self.storyboard_edit(StoryboardEdit::SetShotText {
                shot: shot.id,
                action,
                dialogue,
            });
        }
        if a.lost_focus() || d.lost_focus() {
            self.session.end_typing_group();
        }
        self.storyboard_vector_properties(ui, shot);
    }

    /// Focus a shot's artwork and inspect an unlocked, visible vector object.
    pub fn select_storyboard_shape(&mut self, shot: Id, index: usize, edit_points: bool) -> bool {
        let Some(shape) = self
            .session
            .document
            .storyboard
            .as_ref()
            .and_then(|board| {
                board
                    .scenes
                    .iter()
                    .flat_map(|scene| &scene.shots)
                    .find(|entry| entry.id == shot)
            })
            .and_then(|shot| shot.shapes.get(index))
            .filter(|shape| !shape.locked && !shape.hidden)
            .cloned()
        else {
            return false;
        };
        self.finish_storyboard_drawing();
        self.storyboard_state.editor.select(shot, index, false);
        self.storyboard_state.selected = Some((shot, index));
        self.storyboard_state.active_shot = Some(shot);
        self.storyboard_state.color = [shape.color.0, shape.color.1, shape.color.2];
        self.storyboard_state.fill = shape.fill;
        if let Some(fill) = shape.fill {
            self.storyboard_state.fill_color = [fill.0, fill.1, fill.2];
        }
        self.storyboard_state.width = shape.width;
        self.storyboard_state.opacity = shape.opacity;
        self.storyboard_state.tool = if edit_points {
            Tool::Nodes
        } else {
            Tool::Select
        };
        self.view = View::Pages;
        true
    }

    fn edit_selected_vectors(&mut self, merge: bool, mut edit: impl FnMut(&mut VectorShape)) {
        let Some((shot, mut shapes)) = self.active_storyboard_shapes() else {
            return;
        };
        for index in &self.storyboard_state.editor.selection {
            if let Some(shape) = shapes.get_mut(*index).filter(|shape| !shape.locked) {
                edit(shape);
            }
        }
        self.storyboard_edit(if merge {
            StoryboardEdit::SetDrawingStyle { shot, shapes }
        } else {
            StoryboardEdit::SetDrawing { shot, shapes }
        });
    }

    fn storyboard_vector_properties(&mut self, ui: &mut egui::Ui, shot: &StoryboardShot) {
        let active = self.storyboard_state.editor.shot == Some(shot.id);
        if active {
            ui.add_space(8.0);
            egui::CollapsingHeader::new("Vector properties").default_open(true).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!("{} selected", self.storyboard_state.editor.selection.len()));
                    if ui.button("Duplicate").clicked() {
                        let shapes = self.storyboard_state.editor.duplicate(&shot.shapes);
                        self.storyboard_edit(StoryboardEdit::SetDrawing { shot: shot.id, shapes });
                    }
                    if ui.button("Copy SVG").clicked() {ui.ctx().copy_text(vector::svg(&shot.shapes));self.status="Drawing copied as editable SVG".into();}
                    if ui.button("Import SVG…").clicked() { self.file_action = Some(FileAction::ImportStoryboardSvg); }
                    if ui.button("Export SVG…").clicked() { self.file_action = Some(FileAction::ExportStoryboardSvg); }
                    if ui.button("Reset view").clicked() { self.storyboard_state.editor.reset_view(); }
                    ui.label(format!("{:.0}%", self.storyboard_state.editor.zoom * 100.0));
                });
                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(&mut self.storyboard_state.snap, "Snapping");
                    ui.checkbox(&mut self.storyboard_state.grid, "Grid");
                });
                let previous_fill = self.storyboard_state.fill;
                ui.horizontal(|ui| {
                    let mut enabled = self.storyboard_state.fill.is_some();
                    let checkbox = ui.checkbox(&mut enabled, "Fill");
                    self.control_rects.insert(format!("Storyboard Fill {}", shot.id), checkbox.rect);
                    let mut fill = self.storyboard_state.fill_color;
                    let changed = ui.color_edit_button_srgb(&mut fill).changed();
                    if changed { enabled=true; self.storyboard_state.fill_color=fill; }
                    if checkbox.changed() || changed { self.storyboard_state.fill = enabled.then_some(doc_color(fill)); }
                });
                if previous_fill != self.storyboard_state.fill {
                    let fill = self.storyboard_state.fill;
                    self.edit_selected_vectors(true, |shape| shape.fill = fill);
                }
                if ui.add(egui::Slider::new(&mut self.storyboard_state.opacity, 0.0..=1.0).text("Opacity")).changed() {
                    let opacity = self.storyboard_state.opacity;
                    self.edit_selected_vectors(true, |shape| shape.opacity = opacity);
                }
                ui.add(egui::Slider::new(&mut self.storyboard_state.smoothing, 0.0..=1.0).text("Pencil smoothing"));
                if ui.input(|input| input.pointer.any_released()) { self.session.end_typing_group(); }
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Smooth path").clicked() {
                        self.edit_selected_vectors(false, |shape| {
                            vector::make_editable(shape);
                            let count = shape.points.len();
                            for index in 0..count {
                                let previous = shape.points[if index == 0 { if shape.closed {count-1} else {0} } else {index-1}];
                                let next = shape.points[if index+1 == count {if shape.closed {0} else {index}} else {index+1}];
                                let anchor = shape.points[index];
                                let delta = [(next[0]-previous[0])/6.0, (next[1]-previous[1])/6.0];
                                shape.handles[index] = scrupulous_studio_doc::BezierHandles { incoming: Some([anchor[0]-delta[0],anchor[1]-delta[1]]), outgoing: Some([anchor[0]+delta[0],anchor[1]+delta[1]]), smooth: true };
                            }
                        });
                    }
                    if ui.button("Corner points").clicked() { self.edit_selected_vectors(false, |shape| {vector::make_editable(shape); shape.handles = vec![Default::default();shape.points.len()];}); }
                    if ui.button("Close path").clicked() { self.edit_selected_vectors(false, |shape| {vector::make_editable(shape);shape.closed=true;}); }
                    if ui.button("Open path").clicked() { self.edit_selected_vectors(false, |shape| {vector::make_editable(shape);shape.closed=false;}); }
                });
                ui.horizontal(|ui| {
                    if ui.button("To Front").clicked() { self.reorder_storyboard_vectors(true); }
                    if ui.button("To Back").clicked() { self.reorder_storyboard_vectors(false); }
                });
                if self.storyboard_state.tool == Tool::Pen {
                    ui.label("Click to place anchors; drag to create curves. Click the first point to close, Enter to finish, Esc to cancel.");
                } else if self.storyboard_state.tool == Tool::Nodes {
                    ui.label("Drag anchors or handles; double-click a curve to add a point. Alt-drag breaks a tangent; Delete removes a selected point.");
                }
            });
        }
        egui::CollapsingHeader::new(format!("Layers ({})", shot.shapes.len()))
            .default_open(active)
            .id_salt(("vector-layers", shot.id))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt(("layers-scroll", shot.id))
                    .max_height(150.0)
                    .show(ui, |ui| {
                        for (index, shape) in shot.shapes.iter().enumerate().rev() {
                            ui.horizontal(|ui| {
                                let selected = active
                                    && self.storyboard_state.editor.selection.contains(&index);
                                let name = format!(
                                    "{} {}",
                                    match shape.tool {
                                        DrawingTool::Bezier => "Path",
                                        DrawingTool::Pencil => "Pencil",
                                        DrawingTool::Line => "Line",
                                        DrawingTool::Arrow => "Arrow",
                                        DrawingTool::Rectangle => "Rectangle",
                                        DrawingTool::Ellipse => "Ellipse",
                                    },
                                    index + 1
                                );
                                let response = ui.selectable_label(selected, name);
                                self.control_rects.insert(
                                    format!("Storyboard Layer {} {index}", shot.id),
                                    response.rect,
                                );
                                if response.clicked() && !shape.locked && !shape.hidden {
                                    self.finish_storyboard_drawing();
                                    self.storyboard_state.editor.select(
                                        shot.id,
                                        index,
                                        ui.input(|input| input.modifiers.shift),
                                    );
                                    self.storyboard_state.active_shot = Some(shot.id);
                                    self.storyboard_state.selected = Some((shot.id, index));
                                    self.storyboard_state.tool = Tool::Select;
                                    self.storyboard_state.color =
                                        [shape.color.0, shape.color.1, shape.color.2];
                                    self.storyboard_state.width = shape.width;
                                    self.storyboard_state.fill = shape.fill;
                                    if let Some(fill) = shape.fill {
                                        self.storyboard_state.fill_color = [fill.0, fill.1, fill.2];
                                    }
                                    self.storyboard_state.opacity = shape.opacity;
                                }
                                if ui
                                    .small_button(if shape.hidden { "Show" } else { "Hide" })
                                    .clicked()
                                {
                                    let mut shapes = shot.shapes.clone();
                                    shapes[index].hidden = !shape.hidden;
                                    self.storyboard_edit(StoryboardEdit::SetDrawing {
                                        shot: shot.id,
                                        shapes,
                                    });
                                }
                                if ui
                                    .small_button(if shape.locked { "Unlock" } else { "Lock" })
                                    .clicked()
                                {
                                    let mut shapes = shot.shapes.clone();
                                    shapes[index].locked = !shape.locked;
                                    self.storyboard_edit(StoryboardEdit::SetDrawing {
                                        shot: shot.id,
                                        shapes,
                                    });
                                }
                            });
                        }
                    });
            });
    }

    fn reorder_storyboard_vectors(&mut self, front: bool) {
        if let Some((shot, shapes)) = self.active_storyboard_shapes() {
            let selected = self.storyboard_state.editor.selection.clone();
            let (chosen, rest): (Vec<_>, Vec<_>) = shapes
                .into_iter()
                .enumerate()
                .partition(|(index, _)| selected.contains(index));
            let count = chosen.len();
            let remaining = rest.len();
            let shapes = if front {
                rest.into_iter()
                    .chain(chosen)
                    .map(|(_, shape)| shape)
                    .collect()
            } else {
                chosen
                    .into_iter()
                    .chain(rest)
                    .map(|(_, shape)| shape)
                    .collect()
            };
            self.storyboard_state.editor.selection = if front {
                (remaining..remaining + count).collect()
            } else {
                (0..count).collect()
            };
            self.storyboard_edit(StoryboardEdit::SetDrawing { shot, shapes });
        }
    }

    fn storyboard_canvas(&mut self, ui: &mut egui::Ui, shot: &StoryboardShot, width: f32) {
        let options = vector::Options {
            background: self.palette().paper,
            tool: self.storyboard_state.tool,
            color: self.storyboard_state.color,
            fill: self.storyboard_state.fill,
            width: self.storyboard_state.width,
            opacity: self.storyboard_state.opacity,
            smoothing: self.storyboard_state.smoothing,
            snap: self.storyboard_state.snap,
            grid: self.storyboard_state.grid,
        };
        let output = self.storyboard_state.editor.show(ui, shot, width, options);
        self.control_rects
            .insert(format!("Storyboard Canvas {}", shot.id), output.rect);
        if output.active {
            self.storyboard_state.active_shot = Some(shot.id);
            self.session.end_typing_group();
            if matches!(self.storyboard_state.tool, Tool::Select | Tool::Nodes)
                && let Some(shape) = self
                    .storyboard_state
                    .editor
                    .selection
                    .last()
                    .and_then(|index| shot.shapes.get(*index))
            {
                self.storyboard_state.color = [shape.color.0, shape.color.1, shape.color.2];
                self.storyboard_state.width = shape.width;
                self.storyboard_state.fill = shape.fill;
                if let Some(fill) = shape.fill {
                    self.storyboard_state.fill_color = [fill.0, fill.1, fill.2];
                }
                self.storyboard_state.opacity = shape.opacity;
            }
        }
        if self.storyboard_state.editor.shot == Some(shot.id) {
            self.storyboard_state.selected = self
                .storyboard_state
                .editor
                .selection
                .last()
                .copied()
                .map(|index| (shot.id, index));
        }
        if let Some((previous_shot, shape)) = output.previous_path
            && let Some(mut shapes) = self
                .session
                .document
                .storyboard
                .as_ref()
                .and_then(|board| {
                    board
                        .scenes
                        .iter()
                        .flat_map(|scene| &scene.shots)
                        .find(|entry| entry.id == previous_shot)
                })
                .map(|entry| entry.shapes.clone())
        {
            shapes.push(shape);
            self.storyboard_edit(StoryboardEdit::SetDrawing {
                shot: previous_shot,
                shapes,
            });
        }
        if let Some(shapes) = output.shapes {
            self.storyboard_edit(StoryboardEdit::SetDrawing {
                shot: shot.id,
                shapes,
            });
        }
    }

    fn active_storyboard_shapes(&self) -> Option<(Id, Vec<VectorShape>)> {
        let id = self.storyboard_state.editor.shot?;
        let shot = self
            .session
            .document
            .storyboard
            .as_ref()?
            .scenes
            .iter()
            .flat_map(|scene| &scene.shots)
            .find(|shot| shot.id == id)?;
        Some((id, shot.shapes.clone()))
    }

    fn delete_storyboard_shape(&mut self) {
        if let Some((shot, shapes)) = self.active_storyboard_shapes() {
            let shapes = self.storyboard_state.editor.delete(&shapes);
            self.storyboard_state.selected = None;
            self.storyboard_edit(StoryboardEdit::SetDrawing { shot, shapes });
        }
    }

    pub(crate) fn storyboard_shortcuts(&mut self, ctx: &egui::Context) {
        if self.close_dialog.is_some() {
            return;
        }
        let command = egui::Modifiers::COMMAND;
        for (modifiers, key, action) in [
            (
                command | egui::Modifiers::SHIFT,
                egui::Key::S,
                FileAction::SaveAs,
            ),
            (command, egui::Key::S, FileAction::Save),
            (command, egui::Key::O, FileAction::Open),
            (
                command | egui::Modifiers::SHIFT,
                egui::Key::N,
                FileAction::NewNovel,
            ),
            (command, egui::Key::N, FileAction::New),
            (command, egui::Key::W, FileAction::CloseDocument),
            (command, egui::Key::Q, FileAction::Quit),
        ] {
            if ctx.input_mut(|input| input.consume_key(modifiers, key)) {
                self.file_action = Some(action);
            }
        }
        if ctx.input_mut(|input| input.consume_key(command | egui::Modifiers::SHIFT, egui::Key::Z))
        {
            self.session.redo();
            self.storyboard_state.editor.clear_selection();
            self.storyboard_state.selected = None;
        } else if ctx.input_mut(|input| input.consume_key(command, egui::Key::Z)) {
            if !self.storyboard_has_pending_drawing() {
                self.session.undo();
            }
            self.storyboard_state.editor.clear_selection();
            self.storyboard_state.selected = None;
        }
        if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            self.storyboard_state.editor.clear_selection();
            self.storyboard_state.selected = None;
        }
        let text_focused = ctx
            .memory(|memory| memory.focused())
            .and_then(|id| egui::text_edit::TextEditState::load(ctx, id))
            .is_some();
        if !text_focused {
            for (key, tool) in [
                (egui::Key::V, Tool::Select),
                (egui::Key::A, Tool::Nodes),
                (egui::Key::P, Tool::Pen),
                (egui::Key::B, Tool::Draw(DrawingTool::Pencil)),
                (egui::Key::R, Tool::Draw(DrawingTool::Rectangle)),
                (egui::Key::O, Tool::Draw(DrawingTool::Ellipse)),
                (egui::Key::L, Tool::Draw(DrawingTool::Line)),
                (egui::Key::E, Tool::Erase),
            ] {
                if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, key)) {
                    if self.storyboard_state.tool == Tool::Pen && tool != Tool::Pen {
                        self.finish_storyboard_drawing();
                    }
                    self.storyboard_state.tool = tool;
                    self.storyboard_state.editor.cancel();
                }
            }
            if let Some((shot, shapes)) = self.active_storyboard_shapes() {
                if ctx.input_mut(|input| input.consume_key(command, egui::Key::A)) {
                    self.storyboard_state.editor.selection = shapes
                        .iter()
                        .enumerate()
                        .filter(|(_, shape)| !shape.hidden && !shape.locked)
                        .map(|(index, _)| index)
                        .collect();
                }
                if ctx.input_mut(|input| input.consume_key(command, egui::Key::D)) {
                    let shapes = self.storyboard_state.editor.duplicate(&shapes);
                    self.storyboard_edit(StoryboardEdit::SetDrawing { shot, shapes });
                }
                if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
                    && let Some(shapes) = self.storyboard_state.editor.finish_pen(&shapes, false)
                {
                    self.storyboard_edit(StoryboardEdit::SetDrawing { shot, shapes });
                }
                for (key, delta) in [
                    (egui::Key::ArrowLeft, vec2(-1.0, 0.0)),
                    (egui::Key::ArrowRight, vec2(1.0, 0.0)),
                    (egui::Key::ArrowUp, vec2(0.0, -1.0)),
                    (egui::Key::ArrowDown, vec2(0.0, 1.0)),
                ] {
                    if ctx.input(|input| input.key_pressed(key)) {
                        let delta = delta
                            * if ctx.input(|input| input.modifiers.shift) {
                                10.0
                            } else {
                                1.0
                            };
                        let shapes = self.storyboard_state.editor.nudge(&shapes, delta);
                        self.storyboard_edit(StoryboardEdit::SetDrawing { shot, shapes });
                    }
                }
            }
        }
        if !text_focused
            && ctx.input_mut(|input| {
                input.consume_key(egui::Modifiers::NONE, egui::Key::Delete)
                    || input.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
            })
        {
            if self.storyboard_state.tool == Tool::Nodes
                && let Some((shot, shapes)) = self.active_storyboard_shapes()
                && let Some(shapes) = self.storyboard_state.editor.delete_node(&shapes)
            {
                self.storyboard_edit(StoryboardEdit::SetDrawing { shot, shapes });
            } else {
                self.delete_storyboard_shape();
            }
        }
    }
}
