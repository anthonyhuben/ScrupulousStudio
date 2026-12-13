//! Transactional element settings using the shared Inspector window design.
use crate::{
    icons::Icon,
    inspector::section_header,
    settings_window::{self as settings, SettingsWindow},
    *,
};
use egui::{Rect, Stroke, UiBuilder};
use scrupulous_studio_doc::{Document, ElementDefinition, TitleAlignment};

pub struct ElementsEditor {
    pub definitions: Vec<ElementDefinition>,
    pub selected: usize,
    pub tab: usize,
    new_open: bool,
    new_name: String,
    error: Option<String>,
}
impl ElementsEditor {
    pub fn new(document: &Document, selected: Id) -> Self {
        let name = document
            .paragraph(selected)
            .map(|p| document.element_name(p));
        Self {
            definitions: document.element_definitions.clone(),
            selected: document
                .element_definitions
                .iter()
                .position(|d| Some(d.name.as_str()) == name)
                .unwrap_or(0),
            tab: 0,
            new_open: false,
            new_name: String::new(),
            error: None,
        }
    }
}

impl ScriptApp {
    pub fn open_elements_editor(&mut self) {
        self.smart_types_editor = None;
        self.elements_editor = Some(ElementsEditor::new(
            &self.session.document,
            self.session.selected,
        ));
    }
    pub fn elements_preview_tab(&mut self, tab: usize) {
        self.open_elements_editor();
        if let Some(editor) = &mut self.elements_editor {
            editor.tab = tab.min(2);
            editor.selected = 0;
        }
    }
    pub(crate) fn elements_window(&mut self, ctx: &egui::Context) {
        let Some(mut editor) = self.elements_editor.take() else {
            return;
        };
        editor.selected = editor
            .selected
            .min(editor.definitions.len().saturating_sub(1));
        let palette = self.palette();
        let accent = self.inspector_accent();
        let layout = SettingsWindow::new(ctx, 800.0, 420.0);
        let mut apply = false;
        let mut cancel = false;
        let modal = layout
            .modal(ctx, "elements-settings-window", palette)
            .show(ctx, |ui| {
                layout.begin(ui, palette, accent);
                cancel = settings::header(
                    ui,
                    "Elements Settings",
                    "Elements Close",
                    &mut self.control_rects,
                    palette,
                );
                settings::tabs(
                    ui,
                    &[
                        (Icon::Inspector, "Basic"),
                        (Icon::Title, "Font"),
                        (Icon::AlignLeft, "Paragraph"),
                    ],
                    &mut editor.tab,
                    "Elements",
                    &mut self.control_rects,
                    palette,
                    accent,
                );
                settings::context(
                    ui,
                    "DOCUMENT ELEMENTS",
                    ["Behavior", "Typography", "Paragraph layout"][editor.tab],
                    palette,
                    accent,
                );
                let body = layout.body(ui);
                self.control_rects.insert("Elements Content".into(), body);
                ui.scope_builder(UiBuilder::new().max_rect(body), |ui| {
                    ui.set_clip_rect(ui.clip_rect().intersect(body));
                    settings::error(ui, editor.error.as_deref());
                    let content = ui.available_rect_before_wrap();
                    if layout.width >= 620.0 {
                        let sidebar = Rect::from_min_max(
                            content.min,
                            egui::pos2(content.left() + 186.0, content.bottom()),
                        );
                        ui.painter().rect_filled(sidebar, 0, palette.lane);
                        ui.painter().vline(
                            sidebar.right(),
                            sidebar.y_range(),
                            Stroke::new(1.0, palette.line),
                        );
                        ui.scope_builder(UiBuilder::new().max_rect(sidebar), |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("elements-browser")
                                .max_height(sidebar.height())
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    egui::Frame::NONE.inner_margin(12).show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.spacing_mut().item_spacing = Vec2::new(8.0, 6.0);
                                        ui.label(
                                            RichText::new("ELEMENTS")
                                                .size(10.0)
                                                .strong()
                                                .color(palette.muted),
                                        );
                                        let list_height = (sidebar.height()
                                            - 134.0
                                            - if editor.new_open { 110.0 } else { 0.0 })
                                        .max(56.0);
                                        egui::ScrollArea::vertical()
                                            .id_salt("element-definitions")
                                            .max_height(list_height)
                                            .min_scrolled_height(list_height)
                                            .auto_shrink([false, false])
                                            .show(ui, |ui| {
                                                ui.spacing_mut().item_spacing = Vec2::ZERO;
                                                for (index, definition) in
                                                    editor.definitions.iter().enumerate()
                                                {
                                                    let response = settings::list_item(
                                                        ui,
                                                        &definition.name,
                                                        editor.selected == index,
                                                        palette,
                                                        accent,
                                                    );
                                                    self.control_rects.insert(
                                                        format!("Element {}", definition.name),
                                                        response.rect,
                                                    );
                                                    if response.clicked() {
                                                        editor.selected = index;
                                                    }
                                                }
                                            });
                                        element_actions(
                                            ui,
                                            &mut editor,
                                            &self.session.document,
                                            &mut self.control_rects,
                                            palette,
                                        );
                                    });
                                });
                        });
                        let detail = Rect::from_min_max(
                            egui::pos2(sidebar.right(), content.top()),
                            content.max,
                        );
                        ui.scope_builder(UiBuilder::new().max_rect(detail), |ui| {
                            settings::scroll(
                                ui,
                                ("element-detail", editor.selected, editor.tab),
                                |ui| {
                                    element_details(
                                        ui,
                                        &mut editor,
                                        &self.session.document,
                                        &mut self.control_rects,
                                        palette,
                                        accent,
                                    );
                                },
                            );
                        });
                    } else {
                        settings::scroll(
                            ui,
                            ("elements-compact", editor.selected, editor.tab),
                            |ui| {
                                settings::field(ui, "Element", palette, |ui| {
                                    let name = editor
                                        .definitions
                                        .get(editor.selected)
                                        .map_or("", |d| d.name.as_str());
                                    let response =
                                        egui::ComboBox::from_id_salt("elements-selected")
                                            .width(ui.available_width())
                                            .selected_text(name)
                                            .show_ui(ui, |ui| {
                                                for (index, definition) in
                                                    editor.definitions.iter().enumerate()
                                                {
                                                    ui.selectable_value(
                                                        &mut editor.selected,
                                                        index,
                                                        &definition.name,
                                                    );
                                                }
                                            })
                                            .response;
                                    self.control_rects
                                        .insert("Elements Selected".into(), response.rect);
                                });
                                element_actions(
                                    ui,
                                    &mut editor,
                                    &self.session.document,
                                    &mut self.control_rects,
                                    palette,
                                );
                                ui.add_space(8.0);
                                element_details(
                                    ui,
                                    &mut editor,
                                    &self.session.document,
                                    &mut self.control_rects,
                                    palette,
                                    accent,
                                );
                            },
                        );
                    }
                });
                let actions =
                    settings::footer(ui, "Elements", &mut self.control_rects, palette, accent);
                cancel |= actions.0;
                apply = actions.1;
            });
        self.control_rects
            .insert("Elements Window".into(), modal.response.rect);
        cancel |= modal.should_close();
        if apply {
            match self.session.execute(Command::SetElementDefinitions {
                definitions: editor.definitions.clone(),
            }) {
                Ok(()) => {
                    self.load_writer_preferences_from_session();
                    self.status = "Element settings applied".into();
                    return;
                }
                Err(error) => editor.error = Some(error.to_string()),
            }
        }
        if !cancel {
            self.elements_editor = Some(editor);
        }
    }

    pub(crate) fn element_picker_ui(
        &mut self,
        ui: &egui::Ui,
        paragraph: Id,
        anchor: Rect,
    ) -> Option<String> {
        if self.element_picker_active != Some((self.active_document, paragraph)) {
            return None;
        }
        let names: Vec<_> = self
            .session
            .document
            .element_definitions
            .iter()
            .map(|definition| definition.name.clone())
            .collect();
        if names.is_empty() {
            self.element_picker_active = None;
            return None;
        }
        self.element_picker_selection = self.element_picker_selection.min(names.len() - 1);
        self.element_picker_source_rect = Some(anchor);
        let palette = self.palette();
        let mut chosen = None;
        let result = egui::Area::new(egui::Id::unique((
            "element-picker",
            self.active_document,
            paragraph,
        )))
        .order(egui::Order::Tooltip)
        .fixed_pos(anchor.left_bottom() + egui::vec2(0.0, 3.0))
        .constrain(true)
        .show(ui.ctx(), |ui| {
            egui::Frame::NONE
                .fill(palette.paper)
                .stroke(Stroke::new(1.5, self.inspector_accent()))
                .corner_radius(0)
                .inner_margin(6)
                .show(ui, |ui| {
                    ui.set_min_width(240.0);
                    ui.set_max_width(300.0);
                    ui.label(
                        egui::RichText::new("ELEMENTS · ↑ ↓ · first letter · Enter · Esc")
                            .size(10.0)
                            .color(palette.paper_muted),
                    );
                    ui.separator();
                    egui::ScrollArea::vertical()
                        .max_height(280.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for (index, name) in names.iter().enumerate() {
                                let response = ui
                                    .selectable_label(self.element_picker_selection == index, name);
                                self.control_rects
                                    .insert(format!("Element Picker {name}"), response.rect);
                                if response.hovered() {
                                    self.element_picker_selection = index;
                                }
                                if response.clicked() {
                                    self.element_picker_selection = index;
                                    chosen = Some(name.clone());
                                }
                            }
                        });
                });
        });
        self.element_picker_rect = Some(result.response.rect);
        chosen
    }
}

