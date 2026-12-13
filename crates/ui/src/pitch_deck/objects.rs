use super::canvas::CanvasField;
use super::*;

pub(super) const KINDS: [PitchDeckObjectKind; 3] = [
    PitchDeckObjectKind::TextBox,
    PitchDeckObjectKind::Rectangle,
    PitchDeckObjectKind::Ellipse,
];

pub(super) fn kind_name(kind: PitchDeckObjectKind) -> &'static str {
    match kind {
        PitchDeckObjectKind::TextBox => "Text Box",
        PitchDeckObjectKind::Rectangle => "Rectangle",
        PitchDeckObjectKind::Ellipse => "Ellipse",
    }
}

#[derive(Clone, Copy)]
pub(super) struct ObjectGesture {
    pub object: Id,
    start: egui::Pos2,
    original: PitchDeckBounds,
    bounds: PitchDeckBounds,
    resize: bool,
}

impl PitchDeckState {
    pub(super) fn select_object(&mut self, object: Option<Id>) {
        if self.active_object != object {
            self.active_object = object;
            self.editing_object = false;
            self.focus_object_text = false;
            self.object_gesture = None;
            self.text_selection = None;
        }
    }

    pub(super) fn edit_object_text(&mut self, id: Id) {
        self.select_object(Some(id));
        self.editing_object = true;
        self.focus_object_text = true;
    }
}

fn object_rect(canvas: Rect, bounds: PitchDeckBounds) -> Rect {
    Rect::from_min_size(
        canvas.min + vec2(bounds.x * canvas.width(), bounds.y * canvas.height()),
        vec2(
            bounds.width * canvas.width(),
            bounds.height * canvas.height(),
        ),
    )
}

