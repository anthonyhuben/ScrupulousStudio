use crate::theme::Palette;
use crate::*;
use egui::{Align2, Color32, Rect, Stroke, TextureHandle, TextureOptions, pos2, vec2};
use scrupulous_studio_doc::{
    MAX_PITCH_DECK_OVERLAYS, PitchDeck, PitchDeckBounds, PitchDeckImage, PitchDeckLayout,
    PitchDeckObject, PitchDeckObjectKind, PitchDeckOverlay, PitchDeckOverlayKind, PitchDeckSlide,
    PitchDeckSlideKind, PitchDeckTextAlign, PitchDeckTextField, PitchDeckTextRun, PitchDeckTheme,
};
use scrupulous_studio_engine::PitchDeckEdit;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

mod canvas;
mod effects;
mod formatting;
mod objects;
mod presenter;
use canvas::{ASPECT, composition};
use formatting::TextSelection;

const LAYOUTS: [PitchDeckLayout; 7] = [
    PitchDeckLayout::Split,
    PitchDeckLayout::ImageLeft,
    PitchDeckLayout::FullBleed,
    PitchDeckLayout::TitleCard,
    PitchDeckLayout::TextOnly,
    PitchDeckLayout::CenteredText,
    PitchDeckLayout::Blank,
];
const MAX_CACHED_TEXTURES: usize = 32;
const MAX_CACHED_TEXTURE_BYTES: usize = 64 * 1024 * 1024;

#[derive(Default)]
pub(crate) struct PitchDeckState {
    textures: HashMap<(Id, bool, bool), CachedImage>,
    pub(crate) presenting: bool,
    pub(crate) active_slide: Option<Id>,
    overview: bool,
    blank_screen: Option<Color32>,
    presenter_view: bool,
    presentation_started: Option<f64>,
    dragging_slide: Option<Id>,
    reveal_slide: bool,
    sorter: bool,
    notes: bool,
    design: Option<bool>,
    effects_open: bool,
    selected_effect: Option<(Id, PitchDeckOverlayKind)>,
    text_selection: Option<TextSelection>,
    restore_text_selection: bool,
    format_toolbar: Option<Rect>,
    format_popup: Option<Rect>,
    active_object: Option<Id>,
    editing_object: bool,
    focus_object_text: bool,
    object_gesture: Option<objects::ObjectGesture>,
}

struct CachedImage {
    fingerprint: u64,
    generation: u64,
    last_used: u64,
    bytes: usize,
    texture: Option<TextureHandle>,
}

impl PitchDeckState {
    fn prune_textures(&mut self) {
        let mut bytes = self
            .textures
            .values()
            .map(|image| image.bytes)
            .sum::<usize>();
        while self.textures.len() > MAX_CACHED_TEXTURES || bytes > MAX_CACHED_TEXTURE_BYTES {
            let Some(key) = self
                .textures
                .iter()
                .min_by_key(|(_, image)| image.last_used)
                .map(|(key, _)| *key)
            else {
                break;
            };
            if let Some(image) = self.textures.remove(&key) {
                bytes = bytes.saturating_sub(image.bytes);
            }
        }
        if self.textures.capacity() > self.textures.len().saturating_mul(4).max(64) {
            self.textures.shrink_to_fit();
        }
    }

    fn select(&mut self, slide: Option<Id>) {
        if self.active_slide != slide {
            self.active_slide = slide;
            self.select_object(None);
            self.text_selection = None;
            self.reveal_slide = true;
        }
    }

    fn selected_index(&self, slides: &[PitchDeckSlide]) -> Option<usize> {
        self.active_slide
            .and_then(|id| slides.iter().position(|slide| slide.id == id))
            .or_else(|| (!slides.is_empty()).then_some(0))
    }

    fn start_presentation(&mut self, slide: Id) {
        self.select(Some(slide));
        self.select_object(None);
        self.overview = false;
        self.blank_screen = None;
        self.presenter_view = false;
        self.presentation_started = None;
        self.text_selection = None;
        self.presenting = true;
    }

    fn stop_presentation(&mut self) {
        self.presenting = false;
        self.overview = false;
        self.blank_screen = None;
        self.presenter_view = false;
        self.presentation_started = None;
        self.reveal_slide = true;
    }

    fn design_open(&self, width: f32) -> bool {
        self.design.unwrap_or(width >= 820.0)
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_image(
        &mut self,
        painter: &egui::Painter,
        slide: Id,
        background: bool,
        image: &PitchDeckImage,
        frame: Rect,
        small: bool,
        generation: u64,
    ) {
        let ctx = painter.ctx();
        let entry = self
            .textures
            .entry((slide, background, small))
            .or_insert(CachedImage {
                fingerprint: 0,
                generation: u64::MAX,
                last_used: 0,
                bytes: 0,
                texture: None,
            });
        entry.last_used = ctx.cumulative_frame_nr();
        if entry.generation != generation {
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            image.data.hash(&mut hasher);
            let fingerprint = hasher.finish();
            if entry.generation == u64::MAX || entry.fingerprint != fingerprint {
                let cached = image::load_from_memory(&image.data).ok().map(|decoded| {
                    let limit = if small { 512 } else { 2048 };
                    let pixels = if decoded.width().max(decoded.height()) > limit {
                        decoded.thumbnail(limit, limit).to_rgba8()
                    } else {
                        decoded.to_rgba8()
                    };
                    let bytes = pixels.as_raw().len();
                    let texture = ctx.load_texture(
                        format!("pitch-deck-{slide}-{background}-{small}"),
                        egui::ColorImage::from_rgba_unmultiplied(
                            [pixels.width() as usize, pixels.height() as usize],
                            pixels.as_raw(),
                        ),
                        TextureOptions::LINEAR,
                    );
                    (texture, bytes)
                });
                if let Some((texture, bytes)) = cached {
                    entry.texture = Some(texture);
                    entry.bytes = bytes;
                } else {
                    entry.texture = None;
                    entry.bytes = 0;
                }
            }
            entry.generation = generation;
            entry.fingerprint = fingerprint;
        }
        if let Some(texture) = &entry.texture {
            painter.image(
                texture.id(),
                frame,
                image_rect(texture, frame, image),
                Color32::WHITE.gamma_multiply(image.opacity),
            );
        }
    }
}

enum DeckAction {
    Add {
        after: Option<Id>,
        layout: Option<PitchDeckLayout>,
    },
    Edit(PitchDeckEdit),
    File(FileAction),
    EndTyping,
}

struct DeckWorkspace<'a> {
    deck: &'a PitchDeck,
    document: Id,
    generation: u64,
    state: &'a mut PitchDeckState,
    controls: &'a mut ControlRects,
    palette: Palette,
    actions: Vec<DeckAction>,
}

impl ScriptApp {
    fn deck_edit(&mut self, edit: PitchDeckEdit) {
        let deck = self.session.document.pitch_deck.as_ref();
        let selected = match edit {
            PitchDeckEdit::Duplicate { .. } => deck.map(|deck| deck.next_id),
            PitchDeckEdit::Delete { slide }
                if self.pitch_deck_state.active_slide == Some(slide) =>
            {
                deck.and_then(|deck| {
                    let i = deck.slides.iter().position(|entry| entry.id == slide)?;
                    deck.slides
                        .get(i + 1)
                        .or_else(|| i.checked_sub(1).and_then(|index| deck.slides.get(index)))
                        .map(|entry| entry.id)
                })
            }
            PitchDeckEdit::Move { slide, .. } => Some(slide),
            _ => self.pitch_deck_state.active_slide,
        };
        let new_object = match edit {
            PitchDeckEdit::AddObject { kind, .. } => {
                deck.map(|deck| (deck.next_id, kind == PitchDeckObjectKind::TextBox))
            }
            PitchDeckEdit::DuplicateObject { .. } => deck.map(|deck| (deck.next_id, false)),
            _ => None,
        };
        let bounds_changed = matches!(edit, PitchDeckEdit::SetObjectBounds { .. });
        let generation = self.session.generation;
        self.command(Command::EditPitchDeck { edit });
        self.pitch_deck_state.select(selected);
        if bounds_changed {
            self.pitch_deck_state.object_gesture = None;
        }
        if generation != self.session.generation
            && let Some((id, edit_text)) = new_object
        {
            if edit_text {
                self.pitch_deck_state.edit_object_text(id);
            } else {
                self.pitch_deck_state.select_object(Some(id));
            }
        }
    }