fn element_actions(
    ui: &mut egui::Ui,
    editor: &mut ElementsEditor,
    document: &Document,
    controls: &mut ControlRects,
    palette: theme::Palette,
) {
    ui.horizontal(|ui| {
        let width = (ui.available_width() - 8.0) / 2.0;
        let new = ui.add_sized([width, 28.0], egui::Button::new("New"));
        controls.insert("New Element".into(), new.rect);
        if new.clicked() {
            editor.new_open = true;
            editor.new_name.clear();
        }
        let deletable = editor.definitions.get(editor.selected).is_some_and(|d| {
            !d.builtin()
                && !document
                    .paragraphs
                    .iter()
                    .any(|p| p.definition.as_deref() == Some(&d.name))
        });
        let delete = ui
            .add_enabled_ui(deletable, |ui| {
                ui.add_sized([width, 28.0], egui::Button::new("Delete"))
            })
            .inner;
        controls.insert("Delete Element".into(), delete.rect);
        if delete.clicked() {
            let removed = editor.definitions.remove(editor.selected).name;
            for definition in &mut editor.definitions {
                if definition.next_element == removed {
                    definition.next_element = "General".into();
                }
            }
            editor.selected = editor.selected.saturating_sub(1);
            editor.error = None;
        }
    });
    let template = ui.add_sized(
        [ui.available_width(), 28.0],
        egui::Button::new("Apply a Template"),
    );
    controls.insert("Elements Template".into(), template.rect);
    egui::Popup::menu(&template).show(|ui| {
        for (index, label) in [
            "Standard Novel",
            "Standard Screenplay",
            "Compact Screenplay",
            "Multi-Cam Sitcom",
        ]
        .into_iter()
        .enumerate()
        {
            let response = ui.button(label);
            controls.insert(format!("Element Template {label}"), response.rect);
            if response.clicked() {
                let customs: Vec<_> = editor
                    .definitions
                    .iter()
                    .filter(|d| !d.builtin())
                    .cloned()
                    .collect();
                editor.definitions = if index == 0 {
                    scrupulous_studio_doc::novel_elements()
                } else if index == 3 {
                    scrupulous_studio_doc::multi_cam_sitcom_elements()
                } else {
                    scrupulous_studio_doc::standard_elements()
                };
                if index == 2 {
                    for definition in &mut editor.definitions {
                        definition.space_before = definition.space_before.min(1.0);
                    }
                }
                editor.definitions.extend(customs);
                editor.selected = 0;
                editor.error = None;
                ui.close();
            }
        }
    });
    if editor.new_open {
        ui.add_space(4.0);
        settings::field(ui, "New element name", palette, |ui| {
            let response = ui.add_sized(
                [ui.available_width(), 28.0],
                egui::TextEdit::singleline(&mut editor.new_name).char_limit(64),
            );
            controls.insert("New Element Name".into(), response.rect);
        });
        ui.horizontal(|ui| {
            let response = ui.button("Create");
            controls.insert("Create Element".into(), response.rect);
            if response.clicked() {
                let name = editor.new_name.trim().to_owned();
                if !name.is_empty()
                    && name.len() <= 64
                    && !name.contains(['\n', '\0'])
                    && !editor.definitions.iter().any(|d| d.name == name)
                    && editor.definitions.len() < 128
                {
                    let next_element = editor
                        .definitions
                        .iter()
                        .find(|definition| definition.name == "General")
                        .or_else(|| editor.definitions.first())
                        .map_or_else(|| name.clone(), |definition| definition.name.clone());
                    editor.definitions.push(ElementDefinition {
                        name,
                        next_element,
                        ..Default::default()
                    });
                    editor.selected = editor.definitions.len() - 1;
                    editor.new_open = false;
                    editor.error = None;
                } else {
                    editor.error = Some(
                        "Enter a unique element name of 1–64 bytes (up to 128 elements).".into(),
                    );
                }
            }
            if ui.button("Cancel").clicked() {
                editor.new_open = false;
            }
        });
    }
}