impl DeckWorkspace<'_> {
    pub(super) fn slide_objects(
        &mut self,
        ui: &mut egui::Ui,
        slide: &PitchDeckSlide,
        canvas: Rect,
        editing: bool,
    ) -> bool {
        if slide.objects.is_empty() {
            return false;
        }
        let mut ui = deck_region(ui, ("slide-objects", slide.id), canvas);
        let mut text_focused = false;
        let mut selection_outline = None;
        let mut focus = None;
        let scale = canvas.width() / 900.0;
        for object in &slide.objects {
            let bounds = self.preview_bounds(object, editing);
            let mut rect = object_rect(canvas, bounds);
            if editing {
                let response = ui.interact(
                    rect,
                    ui.scope_id().with(("object", object.id)),
                    egui::Sense::click_and_drag(),
                );
                response.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::Role::Button,
                        ui.is_enabled(),
                        kind_name(object.kind),
                    )
                });
                if response.clicked() || response.secondary_clicked() {
                    self.state.select_object(Some(object.id));
                }
                if response.double_clicked() {
                    self.state.edit_object_text(object.id);
                }
                self.object_gesture(&ui, &response, slide.id, object, canvas, false);
                response.context_menu(|ui| self.object_menu(ui, slide, object));
                response
                    .on_hover_cursor(egui::CursorIcon::Grab)
                    .on_hover_text("Drag to move · Double-click to edit text");
                rect = object_rect(canvas, self.preview_bounds(object, editing));
                self.controls
                    .insert(format!("Pitch Deck Object {}", object.id), rect);
            }

            if let Some([r, g, b]) = object.appearance.fill {
                let fill = Color32::from_rgb(r, g, b);
                if object.kind == PitchDeckObjectKind::Ellipse {
                    ui.painter().add(egui::Shape::ellipse_filled(
                        rect.center(),
                        rect.size() * 0.5,
                        fill,
                    ));
                } else {
                    ui.painter().rect_filled(rect, 0.0, fill);
                }
            }
            let selected = editing && self.state.active_object == Some(object.id);
            if selected {
                selection_outline = Some((object, rect));
            } else if editing && object.appearance.fill.is_none() && object.text.is_empty() {
                ui.painter().rect_stroke(
                    rect,
                    1.0,
                    Stroke::new(1.0, self.palette.accent),
                    egui::StrokeKind::Inside,
                );
            }
            let [r, g, b] = object.appearance.text_color;
            let padding = if object.kind == PitchDeckObjectKind::Ellipse {
                rect.size() * 0.15
            } else {
                vec2(0.07, 0.10) * rect.size()
            };
            let field = CanvasField {
                rect: rect.shrink2(padding),
                font: slide_font(f32::from(object.appearance.text_size) * scale),
                ink: Color32::from_rgb(r, g, b),
                align: match object.appearance.align {
                    PitchDeckTextAlign::Left => egui::Align::Min,
                    PitchDeckTextAlign::Center => egui::Align::Center,
                    PitchDeckTextAlign::Right => egui::Align::Max,
                },
            };
            if selected && self.state.editing_object {
                let (response, edit) = self.canvas_field(
                    &mut ui,
                    slide.id,
                    PitchDeckTextField::Object(object.id),
                    "Type here",
                    &field,
                    (&object.text, &object.styles),
                );
                if std::mem::take(&mut self.state.focus_object_text) {
                    focus = Some(response.id);
                }
                if response.gained_focus() {
                    self.actions.push(DeckAction::EndTyping);
                }
                if let Some(edit) = edit {
                    self.edit(edit);
                }
                if response.lost_focus() {
                    self.actions.push(DeckAction::EndTyping);
                }
                text_focused = response.has_focus();
            } else {
                field.paint(&ui, &object.text, &object.styles);
                if editing && object.appearance.fill.is_none() && object.text.is_empty() {
                    ui.painter().text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        "Text box",
                        slide_font((20.0 * scale).max(9.0)),
                        field.ink.gamma_multiply(0.65),
                    );
                }
            }
        }

        if let Some((object, rect)) = selection_outline {
            let handle = Rect::from_center_size(rect.max - vec2(4.0, 4.0), vec2(12.0, 12.0));
            let resize = ui.interact(
                handle,
                ui.scope_id().with(("resize", object.id)),
                egui::Sense::drag(),
            );
            self.object_gesture(&ui, &resize, slide.id, object, canvas, true);
            resize
                .on_hover_cursor(egui::CursorIcon::ResizeNwSe)
                .on_hover_text("Resize object");
            self.controls
                .insert(format!("Pitch Deck Resize Object {}", object.id), handle);
            ui.painter().rect_stroke(
                rect,
                0.0,
                Stroke::new(1.5, self.palette.accent),
                egui::StrokeKind::Inside,
            );
            ui.painter()
                .rect_filled(handle.shrink(2.0), 1.0, self.palette.accent);
        }
        if let Some(widget) = focus {
            ui.memory_mut(|m| m.request_focus(widget));
            ui.ctx().request_repaint();
        }
        text_focused || focus.is_some()
    }

    fn preview_bounds(&self, object: &PitchDeckObject, editing: bool) -> PitchDeckBounds {
        self.state
            .object_gesture
            .filter(|gesture| editing && gesture.object == object.id)
            .map_or(object.bounds, |gesture| gesture.bounds)
    }

    fn object_gesture(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        slide: Id,
        object: &PitchDeckObject,
        canvas: Rect,
        resize: bool,
    ) {
        if response.drag_started_by(egui::PointerButton::Primary)
            && let Some(start) = ui.input(|i| i.pointer.press_origin())
        {
            self.state.select_object(Some(object.id));
            self.state.editing_object = false;
            self.state.object_gesture = Some(ObjectGesture {
                object: object.id,
                start,
                original: object.bounds,
                bounds: object.bounds,
                resize,
            });
        }
        let Some(gesture) = self
            .state
            .object_gesture
            .as_mut()
            .filter(|gesture| gesture.object == object.id && gesture.resize == resize)
        else {
            return;
        };
        if (response.dragged() || response.drag_stopped())
            && let Some(pointer) = ui.input(|i| i.pointer.interact_pos())
        {
            let delta = pointer - gesture.start;
            let dx = delta.x / canvas.width();
            let dy = delta.y / canvas.height();
            gesture.bounds = if resize {
                gesture.original.resized(dx, dy)
            } else {
                gesture.original.moved(dx, dy)
            };
            ui.ctx().request_repaint();
        }
        if response.drag_stopped() {
            let bounds = gesture.bounds;
            self.edit(PitchDeckEdit::SetObjectBounds {
                slide,
                object: object.id,
                bounds,
            });
        }
    }

    fn object_menu(&mut self, ui: &mut egui::Ui, slide: &PitchDeckSlide, object: &PitchDeckObject) {
        if ui.button("Edit text").clicked() {
            self.state.edit_object_text(object.id);
            ui.close();
        }
        for (label, edit) in [
            (
                "Duplicate object",
                PitchDeckEdit::DuplicateObject {
                    slide: slide.id,
                    object: object.id,
                },
            ),
            (
                "Bring to front",
                PitchDeckEdit::ReorderObject {
                    slide: slide.id,
                    object: object.id,
                    front: true,
                },
            ),
            (
                "Send to back",
                PitchDeckEdit::ReorderObject {
                    slide: slide.id,
                    object: object.id,
                    front: false,
                },
            ),
            (
                "Delete object",
                PitchDeckEdit::DeleteObject {
                    slide: slide.id,
                    object: object.id,
                },
            ),
        ] {
            if ui.button(label).clicked() {
                self.edit(edit);
                ui.close();
            }
        }
    }

    pub(super) fn object_design(
        &mut self,
        ui: &mut egui::Ui,
        slide: &PitchDeckSlide,
        object: &PitchDeckObject,
    ) {
        ui.push_id(("object-design", object.id), |ui| {
            ui.horizontal(|ui| {
                ui.strong(kind_name(object.kind));
                ui.menu_button("Actions", |ui| self.object_menu(ui, slide, object));
            });
            let mut appearance = object.appearance;
            ui.horizontal(|ui| {
                ui.label("Fill");
                if let Some(fill) = &mut appearance.fill {
                    ui.color_edit_button_srgb(fill);
                    if ui.button("Clear").clicked() {
                        appearance.fill = None;
                    }
                } else if ui.button("Add color").clicked() {
                    appearance.fill = Some([52, 98, 142]);
                }
            });
            ui.horizontal(|ui| {
                ui.label("Text");
                ui.color_edit_button_srgb(&mut appearance.text_color);
                egui::ComboBox::from_id_salt("text-size")
                    .selected_text(appearance.text_size.to_string())
                    .show_ui(ui, |ui| {
                        for size in [12, 16, 20, 24, 32, 40, 48, 64, 80, 96, 120, 144] {
                            ui.selectable_value(&mut appearance.text_size, size, size.to_string());
                        }
                    });
            });
            ui.horizontal(|ui| {
                for (align, label) in [
                    (PitchDeckTextAlign::Left, "Left"),
                    (PitchDeckTextAlign::Center, "Center"),
                    (PitchDeckTextAlign::Right, "Right"),
                ] {
                    ui.selectable_value(&mut appearance.align, align, label);
                }
            });
            if appearance != object.appearance {
                self.edit(PitchDeckEdit::SetObjectAppearance {
                    slide: slide.id,
                    object: object.id,
                    appearance,
                });
            }
            if ui.input(|i| i.pointer.any_released()) {
                self.actions.push(DeckAction::EndTyping);
            }
        });
        ui.separator();
    }
}