    // A slide and its chosen layout enter history together.
    fn add_deck_slide(&mut self, after: Option<Id>, layout: Option<PitchDeckLayout>) {
        let Some(deck) = &self.session.document.pitch_deck else {
            return;
        };
        let id = deck.next_id;
        let insert = if layout.is_some() {
            PitchDeckEdit::AddPanel { after }
        } else {
            PitchDeckEdit::AddStructureBeat { after }
        };
        if let Some(layout) = layout.filter(|layout| *layout != PitchDeckLayout::default()) {
            self.command_batch(vec![
                Command::EditPitchDeck { edit: insert },
                Command::EditPitchDeck {
                    edit: PitchDeckEdit::SetLayout { slide: id, layout },
                },
            ]);
        } else {
            self.command(Command::EditPitchDeck { edit: insert });
        }
        if self
            .session
            .document
            .pitch_deck
            .as_ref()
            .is_some_and(|deck| deck.next_id != id)
        {
            self.pitch_deck_state.select(Some(id));
        }
    }

    pub(crate) fn pitch_deck_toolbar(&mut self, ui: &mut egui::Ui) {
        use crate::icons::Icon;

        let blocked = self.close_dialog.is_some() || self.writer_preferences_open;
        let palette = self.palette();
        crate::theme::apply_workspace_accent(ui.visuals_mut(), palette);
        let width = ui.available_width();
        let presenting = self.pitch_deck_state.presenting;
        let row_height = 46.0;
        let step = 34.0;
        let gap = 10.0;
        let format_width = (formatting::BUTTONS.len() as f32 + 1.0) * step - 2.0;
        let tools_width = 8.0 * step + 3.0 * gap + format_width;
        let compact = !presenting && width < 760.0;
        let wrap_format = compact && width < tools_width + 20.0;
        let rows = if wrap_format {
            3.0
        } else if compact {
            2.0
        } else {
            1.0
        };
        self.pitch_deck_state.format_toolbar = None;
        self.pitch_deck_state.format_popup = None;

        ui.add_enabled_ui(!blocked, |ui| {
            let (bar, _) =
                ui.allocate_exact_size(vec2(width, rows * row_height), egui::Sense::hover());
            self.control_rects.insert("Pitch Deck Toolbar".into(), bar);
            ui.painter()
                .hline(bar.x_range(), bar.bottom(), Stroke::new(1.0, palette.line));

            let button = |x, y| Rect::from_min_size(pos2(x, y + 5.0), vec2(32.0, 36.0));
            let left = bar.left() + 10.0;
            let top = bar.top();
            if presenting {
                let exit = self.workspace_toolbar_button(
                    ui,
                    button(left, top),
                    "Back to editing · Esc",
                    Icon::Close,
                    true,
                    false,
                );
                if exit.clicked() {
                    self.pitch_deck_state.stop_presentation();
                }
                return;
            }

            let views_rect = Rect::from_min_size(button(left, top).min, vec2(44.0, 36.0));
            let views =
                self.workspace_toolbar_button(ui, views_rect, "Views", Icon::Views, true, false);
            egui::Popup::menu(&views).show(|ui| {
                for (label, view) in [
                    ("Pitch Deck", View::Pages),
                    ("Projects", View::Projects),
                    (
                        crate::transcription_library::MODE_NAME,
                        View::TranscriptionLibrary,
                    ),
                    ("Home", View::Home),
                ] {
                    if ui.selectable_label(self.view == view, label).clicked() {
                        self.run_menu_action(MenuAction::View(view), ui.ctx());
                        ui.close();
                    }
                }
            });
            let open = self.workspace_toolbar_button(
                ui,
                button(left + 46.0, top),
                "Open…",
                Icon::Open,
                true,
                false,
            );
            if open.clicked() {
                self.file_action = Some(FileAction::Open);
            }
            let save = self.workspace_toolbar_button(
                ui,
                button(left + 46.0 + step, top),
                "Save",
                Icon::Save,
                true,
                false,
            );
            if save.clicked() {
                self.file_action = Some(FileAction::Save);
            }

            let right = bar.right() - 10.0 - 3.0 * step + 2.0;
            let settings = self.workspace_toolbar_button(
                ui,
                button(right, top),
                "Deck Settings",
                Icon::WriterPreferences,
                true,
                false,
            );
            egui::Popup::menu(&settings).show(|ui| self.pitch_deck_settings(ui));
            for (index, (label, icon, action)) in [
                ("Undo", Icon::Undo, MenuAction::Undo),
                ("Redo", Icon::Redo, MenuAction::Redo),
            ]
            .into_iter()
            .enumerate()
            {
                let rect = button(right + (index + 1) as f32 * step, top);
                let enabled = self.menu_action_state(action, ui.ctx()).enabled;
                let response = self.workspace_toolbar_button(ui, rect, label, icon, enabled, false);
                self.control_rects
                    .insert(format!("Pitch Deck {label}"), rect);
                if response.clicked() {
                    self.run_menu_action(action, ui.ctx());
                }
            }

            let tool_left = if compact {
                left
            } else {
                bar.center().x - tools_width / 2.0
            };
            let tool_top = if compact { top + row_height } else { top };
            let insert = |index| button(tool_left + index * step, tool_top);
            let view_left = tool_left + 4.0 * step + gap;
            let view_tool = |index| button(view_left + index * step, tool_top);
            let present_left = view_left + 3.0 * step + gap;
            let format_left = if wrap_format {
                left
            } else {
                present_left + step + gap
            };
            let format_top = if wrap_format {
                tool_top + row_height
            } else {
                tool_top
            };
            for x in [view_left, present_left, format_left] {
                if x == left {
                    continue;
                }
                ui.painter().line_segment(
                    [
                        pos2(x - 6.0, tool_top + 13.0),
                        pos2(x - 6.0, tool_top + 33.0),
                    ],
                    Stroke::new(0.8, palette.line.gamma_multiply(0.65)),
                );
            }

            let active = self.session.document.pitch_deck.as_ref().and_then(|deck| {
                self.pitch_deck_state
                    .selected_index(&deck.slides)
                    .map(|i| deck.slides[i].id)
            });
            let add = self.workspace_toolbar_button(
                ui,
                insert(0.0),
                "New Slide",
                Icon::Plus,
                true,
                false,
            );
            self.control_rects
                .insert("Pitch Deck Add Panel".into(), add.rect);
            if add.clicked() {
                self.add_deck_slide(active, Some(PitchDeckLayout::Split));
            }
            let layouts = self.workspace_toolbar_button(
                ui,
                insert(1.0),
                "New Slide Layouts",
                Icon::SplitHorizontal,
                true,
                false,
            );
            self.control_rects
                .insert("Pitch Deck New Slide Layouts".into(), layouts.rect);
            egui::Popup::menu(&layouts).show(|ui| {
                ui.strong("New slide with layout");
                if let Some(layout) =
                    layout_gallery(ui, palette, None, 258.0, &mut self.control_rects)
                {
                    self.add_deck_slide(active, Some(layout));
                    ui.close();
                }
            });
            let beat = self.workspace_toolbar_button(
                ui,
                insert(2.0),
                "Add Structure Beat",
                Icon::SlideBeat,
                true,
                false,
            );
            self.control_rects
                .insert("Pitch Deck Add Structure Beat".into(), beat.rect);
            if beat.clicked() {
                self.add_deck_slide(active, None);
            }

            let sorting = self.pitch_deck_state.sorter;
            let objects = self.workspace_toolbar_button(
                ui,
                insert(3.0),
                "Insert Object",
                Icon::Rectangle,
                active.is_some() && !sorting,
                false,
            );
            self.control_rects
                .insert("Pitch Deck Insert Object".into(), objects.rect);
            egui::Popup::menu(&objects).show(|ui| {
                if let Some(slide) = active {
                    ui.strong("Insert on slide");
                    for kind in objects::KINDS {
                        let label = objects::kind_name(kind);
                        let button = ui.button(label);
                        self.control_rects
                            .insert(format!("Pitch Deck Insert {label}"), button.rect);
                        if button.clicked() {
                            self.deck_edit(PitchDeckEdit::AddObject { slide, kind });
                            ui.close();
                        }
                    }
                }
            });
            let sorter = self.workspace_toolbar_button(
                ui,
                view_tool(0.0),
                "Slide Sorter",
                Icon::SlideSorter,
                true,
                sorting,
            );
            self.control_rects
                .insert("Pitch Deck Sorter".into(), sorter.rect);
            if sorter.clicked() {
                self.pitch_deck_state.sorter = !sorting;
                self.pitch_deck_state.select_object(None);
                self.pitch_deck_state.text_selection = None;
                self.pitch_deck_state.dragging_slide = None;
                self.pitch_deck_state.reveal_slide = true;
            }
            let notes = self.workspace_toolbar_button(
                ui,
                view_tool(1.0),
                "Speaker Notes",
                Icon::OutlineList,
                !sorting,
                !sorting && self.pitch_deck_state.notes,
            );
            self.control_rects
                .insert("Pitch Deck Notes".into(), notes.rect);
            if notes.clicked() {
                self.pitch_deck_state.notes = !self.pitch_deck_state.notes;
            }
            let design = self.pitch_deck_state.design_open(width);
            let design_button = self.workspace_toolbar_button(
                ui,
                view_tool(2.0),
                "Slide Design",
                Icon::Inspector,
                !sorting,
                !sorting && design,
            );
            self.control_rects
                .insert("Pitch Deck Design".into(), design_button.rect);
            if design_button.clicked() {
                self.pitch_deck_state.design = Some(!design);
            }

            let present = self.workspace_toolbar_button(
                ui,
                button(present_left, tool_top),
                "Present from selected slide · F5",
                Icon::Present,
                active.is_some(),
                false,
            );
            self.control_rects
                .insert("Pitch Deck Present".into(), present.rect);
            if present.clicked()
                && let Some(slide) = active
            {
                self.pitch_deck_state.start_presentation(slide);
            }
            let group = Rect::from_min_size(
                button(format_left, format_top).min,
                vec2(format_width, 36.0),
            );
            self.pitch_deck_format_toolbar(ui, group, step);
        });
    }