fn element_details(
    ui: &mut egui::Ui,
    editor: &mut ElementsEditor,
    document: &scrupulous_studio_doc::Document,
    controls: &mut ControlRects,
    palette: theme::Palette,
    accent: Color32,
) {
    let names: Vec<_> = editor.definitions.iter().map(|d| d.name.clone()).collect();
    let Some(def) = editor.definitions.get_mut(editor.selected) else {
        return;
    };
    let description = match editor.tab {
        0 => "Set page behavior, keyboard shortcuts, and the next element.",
        1 => "Choose the type size and appearance for this element.",
        _ => "Set alignment, line spacing, and text positions on the page.",
    };
    settings::heading(ui, &def.name, description, palette);
    let mut apply_size = None;
    match editor.tab {
        0 => {
            section_header(ui, "Page behavior", None, palette, accent);
            settings::checkbox(
                ui,
                &mut def.start_new_page,
                "Start on a new page",
                "Element Start New Page",
                controls,
            );
            settings::field(ui, "Paginate as", palette, |ui| {
                let response = egui::ComboBox::from_id_salt("paginate-as")
                    .width(ui.available_width())
                    .selected_text(def.paginate_as.label())
                    .show_ui(ui, |ui| {
                        for kind in Element::EDITABLE {
                            ui.selectable_value(&mut def.paginate_as, kind, kind.label());
                        }
                    })
                    .response;
                controls.insert("Element Paginate As".into(), response.rect);
            });
            section_header(ui, "Writing flow", None, palette, accent);
            settings::field(ui, "Next element after Enter / Return", palette, |ui| {
                let response = egui::ComboBox::from_id_salt("next-element")
                    .width(ui.available_width())
                    .selected_text(&def.next_element)
                    .show_ui(ui, |ui| {
                        for name in names {
                            ui.selectable_value(&mut def.next_element, name.clone(), name);
                        }
                    })
                    .response;
                controls.insert("Element Next Element".into(), response.rect);
            });
            if let Some(outline) = &mut def.outline {
                section_header(ui, "Final Draft outline", None, palette, accent);
                settings::field(ui, "Outline level", palette, |ui| {
                    let response = ui.add(egui::DragValue::new(&mut outline.level));
                    controls.insert("Element Outline Level".into(), response.rect);
                });
                settings::checkbox(
                    ui,
                    &mut outline.can_hide,
                    "Allow hiding in the outline",
                    "Element Outline Can Hide",
                    controls,
                );
            }
            section_header(ui, "Keyboard shortcut", None, palette, accent);
            settings::field(
                ui,
                if cfg!(target_os = "macos") {
                    "Cmd + digit (or Cmd + Ctrl + digit)"
                } else {
                    "Ctrl + digit (or Ctrl + Alt + digit)"
                },
                palette,
                |ui| {
                    let response = egui::ComboBox::from_id_salt("element-shortcut")
                        .width(120.0)
                        .selected_text(def.shortcut.map_or("None".into(), |n| n.to_string()))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut def.shortcut, None, "None");
                            for digit in 0..=9 {
                                ui.selectable_value(
                                    &mut def.shortcut,
                                    Some(digit),
                                    digit.to_string(),
                                );
                            }
                        })
                        .response;
                    controls.insert("Element Shortcut".into(), response.rect);
                },
            );
        }
        1 => {
            let family = document_display_family(document);
            section_header(ui, "Typeface", Some(family), palette, accent);
            settings::field(ui, "Font size", palette, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let response = ui.add_sized(
                        [120.0, 28.0],
                        egui::DragValue::new(&mut def.font_size)
                            .range(6.0..=36.0)
                            .speed(0.5)
                            .suffix(" pt"),
                    );
                    controls.insert("Element Font Size".into(), response.rect);
                    let response = ui
                        .add_sized([160.0, 28.0], egui::Button::new("Apply Size to All"))
                        .on_hover_text("Apply this font size to all elements");
                    controls.insert("Elements Apply Font Size to All".into(), response.rect);
                    if response.clicked() {
                        apply_size = Some(def.font_size);
                    }
                });
            });
            section_header(ui, "Style", None, palette, accent);
            ui.horizontal_wrapped(|ui| {
                settings::checkbox(ui, &mut def.style.bold, "Bold", "Element Bold", controls);
                settings::checkbox(
                    ui,
                    &mut def.style.italic,
                    "Italic",
                    "Element Italic",
                    controls,
                );
                settings::checkbox(
                    ui,
                    &mut def.style.underline,
                    "Underline",
                    "Element Underline",
                    controls,
                );
                settings::checkbox(
                    ui,
                    &mut def.style.strikethrough,
                    "Strikethrough",
                    "Element Strikethrough",
                    controls,
                );
                settings::checkbox(
                    ui,
                    &mut def.uppercase,
                    "All caps",
                    "Element All Caps",
                    controls,
                );
            });
            section_header(ui, "Preview", None, palette, accent);
            egui::Frame::NONE
                .fill(palette.lane)
                .stroke(Stroke::new(1.0, palette.line))
                .inner_margin(16)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let sample = if def.uppercase {
                        "THE QUICK BROWN FOX JUMPS OVER THE LAZY DOG."
                    } else {
                        "The quick brown fox jumps over the lazy dog."
                    };
                    let mut text = RichText::new(sample)
                        .font(document_display_font(document, def.font_size, &def.style))
                        .color(palette.ink);
                    if def.style.underline {
                        text = text.underline();
                    }
                    if def.style.strikethrough {
                        text = text.strikethrough();
                    }
                    ui.label(text);
                });
        }
        _ => {
            section_header(ui, "Alignment", None, palette, accent);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let width = ui.available_width() / 4.0;
                for (label, alignment) in [
                    ("Left", TitleAlignment::Left),
                    ("Center", TitleAlignment::Center),
                    ("Right", TitleAlignment::Right),
                    ("Justify", TitleAlignment::Justify),
                ] {
                    let selected = def.alignment == alignment;
                    let response = ui.add_sized(
                        [width, 28.0],
                        egui::Button::new(RichText::new(label).color(if selected {
                            palette.chrome
                        } else {
                            palette.ink
                        }))
                        .fill(if selected {
                            accent
                        } else {
                            palette.lane
                        }),
                    );
                    controls.insert(format!("Element Align {label}"), response.rect);
                    if response.clicked() {
                        def.alignment = alignment;
                    }
                }
            });
            section_header(ui, "Spacing", None, palette, accent);
            let columns = if ui.available_width() >= 400.0 { 2 } else { 1 };
            ui.columns(columns, |ui| {
                number_field(
                    &mut ui[0],
                    "Line spacing",
                    "Element Spacing",
                    &mut def.spacing,
                    0.5..=3.0,
                    " lines",
                    controls,
                    palette,
                );
                number_field(
                    &mut ui[columns - 1],
                    "Space before",
                    "Element Space Before",
                    &mut def.space_before,
                    0.0..=6.0,
                    " lines",
                    controls,
                    palette,
                );
            });
            section_header(ui, "Text positions", None, palette, accent);
            ui.columns(columns, |ui| {
                number_field(
                    &mut ui[0],
                    "Left position",
                    "Element Left",
                    &mut def.left,
                    0.0..=8.0,
                    " in",
                    controls,
                    palette,
                );
                number_field(
                    &mut ui[columns - 1],
                    "Right position",
                    "Element Right",
                    &mut def.right,
                    0.25..=8.5,
                    " in",
                    controls,
                    palette,
                );
            });
            number_field(
                ui,
                "First-line indent",
                "Element First Line",
                &mut def.first_line_indent,
                0.0..=4.0,
                " in",
                controls,
                palette,
            );
        }
    }
    if let Some(size) = apply_size {
        for definition in &mut editor.definitions {
            definition.font_size = size;
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn number_field(
    ui: &mut egui::Ui,
    label: &str,
    key: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    suffix: &str,
    controls: &mut ControlRects,
    palette: theme::Palette,
) {
    settings::field(ui, label, palette, |ui| {
        let response = ui.add_sized(
            [ui.available_width().min(180.0), 28.0],
            egui::DragValue::new(value)
                .speed(if suffix == " in" { 0.025 } else { 0.05 })
                .range(range)
                .max_decimals(3)
                .suffix(suffix),
        );
        controls.insert(key.into(), response.rect);
    });
}
