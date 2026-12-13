//! Typing effects, focused writing, and sound cues.
mod animation;
use crate::*;
pub(crate) use animation::TypingAnimation;
use egui::{Pos2, Rect, Stroke, StrokeKind};
use scrupulous_soundscapes::TypewriterAudioSettings;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypewriterPosition {
    #[default]
    OneThird,
    Center,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypewriterMarker {
    None,
    #[default]
    Line,
    Frame,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TypewriterSettings {
    pub enabled: bool,
    pub center_caret: bool,
    pub dim_others: bool,
    pub hide_panels: bool,
    pub ink_animation: bool,
    pub sounds: bool,
    pub volume: f32,
    pub position: TypewriterPosition,
    pub marker: TypewriterMarker,
}
impl Default for TypewriterSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            center_caret: true,
            dim_others: true,
            hide_panels: true,
            ink_animation: true,
            sounds: true,
            volume: TypewriterAudioSettings::default().volume,
            position: TypewriterPosition::OneThird,
            marker: TypewriterMarker::Line,
        }
    }
}
impl TypewriterSettings {
    pub fn valid(self) -> bool {
        self.volume.is_finite() && (0.0..=1.0).contains(&self.volume)
    }
}
impl ScriptApp {
    pub fn focus_mode_active(&self) -> bool {
        self.focus_mode && self.has_document() && matches!(self.view, View::Writing | View::Pages)
    }
    pub fn toggle_focus_mode(&mut self) {
        self.focus_mode = !self.focus_mode;
        self.status = if self.focus_mode {
            "Focus Mode · Esc to leave".into()
        } else {
            "Focus Mode off".into()
        };
    }
    pub fn typewriter_active(&self) -> bool {
        self.typewriter.enabled
            && self.has_document()
            && matches!(self.view, View::Writing | View::Pages)
    }
    pub(crate) fn hide_writing_panels(&self) -> bool {
        self.focus_mode_active() || (self.typewriter_active() && self.typewriter.hide_panels)
    }
    pub fn toggle_typewriter(&mut self) {
        self.typewriter.enabled = !self.typewriter.enabled;
        self.typewriter_cursor = None;
        if self.typewriter_active() {
            self.select(self.session.selected);
        }
        self.status = if self.typewriter.enabled {
            "Typewriter Mode · Esc to leave"
        } else {
            "Typewriter Mode off"
        }
        .into();
    }
    pub fn take_typewriter_sounds(&mut self) -> Vec<TypewriterSound> {
        std::mem::take(&mut self.typewriter_sounds)
    }
    pub(crate) fn typing_sound_input_allowed(&self, ctx: &egui::Context) -> bool {
        self.menu_action_state(MenuAction::SetElement("Action"), ctx)
            .enabled
            && self.script_text_focus(ctx)
            && !self
                .session
                .document
                .paragraph(self.session.selected)
                .is_some_and(|p| p.omitted)
            && ctx.input(|i| !i.modifiers.command && !i.modifiers.ctrl)
    }
    pub(crate) fn typewriter_input(&self, ctx: &egui::Context) -> Vec<TypewriterSound> {
        if !self.typewriter_active()
            || !self.typewriter.sounds
            || self.typewriter.volume <= 0.0
            || !self.typing_sound_input_allowed(ctx)
        {
            return Vec::new();
        }
        ctx.input(|i| {
            // One cue per committed input event, including composed characters. Paste is silent.
            i.events
                .iter()
                .filter_map(|event| match event {
                    egui::Event::Text(text) if !text.is_empty() => Some(TypewriterSound::Key),
                    egui::Event::Ime(egui::ImeEvent::Commit(text)) if !text.is_empty() => {
                        Some(TypewriterSound::Key)
                    }
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } if !modifiers.command && !modifiers.ctrl => match key {
                        egui::Key::Enter => Some(TypewriterSound::Return),
                        egui::Key::Backspace | egui::Key::Delete | egui::Key::Tab => {
                            Some(TypewriterSound::Key)
                        }
                        _ => None,
                    },
                    _ => None,
                })
                .take(16)
                .collect()
        })
    }
    pub(crate) fn typewriter_caret(
        &mut self,
        ui: &egui::Ui,
        paragraph: Id,
        output: &egui::text_edit::TextEditOutput,
        scroll_offset: f32,
    ) {
        if !self.typewriter_active() || !ui.is_enabled() || !output.response.has_focus() {
            return;
        }
        let Some(range) = output.cursor_range else {
            return;
        };
        let rect = output
            .galley
            .pos_from_cursor(range.primary)
            .translate(output.galley_pos.to_vec2());
        let viewport = ui.clip_rect();
        let palette = self.palette();
        let line = Rect::from_min_max(
            Pos2::new(output.response.rect.left(), rect.top()),
            Pos2::new(output.response.rect.right(), rect.bottom()),
        );
        match self.typewriter.marker {
            TypewriterMarker::None => {}
            TypewriterMarker::Line => {
                ui.painter().hline(
                    line.x_range(),
                    line.bottom() + 1.0,
                    Stroke::new(1.0, palette.paper_muted.gamma_multiply(0.7)),
                );
            }
            TypewriterMarker::Frame => {
                ui.painter().rect_stroke(
                    line,
                    0.0,
                    Stroke::new(1.0, palette.paper_muted.gamma_multiply(0.65)),
                    StrokeKind::Inside,
                );
            }
        }
        self.control_rects.insert("Typewriter Caret".into(), rect);
        self.control_rects
            .insert("Typewriter Viewport".into(), viewport);
        if !self.typewriter.center_caret {
            return;
        }
        let anchor = (
            self.active_document,
            paragraph,
            range.primary.index.0,
            self.session.generation,
            viewport.size(),
            rect.center().y + scroll_offset - viewport.top(),
        );
        let same =
            self.typewriter_cursor
                .is_some_and(|(document, id, index, generation, size, y)| {
                    document == anchor.0
                        && id == anchor.1
                        && index == anchor.2
                        && generation == anchor.3
                        && size == anchor.4
                        && (y - anchor.5).abs() < 1.0
                });
        if !same && !ui.input(|i| i.pointer.any_down()) {
            let (target, align) = match self.typewriter.position {
                TypewriterPosition::OneThird => {
                    let top = rect.center().y - viewport.height() / 3.0;
                    (
                        Rect::from_min_max(
                            Pos2::new(viewport.left(), top),
                            Pos2::new(viewport.right(), top + 1.0),
                        ),
                        egui::Align::Min,
                    )
                }
                TypewriterPosition::Center => (
                    Rect::from_x_y_ranges(viewport.x_range(), rect.y_range()),
                    egui::Align::Center,
                ),
            };
            ui.scroll_to_rect(target, Some(align));
            self.typewriter_cursor = Some(anchor);
        }
    }
    pub(crate) fn typewriter_window(&mut self, ctx: &egui::Context) {
        if !self.typewriter_settings_open {
            return;
        }
        let mut close = false;
        let previous = self.typewriter;
        let modal=egui::Modal::new(egui::Id::unique("typewriter-settings")).show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width()-64.0).clamp(340.0,550.0));
            ui.heading("Typewriter");
            ui.label("Keep your typing line in view, animate ink strikes, and play mechanical key sounds.");
            ui.separator();
            let r=ui.checkbox(&mut self.typewriter.enabled,"Typewriter Mode");self.control_rects.insert("Typewriter Enabled".into(),r.rect);
            for (label,value) in [("Keep typing line fixed",&mut self.typewriter.center_caret),("Dim other paragraphs",&mut self.typewriter.dim_others),("Hide writing panels and toolbar",&mut self.typewriter.hide_panels),("Animate ink strikes",&mut self.typewriter.ink_animation),("Typewriter sounds",&mut self.typewriter.sounds)] {
                let r=ui.checkbox(value,label);self.control_rects.insert(label.into(),r.rect);
            }
            ui.horizontal(|ui| {
                ui.label("Typing line position");
                let response = egui::ComboBox::from_id_salt("typewriter-position")
                    .selected_text(match self.typewriter.position {
                        TypewriterPosition::OneThird => "One third down",
                        TypewriterPosition::Center => "Center",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.typewriter.position,
                            TypewriterPosition::OneThird,
                            "One third down",
                        );
                        ui.selectable_value(
                            &mut self.typewriter.position,
                            TypewriterPosition::Center,
                            "Center",
                        );
                    })
                    .response;
                self.control_rects
                    .insert("Typewriter Position".into(), response.rect);
            });
            ui.horizontal(|ui| {
                ui.label("Typing area marker");
                let response = egui::ComboBox::from_id_salt("typewriter-marker")
                    .selected_text(match self.typewriter.marker {
                        TypewriterMarker::None => "None",
                        TypewriterMarker::Line => "Line",
                        TypewriterMarker::Frame => "Frame",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut self.typewriter.marker,
                            TypewriterMarker::Frame,
                            "Frame",
                        );
                        ui.selectable_value(
                            &mut self.typewriter.marker,
                            TypewriterMarker::Line,
                            "Line",
                        );
                        ui.selectable_value(
                            &mut self.typewriter.marker,
                            TypewriterMarker::None,
                            "None",
                        );
                    })
                    .response;
                self.control_rects
                    .insert("Typewriter Marker".into(), response.rect);
            });
            let mut percent=self.typewriter.volume*100.0;
            let r=ui.add(egui::Slider::new(&mut percent,0.0..=100.0).text("Volume").suffix("%").max_decimals(0));
            if r.changed() {self.typewriter.volume=percent/100.0;}
            self.control_rects.insert("Typewriter Volume".into(),r.rect);
            ui.horizontal(|ui| {
                for (label,sound) in [("Test Key",TypewriterSound::Key),("Test Return",TypewriterSound::Return)] {
                    let r=ui.add_enabled(self.typewriter.volume>0.0,egui::Button::new(label));self.control_rects.insert(label.into(),r.rect);
                    if r.clicked() {self.typewriter_sounds.push(sound);}
                }
            });
            if let Some(message)=&self.typewriter_audio_status {
                ui.add(egui::Label::new(RichText::new(message).small()).truncate()).on_hover_text(message);
            }
            ui.separator();
            ui.label(RichText::new("Applies to Writing and Page views. Esc leaves the mode. Settings are remembered; screenplay formatting and exports stay the same.").small());
            let r=ui.button("Done");self.control_rects.insert("Close Typewriter Settings".into(),r.rect);close=r.clicked();
        });
        self.control_rects
            .insert("Typewriter Settings Window".into(), modal.response.rect);
        if previous != self.typewriter {
            self.typewriter_cursor = None;
        }
        self.typewriter_settings_open = !(close || modal.should_close());
    }
}