    fn pitch_deck_settings(&mut self, ui: &mut egui::Ui) {
        let theme = self
            .session
            .document
            .pitch_deck
            .as_ref()
            .map(|deck| deck.theme);
        ui.set_min_width(220.0);
        ui.strong("Deck name");
        let mut page = self.session.document.title_page.clone();
        let response = ui.add(
            egui::TextEdit::singleline(&mut page.title)
                .id_salt(("pitch-deck-name", self.active_document))
                .hint_text("Pitch deck name")
                .desired_width(220.0),
        );
        self.control_rects
            .insert("Pitch Deck Title".into(), response.rect);
        if response.changed() {
            self.command(Command::SetTitle {
                title: page,
                include: false,
            });
        }
        ui.separator();
        ui.strong("Theme");
        ui.label(RichText::new("Applies a background color to every slide.").small());
        for choice in [
            PitchDeckTheme::Midnight,
            PitchDeckTheme::Editorial,
            PitchDeckTheme::Ocean,
            PitchDeckTheme::Ember,
        ] {
            if ui
                .selectable_label(theme == Some(choice), theme_name(choice))
                .clicked()
            {
                self.deck_edit(PitchDeckEdit::SetTheme { theme: choice });
                ui.close();
            }
        }
        if let Some(slide) = self.session.document.pitch_deck.as_ref().and_then(|deck| {
            self.pitch_deck_state
                .selected_index(&deck.slides)
                .map(|i| deck.slides[i].id)
        }) && ui.button("Open Presenter View").clicked()
        {
            self.pitch_deck_state.start_presentation(slide);
            self.pitch_deck_state.presenter_view = true;
            ui.close();
        }
        if let Some(first) = self
            .session
            .document
            .pitch_deck
            .as_ref()
            .and_then(|deck| deck.slides.first())
            && ui.button("Present from beginning").clicked()
        {
            self.pitch_deck_state.start_presentation(first.id);
            ui.close();
        }
    }

