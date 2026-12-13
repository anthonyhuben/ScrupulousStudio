//! Native appearance timeline and custom entity-type editor.
use crate::*;
use egui::{Align2, Rect, Sense, Stroke};
use scrupulous_studio_engine::appearances::{self as analysis, BUILTINS, Map, Pattern, Sort};

pub(crate) struct AppearanceMap {
    pub map: Map,
    generation: u64,
    document: Id,
    kind: String,
    query: String,
    sort: Sort,
    pub rows: Vec<usize>,
    zoom: f32,
    all_exports: bool,
    manager: bool,
    patterns: Vec<Pattern>,
    draft: Pattern,
    editing: Option<usize>,
    error: Option<String>,
}
impl AppearanceMap {
    fn refresh(&mut self, app: &ScriptApp) {
        match analysis::analyze(
            &app.session.document,
            &app.session.layout,
            &app.appearance_patterns,
        ) {
            Ok(map) => {
                self.map = map;
                self.error = None;
            }
            Err(e) => {
                self.error = Some(e);
                self.map = Map::default();
            }
        }
        self.generation = app.session.generation;
        self.document = app.active_document;
        if !BUILTINS.contains(&self.kind.as_str())
            && !app.appearance_patterns.iter().any(|p| p.name == self.kind)
        {
            self.kind = "Characters".into();
        }
        self.filter();
    }
    fn filter(&mut self) {
        self.rows = self.map.rows(Some(&self.kind), &self.query, self.sort);
    }
}
impl ScriptApp {
    pub fn open_appearance_map(&mut self) {
        if !self.has_document() || self.appearance_map.is_some() {
            return;
        }
        let mut state = AppearanceMap {
            map: Map::default(),
            generation: 0,
            document: self.active_document,
            kind: "Characters".into(),
            query: String::new(),
            sort: Sort::Pages,
            rows: Vec::new(),
            zoom: 1.0,
            all_exports: false,
            manager: false,
            patterns: self.appearance_patterns.clone(),
            draft: Pattern {
                flags: "g".into(),
                ..Default::default()
            },
            editing: None,
            error: None,
        };
        state.refresh(self);
        self.completion_active = None;
        self.appearance_map = Some(state);
    }
    pub fn appearance_export(&self, format: &str, all: bool) -> Result<Vec<u8>, String> {
        let state = self
            .appearance_map
            .as_ref()
            .ok_or("Open Map Appearances by Scene first.")?;
        let rows = if all {
            state.map.rows(None, "", state.sort)
        } else {
            state.rows.clone()
        };
        let bytes = state.map.export(&rows, format)?;
        let text = String::from_utf8(bytes).map_err(|error| error.to_string())?;
        Ok(scrupulous_switcher::typography::smart_apostrophes(
            &text,
            self.writer_preferences.smart_quotes,
        )
        .into_owned()
        .into_bytes())
    }
    pub fn appearance_types_preview(&mut self) {
        self.open_appearance_map();
        if let Some(state) = &mut self.appearance_map {
            state.manager = true;
        }
    }
    pub(crate) fn appearances_window(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.appearance_map.take() else {
            return;
        };
        if !self.has_document() {
            return;
        }
        if state.document != self.active_document || state.generation != self.session.generation {
            state.refresh(self);
        }
        let screen = ctx.content_rect();
        let width = (screen.width() - 64.0).clamp(520.0, 1240.0);
        let height = (screen.height() - 280.0).clamp(190.0, 580.0);
        let mut close = false;
        let mut jump = None;
        let modal=egui::Modal::new(egui::Id::unique("appearance-map-window")).show(ctx,|ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                ui.heading("Map Appearances by Scene");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center),|ui| {
                    let r=ui.button("Close");self.control_rects.insert("Close Appearance Map".into(),r.rect);close=r.clicked();
                });
            });
            if !state.manager {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Entity Type");let old=state.kind.clone();
                    let r=egui::ComboBox::from_id_salt("appearance-kind").selected_text(&state.kind).width(135.0).show_ui(ui,|ui| {
                        for kind in BUILTINS.into_iter().chain(self.appearance_patterns.iter().map(|p|p.name.as_str())) {
                            let count=state.map.entities.iter().filter(|e|e.kind==kind).count();
                            let r=ui.selectable_value(&mut state.kind,kind.to_owned(),format!("{kind} ({count})"));self.control_rects.insert(format!("Appearance Type {kind}"),r.rect);
                        }
                    });self.control_rects.insert("Appearance Entity Type".into(),r.response.rect);
                    ui.label("Sort By");let old_sort=state.sort;
                    let r=egui::ComboBox::from_id_salt("appearance-sort").selected_text(state.sort.label()).width(140.0).show_ui(ui,|ui| {
                        for sort in [Sort::Pages,Sort::Name,Sort::First] {let r=ui.selectable_value(&mut state.sort,sort,sort.label());self.control_rects.insert(format!("Appearance Sort {}",sort.label()),r.rect);}
                    });self.control_rects.insert("Appearance Sort".into(),r.response.rect);
                    let r=ui.add(egui::TextEdit::singleline(&mut state.query).id(egui::Id::unique("appearance-filter")).hint_text("Filter names…").desired_width(150.0));
                    self.control_rects.insert("Appearance Filter".into(),r.rect);
                    if old!=state.kind || old_sort!=state.sort || r.changed() {state.filter();}
                });
                ui.horizontal_wrapped(|ui| {
                    let r=ui.button("Manage Custom Entity Types");self.control_rects.insert("Manage Appearance Types".into(),r.rect);
                    if r.clicked() {state.manager=true;state.patterns=self.appearance_patterns.clone();state.error=None;}
                    egui::ComboBox::from_id_salt("appearance-export-scope").selected_text(if state.all_exports {"All entities"}else{"Filtered entities"}).show_ui(ui,|ui| {
                        ui.selectable_value(&mut state.all_exports,false,"Filtered entities");ui.selectable_value(&mut state.all_exports,true,"All entities");
                    });
                    for format in ["csv","json"] {
                        let label=format!("Export {}…",format.to_uppercase());let r=ui.button(&label);self.control_rects.insert(label,r.rect);
                        if r.clicked() {self.file_action=Some(FileAction::ExportAppearances(format,state.all_exports));}
                    }
                });
            }
            ui.separator();
            ui.allocate_ui_with_layout(Vec2::new(width,height),egui::Layout::top_down(egui::Align::Min),|ui| {
                if state.manager {self.appearance_type_editor(ui,&mut state);}else {
                    let description=match state.kind.as_str() {
                        "Characters"=>"Dialogue cues and whole-name mentions in action lines.",
                        "Locations"=>"Locations from scene headings, without INT./EXT. or time of day.",
                        "Hashtags"=>"Hashtags in action lines; Fountain scene-number tokens are excluded.",
                        _=>self.appearance_patterns.iter().find(|p|p.name==state.kind).map_or("Custom entity type.",|p|p.description.as_str()),
                    };
                    ui.add(egui::Label::new(description).truncate()).on_hover_text(description);
                    if state.map.scenes.is_empty() {ui.label("Add a scene heading to see appearances.");}
                    else if state.rows.is_empty() {ui.label("No entities match this type and filter.");}
                    else {jump=self.appearance_chart(ui,&state,height-32.0);}
                }
            });
            ui.separator();
            if let Some(error)=&state.error {ui.add(egui::Label::new(RichText::new(error.replace('\n'," ")).color(Color32::from_rgb(220,90,85))).truncate()).on_hover_text(error);}
            if !state.manager {
                ui.horizontal(|ui| {
                    ui.label(format!("{} entities · {} scenes",state.rows.len(),state.map.scenes.len()));
                    let r=ui.add(egui::Slider::new(&mut state.zoom,0.5..=4.0).text("Timeline zoom").show_value(false));
                    self.control_rects.insert("Appearance Zoom".into(),r.rect);
                });
                ui.label(RichText::new("Scene widths follow page length. Hover for details; click a scene to open it. Gray scenes are omitted.").small());
            }
        });
        self.control_rects
            .insert("Appearance Map Window".into(), modal.response.rect);
        close |= modal.should_close();
        if let Some(id) = jump {
            self.all_selected = false;
            if let Some((paragraph, _, _)) = self.active_selection.take() {
                let text_id = egui::Id::unique(("paragraph", paragraph));
                if let Some(mut edit) = egui::text_edit::TextEditState::load(ctx, text_id) {
                    if let Some(range) = edit.cursor.char_range() {
                        edit.cursor
                            .set_char_range(Some(egui::text::CCursorRange::one(range.primary)));
                    }
                    edit.store(ctx, text_id);
                }
            }
            self.view = View::Pages;
            self.select(id);
            close = true;
        }
        if !close {
            self.appearance_map = Some(state);
        }
    }
    fn appearance_chart(
        &mut self,
        ui: &mut egui::Ui,
        state: &AppearanceMap,
        height: f32,
    ) -> Option<Id> {
        let palette = self.palette();
        let mut jump = None;
        let label_width = 190.0;
        let total_width = 80.0;
        let row_height = 25.0;
        let header = 27.0;
        let available = (ui.available_width() - label_width - total_width - 12.0).max(200.0);
        let total: f32 = state
            .map
            .scenes
            .iter()
            .map(|s| s.eighths.max(1) as f32)
            .sum();
        let mut edges = vec![0.0_f32];
        for scene in &state.map.scenes {
            edges.push(
                edges.last().copied().unwrap_or(0.0)
                    + (available * scene.eighths.max(1) as f32 / total).max(3.0) * state.zoom,
            );
        }
        let timeline = edges.last().copied().unwrap_or(available);
        egui::ScrollArea::both()
            .id_salt("appearance-timeline")
            .max_height(height)
            .auto_shrink([false, false])
            .show_viewport(ui, |ui, viewport| {
                let (rect, _) = ui.allocate_exact_size(
                    Vec2::new(
                        label_width + timeline + total_width,
                        header + row_height * state.rows.len() as f32,
                    ),
                    Sense::hover(),
                );
                let painter = ui.painter().with_clip_rect(ui.clip_rect());
                let first = ((viewport.min.y - header).max(0.0) / row_height).floor() as usize;
                let last = ((viewport.max.y - header).max(0.0) / row_height).ceil() as usize + 1;
                let first_scene = edges
                    .partition_point(|x| *x + label_width < viewport.min.x)
                    .saturating_sub(1);
                let last_scene = edges
                    .partition_point(|x| *x + label_width <= viewport.max.x)
                    .min(state.map.scenes.len());
                let body_clip = Rect::from_min_max(
                    egui::pos2(ui.clip_rect().left(), ui.clip_rect().top() + header),
                    ui.clip_rect().max,
                );
                let body_painter = painter.with_clip_rect(body_clip);
                for row in first..last.min(state.rows.len()) {
                    let entity = &state.map.entities[state.rows[row]];
                    let y = rect.top() + header + row as f32 * row_height;
                    let rr = Rect::from_min_size(
                        egui::pos2(rect.left(), y),
                        Vec2::new(rect.width(), row_height),
                    );
                    self.control_rects
                        .insert(format!("Appearance Row {row}"), rr);
                    body_painter.rect_filled(
                        rr,
                        0,
                        palette.chrome.lerp_to_gamma(color(entity.color), 0.08),
                    );
                    body_painter
                        .with_clip_rect(body_clip.intersect(Rect::from_min_size(
                            rr.min,
                            Vec2::new(label_width - 5.0, row_height),
                        )))
                        .text(
                            rr.left_center() + Vec2::new(5.0, 0.0),
                            Align2::LEFT_CENTER,
                            &entity.name,
                            FontId::proportional(12.0),
                            palette.ink,
                        );
                    body_painter.text(
                        egui::pos2(
                            rect.left() + label_width + timeline + total_width - 6.0,
                            y + row_height / 2.0,
                        ),
                        Align2::RIGHT_CENTER,
                        analysis::page_length(entity.eighths),
                        FontId::proportional(11.0),
                        palette.ink,
                    );
                    for scene_index in first_scene..last_scene {
                        let scene = &state.map.scenes[scene_index];
                        let cell = Rect::from_min_max(
                            egui::pos2(rect.left() + label_width + edges[scene_index], y),
                            egui::pos2(
                                rect.left() + label_width + edges[scene_index + 1],
                                y + row_height,
                            ),
                        );
                        if scene.omitted {
                            body_painter.rect_filled(cell, 0, palette.line);
                        } else if entity.scenes.binary_search(&scene_index).is_ok() {
                            body_painter.rect_filled(
                                cell.shrink2(Vec2::new(0.5, 1.0)),
                                0,
                                color(entity.color),
                            );
                        }
                        body_painter.line_segment(
                            [cell.left_top(), cell.left_bottom()],
                            Stroke::new(1.0, palette.line),
                        );
                        let hit = cell.intersect(body_clip);
                        if !hit.is_positive() {
                            continue;
                        }
                        let response = ui.interact(
                            hit,
                            egui::Id::unique(("appearance-cell", row, scene_index)),
                            Sense::click(),
                        );
                        self.control_rects
                            .insert(format!("Appearance Cell {row} {scene_index}"), hit);
                        if response.hovered() {
                            body_painter.rect_stroke(
                                cell.shrink(1.0),
                                0,
                                Stroke::new(1.5, palette.ink),
                                egui::StrokeKind::Inside,
                            );
                        }
                        if response.clicked() {
                            jump = Some(scene.id);
                        }
                        response.on_hover_ui(|ui| {
                            ui.strong(format!(
                                "Scene {} · {} pages{}",
                                scene.number,
                                analysis::page_length(scene.eighths),
                                if scene.omitted { " · OMITTED" } else { "" }
                            ));
                            ui.label(&scene.heading);
                            for entity in state
                                .rows
                                .iter()
                                .map(|i| &state.map.entities[*i])
                                .filter(|e| e.scenes.binary_search(&scene_index).is_ok())
                                .take(32)
                            {
                                ui.horizontal(|ui| {
                                    let (swatch, _) =
                                        ui.allocate_exact_size(Vec2::splat(9.0), Sense::hover());
                                    ui.painter().rect_filled(swatch, 1, color(entity.color));
                                    ui.label(&entity.name);
                                });
                            }
                        });
                    }
                    body_painter.line_segment(
                        [rr.left_bottom(), rr.right_bottom()],
                        Stroke::new(1.0, palette.line),
                    );
                }
                let top = rect.top() + viewport.min.y;
                let head = Rect::from_min_size(
                    egui::pos2(rect.left(), top),
                    Vec2::new(rect.width(), header),
                );
                painter.rect_filled(head, 0, palette.chrome);
                painter.text(
                    head.left_center() + Vec2::new(5.0, 0.0),
                    Align2::LEFT_CENTER,
                    "ENTITIES",
                    FontId::proportional(11.0),
                    palette.ink,
                );
                painter.text(
                    head.right_center() - Vec2::new(6.0, 0.0),
                    Align2::RIGHT_CENTER,
                    "PAGES",
                    FontId::proportional(11.0),
                    palette.ink,
                );
                let mut label_end = f32::NEG_INFINITY;
                let scene_painter = painter.with_clip_rect(head.intersect(Rect::from_min_max(
                    egui::pos2(rect.left() + label_width, top),
                    egui::pos2(rect.left() + label_width + timeline, top + header),
                )));
                for (i, edge) in edges.iter().enumerate().take(last_scene).skip(first_scene) {
                    let scene = &state.map.scenes[i];
                    let x = rect.left() + label_width + edge;
                    painter.line_segment(
                        [egui::pos2(x, top), egui::pos2(x, top + header)],
                        Stroke::new(1.0, palette.line),
                    );
                    let w = scene.number.chars().count() as f32 * 7.0;
                    if x >= label_end {
                        scene_painter.text(
                            egui::pos2(x + 3.0, top + header / 2.0),
                            Align2::LEFT_CENTER,
                            &scene.number,
                            document_display_font(
                                &self.session.document,
                                10.0,
                                &Default::default(),
                            ),
                            palette.muted,
                        );
                        label_end = x + w + 12.0;
                    }
                }
                painter.line_segment(
                    [head.left_bottom(), head.right_bottom()],
                    Stroke::new(1.0, palette.line),
                );
            });
        jump
    }
    fn appearance_type_editor(&mut self, ui: &mut egui::Ui, state: &mut AppearanceMap) {
        ui.strong("Custom Entity Types");
        ui.label("Capture the entity name in the first group, e.g. @([A-Za-z]+). Flags: g (all matches), i, m, s.");
        let mut remove = None;
        let mut edit = None;
        egui::ScrollArea::vertical()
            .id_salt("appearance-patterns")
            .max_height(100.0)
            .show(ui, |ui| {
                if state.patterns.is_empty() {
                    ui.label("No custom types yet.");
                }
                for (i, p) in state.patterns.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add_sized([130.0, 22.0], egui::Label::new(&p.name).truncate())
                            .on_hover_text(&p.name);
                        let width = (ui.available_width() - 150.0).max(100.0);
                        ui.add_sized(
                            [width, 22.0],
                            egui::Label::new(RichText::new(&p.pattern).weak()).truncate(),
                        )
                        .on_hover_text(&p.pattern);
                        if ui.small_button("Edit").clicked() {
                            edit = Some(i);
                        }
                        if ui.small_button("Delete").clicked() {
                            remove = Some(i);
                        }
                    });
                }
            });
        if let Some(i) = remove {
            state.patterns.remove(i);
            state.editing = None;
        }
        if let Some(i) = edit {
            state.draft = state.patterns[i].clone();
            state.editing = Some(i);
        }
        for (label, value) in [
            ("Type name", &mut state.draft.name),
            ("Pattern", &mut state.draft.pattern),
            ("Flags", &mut state.draft.flags),
            ("Description", &mut state.draft.description),
        ] {
            ui.horizontal(|ui| {
                ui.add_sized([95.0, 20.0], egui::Label::new(label));
                let r = ui.add(
                    egui::TextEdit::singleline(value)
                        .desired_width((ui.available_width() - 10.0).max(100.0)),
                );
                self.control_rects
                    .insert(format!("Appearance {label}"), r.rect);
            });
        }
        ui.horizontal(|ui| {
            let r = ui.button(if state.editing.is_some() {
                "Update Type"
            } else {
                "Add Type"
            });
            self.control_rects
                .insert("Add Appearance Type".into(), r.rect);
            if r.clicked() {
                let mut candidate = state.patterns.clone();
                let mut draft = state.draft.clone();
                draft.name = draft.name.trim().into();
                if let Some(i) = state.editing {
                    candidate[i] = draft;
                } else {
                    candidate.push(draft);
                }
                match analysis::validate_patterns(&candidate) {
                    Ok(()) => {
                        state.patterns = candidate;
                        state.draft = Pattern {
                            flags: "g".into(),
                            ..Default::default()
                        };
                        state.editing = None;
                        state.error = None;
                    }
                    Err(e) => state.error = Some(e),
                }
            }
            let r = ui.button("Apply Types");
            self.control_rects
                .insert("Apply Appearance Types".into(), r.rect);
            if r.clicked() {
                match analysis::validate_patterns(&state.patterns) {
                    Ok(()) => {
                        self.appearance_patterns = state.patterns.clone();
                        state.manager = false;
                        state.refresh(self);
                    }
                    Err(e) => state.error = Some(e),
                }
            }
            let r = ui.button("Cancel");
            self.control_rects
                .insert("Cancel Appearance Types".into(), r.rect);
            if r.clicked() {
                state.manager = false;
                state.error = None;
            }
        });
    }
}