    pub(crate) fn pitch_deck_shortcuts(&mut self, ctx: &egui::Context) {
        if self.close_dialog.is_some() {
            return;
        }
        use egui::{Key, Modifiers};

        let command = Modifiers::COMMAND;
        for (mods, key, action) in [
            (command | Modifiers::SHIFT, Key::S, FileAction::SaveAs),
            (command, Key::S, FileAction::Save),
            (command, Key::O, FileAction::Open),
            (command, Key::W, FileAction::CloseDocument),
        ] {
            if ctx.input_mut(|i| i.consume_key(mods, key)) {
                self.file_action = Some(action);
                return;
            }
        }
        if matches!(self.view, View::Home | View::Projects) || self.pitch_deck_state.presenting {
            return;
        }
        if ctx.input_mut(|i| {
            i.consume_key(command | Modifiers::SHIFT, Key::Z) || i.consume_key(command, Key::Y)
        }) {
            self.session.redo();
            return;
        }
        if ctx.input_mut(|i| i.consume_key(command, Key::Z)) {
            self.session.undo();
            return;
        }
        if self.can_format_deck_text() {
            for (key, format) in [
                (Key::B, FormatAction::Bold),
                (Key::I, FormatAction::Italic),
                (Key::U, FormatAction::Underline),
            ] {
                if ctx.input_mut(|i| i.consume_key(command, key)) {
                    self.format_deck_selection(ctx, format);
                    return;
                }
            }
        }
        let Some(deck) = &self.session.document.pitch_deck else {
            return;
        };
        let index = self.pitch_deck_state.selected_index(&deck.slides);
        let slide = index.map(|i| deck.slides[i].id);
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5))
            && let Some(id) = slide
        {
            self.pitch_deck_state.start_presentation(id);
            return;
        }
        let focused_text = ctx
            .memory(|m| m.focused())
            .is_some_and(|id| egui::text_edit::TextEditState::load(ctx, id).is_some());
        if egui::Popup::is_any_open(ctx) {
            return;
        }
        let object = self.pitch_deck_state.active_object.and_then(|id| {
            let entry = deck.slides.get(index?)?;
            entry
                .object(id)
                .map(|object| (entry.id, object.id, object.bounds))
        });
        if object.is_some() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.pitch_deck_state.select_object(None);
            return;
        }
        if focused_text {
            return;
        }
        if let Some((slide, object, bounds)) = object {
            if ctx.input_mut(|i| i.consume_key(command, Key::D)) {
                self.deck_edit(PitchDeckEdit::DuplicateObject { slide, object });
                return;
            }
            if ctx.input_mut(|i| {
                i.consume_key(Modifiers::NONE, Key::Delete)
                    || i.consume_key(Modifiers::NONE, Key::Backspace)
            }) {
                self.deck_edit(PitchDeckEdit::DeleteObject { slide, object });
                return;
            }
            for (key, dx, dy) in [
                (Key::ArrowLeft, -0.01, 0.0),
                (Key::ArrowRight, 0.01, 0.0),
                (Key::ArrowUp, 0.0, -0.01),
                (Key::ArrowDown, 0.0, 0.01),
            ] {
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key)) {
                    self.deck_edit(PitchDeckEdit::SetObjectBounds {
                        slide,
                        object,
                        bounds: bounds.moved(dx, dy),
                    });
                    return;
                }
            }
        }
        if ctx.input_mut(|i| i.consume_key(command, Key::D))
            && let Some(slide) = slide
        {
            self.deck_edit(PitchDeckEdit::Duplicate { slide });
        } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete))
            && let Some(slide) = slide
        {
            self.deck_edit(PitchDeckEdit::Delete { slide });
        } else if let Some(index) = index {
            for (key, target) in [
                (Key::ArrowUp, index.checked_sub(1)),
                (Key::ArrowDown, Some(index + 1)),
                (Key::PageUp, index.checked_sub(1)),
                (Key::PageDown, Some(index + 1)),
            ] {
                if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, key))
                    && let Some(slide) = target.and_then(|i| deck.slides.get(i))
                {
                    self.pitch_deck_state.select(Some(slide.id));
                    break;
                }
            }
        }
    }

    pub(crate) fn pitch_deck_status(&mut self, ui: &mut egui::Ui) {
        let palette = self.palette();
        let (bar, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), 24.0), egui::Sense::hover());
        self.control_rects
            .insert("Pitch Deck Status Bar".into(), bar);
        ui.painter()
            .hline(bar.x_range(), bar.top(), Stroke::new(1.0, palette.line));
        let position = self
            .session
            .document
            .pitch_deck
            .as_ref()
            .map_or_else(String::new, |deck| {
                self.pitch_deck_state
                    .selected_index(&deck.slides)
                    .map_or_else(
                        || "No slides".into(),
                        |index| format!("Slide {} of {}", index + 1, deck.slides.len()),
                    )
            });
        let content = Rect::from_min_max(bar.min + vec2(10.0, 1.0), bar.max - vec2(40.0, 1.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(content), |ui| {
            ui.style_mut().override_font_id = Some(egui::FontId::proportional(10.0));
            ui.horizontal(|ui| {
                ui.label(position);
                ui.separator();
                ui.label(if self.session.dirty() {
                    "Unsaved changes"
                } else if self.session.path.is_none() && self.library_path.is_none() {
                    "Not saved"
                } else {
                    "Saved"
                });
            });
        });
        self.appearance_status_button(
            ui,
            Rect::from_min_size(pos2(bar.right() - 30.0, bar.top() + 1.0), vec2(24.0, 22.0)),
        );
    }

    pub(crate) fn pitch_deck(&mut self, ui: &mut egui::Ui) {
        let palette = self.palette();
        crate::theme::apply_workspace_accent(ui.visuals_mut(), palette);
        let Some(deck) = &self.session.document.pitch_deck else {
            return;
        };
        let state = &mut self.pitch_deck_state;
        let selected = state
            .selected_index(&deck.slides)
            .map(|i| deck.slides[i].id);
        state.select(selected);
        let mut editor = DeckWorkspace {
            deck,
            document: self.active_document,
            generation: self.session.generation,
            state,
            controls: &mut self.control_rects,
            palette,
            actions: Vec::new(),
        };
        if editor.state.presenting {
            editor.present(ui);
        } else if deck.slides.is_empty() {
            editor.empty(ui);
        } else if editor.state.sorter {
            editor.sorter(ui, false);
        } else {
            editor.normal(ui);
        }

        if std::mem::take(&mut editor.state.restore_text_selection)
            && let Some(selection) = &editor.state.text_selection
        {
            selection.restore(ui.ctx());
        }
        editor.state.prune_textures();

        for action in editor.actions {
            match action {
                DeckAction::Add { after, layout } => self.add_deck_slide(after, layout),
                DeckAction::Edit(edit) => self.deck_edit(edit),
                DeckAction::File(action) => self.file_action = Some(action),
                DeckAction::EndTyping => self.session.end_typing_group(),
            }
        }
    }
}

impl DeckWorkspace<'_> {
    fn edit(&mut self, edit: PitchDeckEdit) {
        self.actions.push(DeckAction::Edit(edit));
    }

    fn empty(&mut self, ui: &mut egui::Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.22);
            ui.heading("Start your pitch deck");
            ui.label("Add a slide for your pitch, or a Structure Beat to divide it into sections.");
            ui.add_space(12.0);
            if ui.button("+ New Slide").clicked() {
                self.actions.push(DeckAction::Add {
                    after: None,
                    layout: Some(PitchDeckLayout::Split),
                });
            }
            if ui.button("+ Structure Beat").clicked() {
                self.actions.push(DeckAction::Add {
                    after: None,
                    layout: None,
                });
            }
        });
    }

    fn normal(&mut self, ui: &mut egui::Ui) {
        let (area, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
        let rail_width = if area.width() >= 440.0 {
            (area.width() * 0.15).clamp(112.0, 212.0)
        } else {
            0.0
        };
        let design_open = self.state.design_open(area.width());
        let docked = area.width() >= 820.0 && design_open;
        let design_width = if docked {
            (area.width() * 0.21).clamp(220.0, 270.0)
        } else {
            0.0
        };
        if rail_width > 0.0 {
            let rail = Rect::from_min_size(area.min, vec2(rail_width, area.height()));
            self.rail(&mut deck_region(ui, ("deck-rail", self.document), rail));
        }
        let center = Rect::from_min_max(
            area.min + vec2(rail_width, 0.0),
            area.max - vec2(design_width, 0.0),
        );
        let Some(index) = self.state.selected_index(&self.deck.slides) else {
            return;
        };
        let slide = &self.deck.slides[index];
        if self
            .state
            .active_object
            .is_some_and(|id| slide.object(id).is_none())
        {
            self.state.select_object(None);
        }
        if ui.input(|i| !i.pointer.primary_down() && !i.pointer.primary_released()) {
            self.state.object_gesture = None;
        }
        self.editor(
            &mut deck_region(ui, ("deck-canvas", self.document), center),
            slide,
            index,
        );
        if docked {
            let region = Rect::from_min_max(pos2(center.right(), area.top()), area.max);
            self.design_panel(
                &mut deck_region(ui, ("deck-design", self.document), region),
                slide,
            );
        } else if design_open {
            let mut open = true;
            egui::Window::new("Slide Design")
                .id(egui::Id::unique((
                    "pitch-deck-floating-design",
                    self.document,
                )))
                .open(&mut open)
                .enabled(ui.is_enabled())
                .default_width(245.0)
                .default_height(355.0)
                .show(ui.ctx(), |ui| self.design_panel(ui, slide));
            if !open {
                self.state.design = Some(false);
            }
        }
    }

    fn rail(&mut self, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0.0, self.palette.chrome);
        ui.painter().vline(
            rect.right(),
            rect.y_range(),
            Stroke::new(1.0, self.palette.line),
        );
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            ui.strong("Slides");
            ui.label(
                RichText::new(self.deck.slides.len().to_string())
                    .small()
                    .color(self.palette.muted),
            );
        });
        ui.add_space(6.0);
        let slides = &self.deck.slides;
        egui::ScrollArea::vertical()
            .id_salt("slides")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.style_mut().spacing.scroll.floating = true;
                let width = (ui.available_width() - 20.0).max(1.0);
                let mut rows = Vec::with_capacity(slides.len());
                ui.vertical(|ui| {
                    for (i, slide) in slides.iter().enumerate() {
                        if slide.kind == PitchDeckSlideKind::StructureBeat {
                            ui.add_space(5.0);
                        }
                        ui.horizontal(|ui| {
                            ui.add_space(8.0);
                            rows.push(self.slide_card(ui, slide, i, width, false));
                        });
                    }
                });
                self.reorder(ui, &rows, false);
            });
    }

    fn editor(&mut self, ui: &mut egui::Ui, slide: &PitchDeckSlide, index: usize) {
        let area = ui.max_rect();
        let beat = slide.kind == PitchDeckSlideKind::StructureBeat;
        let header_height = 45.0;
        let notes_height = if self.state.notes {
            (area.height() * 0.27).clamp(70.0, 132.0)
        } else {
            0.0
        };
        let header = Rect::from_min_size(area.min, vec2(area.width(), header_height));
        let header_content = header.shrink2(vec2(12.0, 7.0));
        let mut controls = deck_region(ui, "slide-actions", header_content);
        controls.horizontal(|ui| {
            let label = if beat { "Structure Beat" } else { "Slide" };
            ui.strong(format!("{label} {}", index + 1));
            ui.separator();
            let prev = ui
                .add_enabled(index > 0, egui::Button::new("Prev"))
                .on_hover_text("Previous slide");
            if prev.clicked() {
                self.state.select(Some(self.deck.slides[index - 1].id));
            }
            let next = ui
                .add_enabled(
                    index + 1 < self.deck.slides.len(),
                    egui::Button::new("Next"),
                )
                .on_hover_text("Next slide");
            if next.clicked() {
                self.state.select(Some(self.deck.slides[index + 1].id));
            }
            ui.menu_button("Slide actions", |ui| self.slide_menu(ui, slide.id, index));
            if area.width() >= 510.0 {
                ui.label(
                    RichText::new("Click the slide to edit")
                        .small()
                        .color(self.palette.muted),
                );
            }
        });
        let canvas = Rect::from_min_max(
            pos2(area.left(), header.bottom()),
            pos2(area.right(), area.bottom() - notes_height),
        );
        let margin = if canvas.width() < 430.0 { 12.0 } else { 28.0 };
        let stage = canvas.shrink2(vec2(margin, 18.0));
        let width = stage.width().min(stage.height() * ASPECT).max(1.0);
        let rect = Rect::from_center_size(stage.center(), vec2(width, width / ASPECT));
        ui.painter().rect_filled(
            rect.translate(vec2(0.0, 4.0)).expand(1.0),
            3.0,
            Color32::from_black_alpha(36),
        );
        self.controls
            .insert(format!("Pitch Deck Slide Preview {}", slide.id), rect);
        self.paint_slide(ui, slide, rect, true, false);
        ui.painter().rect_stroke(
            rect,
            0.0,
            Stroke::new(1.0, self.palette.line),
            egui::StrokeKind::Outside,
        );
        if self.state.notes {
            let notes = Rect::from_min_max(pos2(area.left(), canvas.bottom()), area.max);
            self.notes(&mut deck_region(ui, "speaker-notes", notes), slide);
        }
    }

    fn notes(&mut self, ui: &mut egui::Ui, slide: &PitchDeckSlide) {
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0.0, self.palette.chrome);
        ui.painter().hline(
            area.x_range(),
            area.top(),
            Stroke::new(1.0, self.palette.line),
        );
        let mut inner = deck_region(ui, slide.id, area.shrink2(vec2(12.0, 7.0)));
        inner.horizontal(|ui| {
            ui.strong("Speaker notes");
            ui.label(
                RichText::new("Shown in Presenter View")
                    .small()
                    .color(self.palette.muted),
            );
        });
        let mut notes = slide.notes.clone();
        let response = egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut inner, |ui| {
                ui.add(
                    egui::TextEdit::multiline(&mut notes)
                        .id_salt("notes")
                        .desired_width(ui.available_width())
                        .desired_rows(2)
                        .hint_text("Add talking points for this slide…"),
                )
            })
            .inner;
        self.controls.insert(
            format!("Pitch Deck Slide Notes {}", slide.id),
            response.rect,
        );
        if response.gained_focus() {
            self.actions.push(DeckAction::EndTyping);
        }
        if response.changed() {
            self.edit(PitchDeckEdit::SetNotes {
                slide: slide.id,
                notes,
            });
        }
        if response.lost_focus() {
            self.actions.push(DeckAction::EndTyping);
        }
    }

    fn design_panel(&mut self, ui: &mut egui::Ui, slide: &PitchDeckSlide) {
        let rect = ui.max_rect();
        ui.painter().rect_filled(rect, 0.0, self.palette.chrome);
        ui.painter().vline(
            rect.left(),
            rect.y_range(),
            Stroke::new(1.0, self.palette.line),
        );
        let mut inner = deck_region(ui, slide.id, rect.shrink2(vec2(12.0, 9.0)));
        inner.strong("Slide design");
        inner.add_space(4.0);
        inner.horizontal(|ui| {
            let width = (ui.available_width() - ui.spacing().item_spacing.x) * 0.5;
            for (label, effects) in [("Slide", false), ("Effects", true)] {
                let response = ui.add_sized(
                    [width, 26.0],
                    egui::Button::selectable(self.state.effects_open == effects, label),
                );
                self.controls
                    .insert(format!("Pitch Deck Design {label}"), response.rect);
                if response.clicked() {
                    self.state.effects_open = effects;
                }
            }
        });
        inner.add_space(6.0);
        if self.state.effects_open {
            self.effect_settings(&mut inner, slide);
            egui::ScrollArea::vertical()
                .id_salt("effect-library")
                .auto_shrink([false, false])
                .show(&mut inner, |ui| self.effects_panel(ui, slide));
            return;
        }
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(&mut inner, |ui| {
                if let Some(object) = self.state.active_object.and_then(|id| slide.object(id)) {
                    self.object_design(ui, slide, object);
                }
                if !slide.objects.is_empty() {
                    ui.collapsing("Object layers", |ui| {
                        for object in slide.objects.iter().rev() {
                            let name = object
                                .text
                                .lines()
                                .next()
                                .filter(|text| !text.trim().is_empty())
                                .unwrap_or_else(|| objects::kind_name(object.kind));
                            if ui
                                .add(
                                    egui::Button::new(name)
                                        .selected(self.state.active_object == Some(object.id))
                                        .truncate(),
                                )
                                .clicked()
                            {
                                self.state.select_object(Some(object.id));
                            }
                        }
                    });
                    ui.separator();
                }
                if slide.kind == PitchDeckSlideKind::Panel {
                    ui.label(RichText::new("LAYOUT").small().color(self.palette.muted));
                    if let Some(layout) = layout_gallery(
                        ui,
                        self.palette,
                        Some(slide.layout),
                        ui.available_width() - 7.0,
                        self.controls,
                    ) {
                        self.edit(PitchDeckEdit::SetLayout {
                            slide: slide.id,
                            layout,
                        });
                    }
                    if composition(
                        Rect::from_min_size(egui::Pos2::ZERO, vec2(16.0, 9.0)),
                        slide.layout,
                        false,
                    )
                    .photo
                    .is_some()
                    {
                        ui.separator();
                        ui.strong("Photo");
                        self.image_tools(ui, slide, false);
                    } else if slide.photo.is_some() {
                        ui.label(
                            RichText::new("Photo hidden by this layout.")
                                .small()
                                .color(self.palette.muted),
                        );
                    }
                } else {
                    ui.label("Structure Beats mark sections of your pitch.");
                }
                ui.separator();
                ui.strong("Background");
                ui.horizontal(|ui| {
                    let mut color = slide.background_color;
                    let response = ui.color_edit_button_srgb(&mut color);
                    if response.changed() {
                        self.edit(PitchDeckEdit::SetBackgroundColor {
                            slide: slide.id,
                            color,
                        });
                    }
                    ui.label(if slide.background_image.is_some() {
                        "Replace with color"
                    } else {
                        "Slide color"
                    });
                });
                self.image_tools(ui, slide, true);
            });
    }

    fn effects_panel(&mut self, ui: &mut egui::Ui, slide: &PitchDeckSlide) {
        ui.label(
            RichText::new("Select a look to add it or edit its settings.")
                .small()
                .color(self.palette.muted),
        );
        let (lighting, finish) = PitchDeckOverlayKind::LIBRARY.split_at(4);
        for (section, kinds) in [("COLOR & LIGHT", lighting), ("FINISH & TEXTURE", finish)] {
            ui.add_space(7.0);
            ui.label(
                RichText::new(section)
                    .small()
                    .strong()
                    .color(self.palette.muted),
            );
            let gap = 7.0;
            let width = (ui.available_width() - gap) * 0.5;
            for row in kinds.chunks(2) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for &kind in row {
                        let applied = slide
                            .overlays
                            .iter()
                            .find(|effect| effect.kind == kind)
                            .copied();
                        let selected = applied.is_some()
                            && self.state.selected_effect == Some((slide.id, kind));
                        if self.effect_tile(ui, kind, width, applied, selected) {
                            if applied.is_none() {
                                self.edit(PitchDeckEdit::AddOverlay {
                                    slide: slide.id,
                                    kind,
                                });
                            }
                            self.state.selected_effect = Some((slide.id, kind));
                        }
                    }
                });
            }
        }
    }

    fn effect_tile(
        &mut self,
        ui: &mut egui::Ui,
        kind: PitchDeckOverlayKind,
        width: f32,
        applied: Option<PitchDeckOverlay>,
        selected: bool,
    ) -> bool {
        let preview_height = (width - 8.0) / ASPECT;
        let (tile, response) =
            ui.allocate_exact_size(vec2(width, preview_height + 28.0), egui::Sense::click());
        let name = kind.name();
        let action = if applied.is_some() { "Edit" } else { "Add" };
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::Button,
                true,
                selected,
                format!("{action} {name}"),
            )
        });
        self.controls
            .insert(format!("Pitch Deck {action} {name} Overlay"), tile);
        if ui.is_rect_visible(tile) {
            let active = response.hovered() || response.has_focus() || selected;
            let painter = ui.painter();
            let surface = self.palette.lane;
            painter.rect_filled(
                tile,
                7.0,
                if active {
                    surface.lerp_to_gamma(self.palette.selection, 0.27)
                } else {
                    surface
                },
            );
            let preview =
                Rect::from_min_size(tile.min + vec2(4.0, 4.0), vec2(width - 8.0, preview_height));
            if ui.is_rect_visible(preview) {
                effects::paint_preview(
                    painter,
                    preview,
                    applied.unwrap_or_else(|| PitchDeckOverlay::new(kind)),
                );
            }
            let label_y = tile.bottom() - 11.0;
            painter.text(
                pos2(tile.left() + 8.0, label_y),
                Align2::LEFT_CENTER,
                name,
                egui::FontId::proportional(11.0),
                self.palette.ink,
            );
            let icon = pos2(tile.right() - 11.0, label_y);
            if applied.is_some() {
                let stroke = Stroke::new(1.4, self.palette.accent);
                painter.line_segment([icon + vec2(-3.5, 0.0), icon + vec2(-1.0, 2.5)], stroke);
                painter.line_segment([icon + vec2(-1.0, 2.5), icon + vec2(4.0, -2.5)], stroke);
            } else {
                let stroke = Stroke::new(
                    1.0,
                    if active {
                        self.palette.accent
                    } else {
                        self.palette.muted
                    },
                );
                painter.hline(icon.x - 3.0..=icon.x + 3.0, icon.y, stroke);
                painter.vline(icon.x, icon.y - 3.0..=icon.y + 3.0, stroke);
            }
            painter.rect_stroke(
                tile,
                7.0,
                Stroke::new(
                    if selected { 2.0 } else { 1.0 },
                    if active {
                        self.palette.accent
                    } else {
                        self.palette.line
                    },
                ),
                egui::StrokeKind::Inside,
            );
        }
        response
            .on_hover_text(effects::description(kind))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
    }

    fn effect_settings(&mut self, ui: &mut egui::Ui, slide: &PitchDeckSlide) {
        let count = slide.overlays.len();
        let selected = slide
            .overlays
            .iter()
            .copied()
            .enumerate()
            .find(|(_, overlay)| self.state.selected_effect == Some((slide.id, overlay.kind)));
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{count}/{MAX_PITCH_DECK_OVERLAYS} effects applied"))
                    .small()
                    .color(self.palette.muted),
            );
            if selected.is_some() && ui.small_button("Done").clicked() {
                self.state.selected_effect = None;
            }
        });
        if let Some((index, mut overlay)) = selected {
            ui.push_id(overlay.kind, |ui| {
                let mut remove = false;
                ui.horizontal(|ui| {
                    ui.strong(overlay.kind.name());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let button = ui.small_button("Remove");
                        self.controls
                            .insert(format!("Pitch Deck Remove Overlay {index}"), button.rect);
                        remove = button.clicked();
                    });
                });
                ui.spacing_mut().slider_width = 80.0;
                let strength = effect_slider(ui, &mut overlay.opacity, "Strength");
                self.controls.insert(
                    format!("Pitch Deck Overlay Strength {index}"),
                    strength.rect,
                );
                let mut changed = strength.changed();
                if let Some(label) = effects::detail_label(overlay.kind) {
                    let detail = effect_slider(ui, &mut overlay.detail, label);
                    self.controls
                        .insert(format!("Pitch Deck Overlay Detail {index}"), detail.rect);
                    changed |= detail.changed();
                }
                let tint = ui
                    .horizontal(|ui| {
                        let tint = ui.color_edit_button_srgb(&mut overlay.color);
                        ui.label("Tint");
                        tint
                    })
                    .inner;
                self.controls
                    .insert(format!("Pitch Deck Overlay Tint {index}"), tint.rect);
                if remove {
                    self.edit(PitchDeckEdit::RemoveOverlay {
                        slide: slide.id,
                        index,
                    });
                } else if changed || tint.changed() {
                    self.edit(PitchDeckEdit::SetOverlay {
                        slide: slide.id,
                        index,
                        overlay,
                    });
                }
            });
        }
        ui.separator();
    }

    fn image_tools(&mut self, ui: &mut egui::Ui, slide: &PitchDeckSlide, background: bool) {
        let source = if background {
            &slide.background_image
        } else {
            &slide.photo
        };
        ui.horizontal(|ui| {
            let label = match (background, source.is_some()) {
                (true, true) => "Replace image…",
                (true, false) => "Add image…",
                (false, true) => "Replace photo…",
                (false, false) => "Add photo…",
            };
            if ui.button(label).clicked() {
                self.actions.push(DeckAction::File(if background {
                    FileAction::SetPitchDeckBackgroundImage(slide.id)
                } else {
                    FileAction::AddPitchDeckPhoto(slide.id)
                }));
            }
            if source.is_some() && ui.button("Remove").clicked() {
                self.edit(if background {
                    PitchDeckEdit::SetBackgroundImage {
                        slide: slide.id,
                        image: None,
                    }
                } else {
                    PitchDeckEdit::SetPhoto {
                        slide: slide.id,
                        image: None,
                    }
                });
            }
        });
        if let Some(image) = source {
            ui.push_id(background, |ui| {
                ui.collapsing("Crop & opacity", |ui| {
                    let mut scale = image.scale;
                    let mut offset = image.offset;
                    let mut opacity = image.opacity;
                    let mut changed = ui
                        .add(egui::Slider::new(&mut scale, 1.0..=4.0).text("Zoom"))
                        .changed();
                    changed |= ui
                        .add(egui::Slider::new(&mut offset[0], -1.0..=1.0).text("Left / right"))
                        .changed();
                    changed |= ui
                        .add(egui::Slider::new(&mut offset[1], -1.0..=1.0).text("Up / down"))
                        .changed();
                    changed |= ui
                        .add(egui::Slider::new(&mut opacity, 0.0..=1.0).text("Opacity"))
                        .changed();
                    if changed {
                        self.edit(PitchDeckEdit::SetImageAdjustments {
                            slide: slide.id,
                            background,
                            scale,
                            offset,
                            opacity,
                        });
                    }
                });
            });
        }
    }

    fn sorter(&mut self, ui: &mut egui::Ui, presenting: bool) {
        ui.add_space(9.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(12.0);
            ui.strong(if presenting {
                "Slide overview"
            } else {
                "Slide Sorter"
            });
            ui.label(
                RichText::new(if presenting {
                    "Select a slide to jump to it"
                } else {
                    "Drag to reorder · Double-click to edit"
                })
                .color(self.palette.muted),
            );
            if ui
                .button(if presenting {
                    "Back to presentation"
                } else {
                    "Edit selected slide"
                })
                .clicked()
            {
                self.state.overview = false;
                self.state.sorter = false;
                self.state.reveal_slide = true;
            }
        });
        ui.add_space(8.0);
        let slides = &self.deck.slides;
        egui::ScrollArea::vertical()
            .id_salt((self.document, "deck-sorter", presenting))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let available = (ui.available_width() - 24.0).max(1.0);
                let gap = 12.0;
                let columns = ((available + gap) / (210.0 + gap)).floor().max(1.0) as usize;
                let width = ((available - (columns - 1) as f32 * gap) / columns as f32).min(310.0);
                let mut cards = Vec::with_capacity(slides.len());
                for (row, group) in slides.chunks(columns).enumerate() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = gap;
                        ui.add_space(12.0);
                        for (column, slide) in group.iter().enumerate() {
                            cards.push(self.slide_card(
                                ui,
                                slide,
                                row * columns + column,
                                width,
                                presenting,
                            ));
                        }
                    });
                    ui.add_space(8.0);
                }
                if !presenting {
                    self.reorder(ui, &cards, true);
                }
            });
    }

    fn slide_card(
        &mut self,
        ui: &mut egui::Ui,
        slide: &PitchDeckSlide,
        index: usize,
        width: f32,
        presenting: bool,
    ) -> Rect {
        let (rect, response) = ui.allocate_exact_size(
            vec2(width, width / ASPECT + 25.0),
            if presenting {
                egui::Sense::click()
            } else {
                egui::Sense::click_and_drag()
            },
        );
        let selected = self.state.active_slide == Some(slide.id);
        if selected && std::mem::take(&mut self.state.reveal_slide) {
            response.scroll_to_me(None);
        }
        if !ui.is_rect_visible(rect) {
            return rect;
        }
        let beat = slide.kind == PitchDeckSlideKind::StructureBeat;
        let label = if slide.title.trim().is_empty() {
            if beat {
                "Structure Beat"
            } else {
                "Untitled slide"
            }
        } else {
            &slide.title
        };
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::Role::Button,
                true,
                selected,
                format!("Slide {}: {label}", index + 1),
            )
        });
        self.controls
            .insert(format!("Pitch Deck Thumbnail {}", slide.id), rect);
        ui.painter().rect_filled(
            rect,
            5.0,
            if selected {
                self.palette
                    .chrome
                    .lerp_to_gamma(self.palette.selection, 0.40)
            } else if response.hovered() {
                self.palette.lane
            } else {
                self.palette.chrome
            },
        );
        let preview = Rect::from_min_max(
            rect.min + vec2(4.0, 4.0),
            pos2(rect.right() - 4.0, rect.bottom() - 24.0),
        );
        self.paint_slide(ui, slide, preview, false, true);
        ui.painter().rect_stroke(
            rect,
            5.0,
            Stroke::new(
                if selected { 2.0 } else { 1.0 },
                if selected {
                    self.palette.accent
                } else {
                    self.palette.line
                },
            ),
            egui::StrokeKind::Inside,
        );
        let caption = Rect::from_min_max(
            pos2(rect.left() + 7.0, preview.bottom() + 1.0),
            rect.max - vec2(7.0, 3.0),
        );
        let mut caption_ui = deck_region(ui, ("caption", slide.id), caption);
        caption_ui.add(
            egui::Label::new(
                RichText::new(format!(
                    "{:02}  {}{}",
                    index + 1,
                    if beat { "Beat · " } else { "" },
                    label
                ))
                .size(11.0)
                .color(if beat {
                    self.palette.accent
                } else {
                    self.palette.ink
                }),
            )
            .truncate(),
        );
        if response.clicked() || response.secondary_clicked() || response.drag_started() {
            self.state.select(Some(slide.id));
            self.state.reveal_slide = false;
        }
        if presenting {
            if response.clicked() {
                self.state.overview = false;
                self.state.blank_screen = None;
            }
        } else {
            if response.double_clicked() {
                self.state.sorter = false;
                self.state.reveal_slide = true;
            }
            if response.drag_started() {
                self.state.dragging_slide = Some(slide.id);
            }
            response.context_menu(|ui| self.slide_menu(ui, slide.id, index));
        }
        rect
    }

    fn reorder(&mut self, ui: &egui::Ui, cards: &[Rect], grid: bool) {
        let Some(dragged) = self.state.dragging_slide else {
            return;
        };
        let (down, released, pointer) = ui.input(|i| {
            (
                i.pointer.primary_down(),
                i.pointer.primary_released(),
                i.pointer.interact_pos(),
            )
        });
        if !down {
            self.state.dragging_slide = None;
        }
        let Some(pointer) = pointer.filter(|p| ui.clip_rect().contains(*p)) else {
            return;
        };
        let Some(source) = self
            .deck
            .slides
            .iter()
            .position(|slide| slide.id == dragged)
        else {
            return;
        };
        let slot = cards
            .iter()
            .position(|card| {
                if grid {
                    pointer.y < card.top()
                        || (pointer.y <= card.bottom() && pointer.x < card.center().x)
                } else {
                    pointer.y < card.center().y
                }
            })
            .unwrap_or(cards.len());
        if slot == source || slot == source + 1 {
            return;
        }
        if released {
            self.edit(PitchDeckEdit::Move {
                slide: dragged,
                before: self.deck.slides.get(slot).map(|s| s.id),
            });
        } else if down && let Some(card) = cards.get(slot).or_else(|| cards.last()) {
            let after = slot == cards.len();
            let stroke = Stroke::new(2.5, self.palette.accent);
            if grid {
                let x = if after {
                    card.right() + 4.0
                } else {
                    card.left() - 4.0
                };
                ui.painter().vline(x, card.y_range(), stroke);
            } else {
                let y = if after {
                    card.bottom() + 1.0
                } else {
                    card.top() - 1.0
                };
                ui.painter().hline(card.x_range(), y, stroke);
            }
        }
    }

    fn slide_menu(&mut self, ui: &mut egui::Ui, slide: Id, index: usize) {
        if self.state.sorter && ui.button("Edit Slide").clicked() {
            self.state.select(Some(slide));
            self.state.sorter = false;
            self.state.reveal_slide = true;
            ui.close();
        }
        if ui.button("Insert Slide After").clicked() {
            self.actions.push(DeckAction::Add {
                after: Some(slide),
                layout: Some(PitchDeckLayout::Split),
            });
            ui.close();
        }
        if ui
            .button("Duplicate Slide")
            .on_hover_text("Ctrl / Command + D")
            .clicked()
        {
            self.edit(PitchDeckEdit::Duplicate { slide });
            ui.close();
        }
        let slides = &self.deck.slides;
        if ui
            .add_enabled(index > 0, egui::Button::new("Move Up"))
            .clicked()
        {
            self.edit(PitchDeckEdit::Move {
                slide,
                before: Some(slides[index - 1].id),
            });
            ui.close();
        }
        if ui
            .add_enabled(index + 1 < slides.len(), egui::Button::new("Move Down"))
            .clicked()
        {
            self.edit(PitchDeckEdit::Move {
                slide,
                before: slides.get(index + 2).map(|s| s.id),
            });
            ui.close();
        }
        ui.separator();
        if ui.button("Delete Slide").clicked() {
            self.edit(PitchDeckEdit::Delete { slide });
            ui.close();
        }
    }
}

fn effect_slider(ui: &mut egui::Ui, value: &mut f32, label: &str) -> egui::Response {
    let mut percent = *value * 100.0;
    let response = ui.add(
        egui::Slider::new(&mut percent, 0.0..=100.0)
            .fixed_decimals(0)
            .suffix("%")
            .text(label),
    );
    if response.changed() {
        *value = percent / 100.0;
    }
    response
}

fn deck_region(ui: &mut egui::Ui, id: impl egui::AsIdSalt, rect: Rect) -> egui::Ui {
    let mut region = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(id)
            .max_rect(rect)
            .layout(egui::Layout::top_down(egui::Align::Min)),
    );
    region.set_clip_rect(ui.clip_rect().intersect(rect));
    region
}

pub(crate) fn slide_font_family() -> egui::FontFamily {
    egui::FontFamily::Name("Pitch Deck Sans".into())
}

pub(crate) fn slide_bold_font_family() -> egui::FontFamily {
    egui::FontFamily::Name("Pitch Deck Bold".into())
}

fn slide_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, slide_font_family())
}

fn theme_name(theme: PitchDeckTheme) -> &'static str {
    match theme {
        PitchDeckTheme::Midnight => "Midnight",
        PitchDeckTheme::Editorial => "Editorial",
        PitchDeckTheme::Ocean => "Ocean",
        PitchDeckTheme::Ember => "Ember",
    }
}

fn layout_name(layout: PitchDeckLayout) -> &'static str {
    match layout {
        PitchDeckLayout::Split => "Photo Right",
        PitchDeckLayout::ImageLeft => "Photo Left",
        PitchDeckLayout::FullBleed => "Full Bleed",
        PitchDeckLayout::TitleCard => "Photo Above",
        PitchDeckLayout::TextOnly => "Text Only",
        PitchDeckLayout::CenteredText => "Centered Title",
        PitchDeckLayout::Blank => "Blank",
    }
}

fn layout_gallery(
    ui: &mut egui::Ui,
    palette: Palette,
    selected: Option<PitchDeckLayout>,
    width: f32,
    controls: &mut ControlRects,
) -> Option<PitchDeckLayout> {
    let gap = 7.0;
    let width = ((width - gap) * 0.5).clamp(56.0, 128.0);
    let height = width / ASPECT;
    let mut choice = None;
    ui.push_id("layout-gallery", |ui| {
        for row in LAYOUTS.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &layout in row {
                    let (tile, response) =
                        ui.allocate_exact_size(vec2(width, height + 21.0), egui::Sense::click());
                    let active = selected == Some(layout);
                    let label = layout_name(layout);
                    let action = if selected.is_some() {
                        "Layout"
                    } else {
                        "New Layout"
                    };
                    controls.insert(format!("Pitch Deck {action} {label}"), tile);
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(egui::Role::Button, true, active, label)
                    });
                    if response.clicked() {
                        choice = Some(layout);
                    }
                    let preview = Rect::from_min_size(
                        tile.min + vec2(4.0, 4.0),
                        vec2(width - 8.0, height - 5.0),
                    );
                    let comp = composition(preview, layout, false);
                    let painter = ui.painter();
                    painter.rect_filled(
                        tile,
                        4.0,
                        if active {
                            palette.chrome.lerp_to_gamma(palette.selection, 0.40)
                        } else {
                            palette.lane
                        },
                    );
                    painter.rect_filled(preview, 2.0, Color32::from_rgb(38, 48, 67));
                    if let Some(photo) = comp.photo {
                        painter.rect_filled(photo, 1.0, Color32::from_rgb(80, 104, 137));
                    }
                    if comp.text.is_positive() {
                        for (y, fraction, color) in [
                            (0.15, 0.64, Color32::from_gray(239)),
                            (0.47, 0.48, Color32::from_gray(191)),
                        ] {
                            let line_width = comp.text.width() * fraction;
                            let left = if comp.align == egui::Align::Center {
                                comp.text.center().x - line_width * 0.5
                            } else {
                                comp.text.left()
                            };
                            let at = pos2(left, comp.text.top() + comp.text.height() * y);
                            painter.rect_filled(
                                Rect::from_min_size(
                                    at,
                                    vec2(
                                        comp.text.width() * fraction,
                                        if y < 0.2 { 3.0 } else { 2.0 },
                                    ),
                                ),
                                1.0,
                                color,
                            );
                        }
                    }
                    painter.text(
                        pos2(tile.center().x, tile.bottom() - 10.0),
                        Align2::CENTER_CENTER,
                        label,
                        egui::FontId::proportional(10.5),
                        palette.ink,
                    );
                    painter.rect_stroke(
                        tile,
                        4.0,
                        Stroke::new(
                            if active { 2.0 } else { 1.0 },
                            if active || response.hovered() {
                                palette.accent
                            } else {
                                palette.line
                            },
                        ),
                        egui::StrokeKind::Inside,
                    );
                }
            });
        }
    });
    choice
}

fn image_rect(texture: &TextureHandle, frame: Rect, image: &PitchDeckImage) -> Rect {
    let size = texture.resolution_vec2();
    let frame_aspect = frame.width() / frame.height();
    let image_aspect = size.x / size.y;
    let (width, height) = if image_aspect > frame_aspect {
        (frame_aspect / image_aspect, 1.0)
    } else {
        (1.0, image_aspect / frame_aspect)
    };
    let width = (width / image.scale).clamp(0.001, 1.0);
    let height = (height / image.scale).clamp(0.001, 1.0);
    let left = (1.0 - width) * (0.5 + image.offset[0] * 0.5);
    let top = (1.0 - height) * (0.5 + image.offset[1] * 0.5);
    Rect::from_min_max(pos2(left, top), pos2(left + width, top + height))
}
