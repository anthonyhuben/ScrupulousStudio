use crate::{ScriptApp, View};
use egui::{FontFamily, FontId, RichText, TextEdit};
#[cfg(target_arch = "wasm32")]
use scrupulous_studio_engine::Command;
use serde::Deserialize;
use std::{collections::HashSet, sync::OnceLock};

const CATALOG_JSON: &str = include_str!("../../../assets/emoji/emoji-18.0-ordering.json");

fn search_id() -> egui::Id {
    egui::Id::unique("emoji-picker-search")
}

const CATEGORIES: &[(&str, &str)] = &[
    ("Smileys", "Smileys and emotions"),
    ("People", "People"),
    ("Animals & Nature", "Animals and nature"),
    ("Food & Drink", "Food and drink"),
    ("Travel & Places", "Travel and places"),
    ("Activities", "Activities and events"),
    ("Objects", "Objects"),
    ("Symbols", "Symbols"),
    ("Flags", "Flags"),
];

fn emoji_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Noto Emoji".into()))
}

#[derive(Deserialize)]
struct NotoGroup {
    group: String,
    emoji: Vec<NotoEmoji>,
}

#[derive(Deserialize)]
struct NotoEmoji {
    base: Vec<u32>,
    #[serde(default)]
    alternates: Vec<Vec<u32>>,
    #[serde(default)]
    shortcodes: Vec<String>,
}

struct PickerEmoji {
    emoji: String,
    group: String,
    label: String,
    search: String,
}

static EMOJI_CATALOG: OnceLock<std::result::Result<Vec<PickerEmoji>, String>> = OnceLock::new();

fn picker_catalog() -> Result<&'static [PickerEmoji], &'static str> {
    match EMOJI_CATALOG.get_or_init(|| {
        let groups: Vec<NotoGroup> = serde_json::from_str(CATALOG_JSON)
            .map_err(|error| format!("Could not load the Noto emoji catalog: {error}"))?;
        let mut entries = Vec::new();
        let mut seen = HashSet::new();
        for group in groups {
            for emoji in group.emoji {
                let shortcodes = emoji.shortcodes.join(" ");
                let label = emoji
                    .shortcodes
                    .first()
                    .map_or("emoji", |value| value.as_str())
                    .to_owned();
                for sequence in std::iter::once(emoji.base).chain(emoji.alternates) {
                    let code = sequence
                        .iter()
                        .map(|value| format!("{value:X}"))
                        .collect::<Vec<_>>()
                        .join("-");
                    if code.is_empty() || !seen.insert(code.clone()) {
                        continue;
                    }
                    let value: String = sequence
                        .iter()
                        .filter_map(|value| char::from_u32(*value))
                        .collect();
                    if value.is_empty() {
                        continue;
                    }
                    entries.push(PickerEmoji {
                        search: format!(
                            "{} {} {} {}",
                            shortcodes.to_lowercase(),
                            code.to_lowercase(),
                            group.group.to_lowercase(),
                            value.to_lowercase()
                        ),
                        emoji: value,
                        group: group.group.clone(),
                        label: label.clone(),
                    });
                }
            }
        }
        Ok(entries)
    }) {
        Ok(entries) => Ok(entries),
        Err(_) => Err("Emoji picker data could not be loaded."),
    }
}

impl ScriptApp {
    pub(crate) fn open_emoji_picker(&mut self, ctx: &egui::Context) {
        let current_target = ctx
            .memory(|memory| memory.focused())
            .filter(|id| *id != search_id())
            .filter(|id| egui::text_edit::TextEditState::load(ctx, *id).is_some());

        if let Some(target) = current_target {
            self.emoji_picker_target = Some(target);
        } else if self.emoji_picker_target.is_none() {
            self.emoji_picker_target = match self.view {
                View::Writing => Some(egui::Id::unique(("paragraph", self.session.selected))),
                View::TitlePage => Some(egui::Id::unique(("title-field", self.title_field))),
                _ => None,
            };
        }
        self.emoji_picker_open = true;
    }

    pub(crate) fn open_emoji_picker_for(&mut self, target: egui::Id) {
        self.emoji_picker_target = Some(target);
        self.emoji_picker_open = true;
    }

    pub(crate) fn dispatch_pending_emoji(&mut self, ctx: &egui::Context) {
        if let Some((target, text)) = self.pending_emoji_insert.take() {
            #[cfg(target_arch = "wasm32")]
            if self.insert_emoji_into_screenplay(ctx, target, &text) {
                return;
            }
            ctx.memory_mut(|memory| memory.request_focus(target));
            ctx.input_mut(|input| input.events.push(egui::Event::Text(text)));
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn insert_emoji_into_screenplay(
        &mut self,
        ctx: &egui::Context,
        target: egui::Id,
        emoji: &str,
    ) -> bool {
        if !matches!(self.view, View::Writing | View::Pages)
            || self.all_selected
            || self.multi_selection.is_some()
        {
            return false;
        }
        let Some(paragraph) = self
            .session
            .document
            .paragraphs
            .iter()
            .find(|paragraph| egui::Id::unique(("paragraph", paragraph.id)) == target)
        else {
            return false;
        };
        let paragraph_id = paragraph.id;
        let characters: Vec<char> = paragraph.text.chars().collect();
        let range = egui::text_edit::TextEditState::load(ctx, target)
            .and_then(|state| state.cursor.char_range());
        let (start, end) = range.map_or((characters.len(), characters.len()), |range| {
            (
                range.primary.index.0.min(range.secondary.index.0),
                range.primary.index.0.max(range.secondary.index.0),
            )
        });
        let start = start.min(characters.len());
        let end = end.min(characters.len());
        let mut updated = String::new();
        updated.extend(characters.iter().take(start));
        updated.push_str(emoji);
        updated.extend(characters.iter().skip(end));

        self.command(Command::SetText {
            id: paragraph_id,
            text: updated,
        });
        self.select(paragraph_id);
        self.active_selection = None;
        let mut state = egui::text_edit::TextEditState::load(ctx, target).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(start + emoji.chars().count()),
            )));
        state.clear_undoer();
        state.store(ctx, target);
        ctx.memory_mut(|memory| memory.request_focus(target));
        ctx.request_repaint();
        true
    }

    pub(crate) fn emoji_picker_window(&mut self, ctx: &egui::Context) {
        if !self.emoji_picker_open {
            return;
        }

        let catalog = picker_catalog();
        let mut open = self.emoji_picker_open;
        let mut search = self.emoji_picker_search.clone();
        let mut category = self.emoji_picker_category;
        let target = self.emoji_picker_target;
        let mut selection = None;
        egui::Window::new("Emojis")
            .id(egui::Id::unique("emoji-picker-window"))
            .open(&mut open)
            .default_size([390.0, 450.0])
            .resizable(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let search_response = ui.add(
                        TextEdit::singleline(&mut search)
                            .id(search_id())
                            .hint_text("Search emojis by shortcode")
                            .desired_width(190.0),
                    );
                    self.control_rects
                        .insert("Emoji picker Search".into(), search_response.rect);
                    egui::ComboBox::from_id_salt("emoji-picker-category")
                        .selected_text(
                            category
                                .checked_sub(1)
                                .and_then(|index| CATEGORIES.get(index))
                                .map_or("All", |(name, _)| *name),
                        )
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut category, 0, "All");
                            for (index, (name, _)) in CATEGORIES.iter().enumerate() {
                                ui.selectable_value(&mut category, index + 1, *name);
                            }
                        });
                });
                ui.add_space(4.0);

                let catalog = match catalog {
                    Ok(catalog) => catalog,
                    Err(message) => {
                        ui.label(message);
                        return;
                    }
                };
                let query = search.trim().to_lowercase();
                let group = category
                    .checked_sub(1)
                    .and_then(|index| CATEGORIES.get(index))
                    .map(|(_, group)| *group);
                let visible: Vec<_> = catalog
                    .iter()
                    .filter(|emoji| group.is_none_or(|group| emoji.group == group))
                    .filter(|emoji| query.is_empty() || emoji.search.contains(&query))
                    .collect();
                let columns = 9usize;
                let row_count = visible.len().div_ceil(columns);
                egui::ScrollArea::vertical()
                    .max_height(350.0)
                    .auto_shrink([false, false])
                    .show_rows(ui, 37.0, row_count, |ui, rows| {
                        for row in rows {
                            ui.horizontal(|ui| {
                                for index in row * columns..((row + 1) * columns).min(visible.len())
                                {
                                    let emoji = visible[index];
                                    let button = ui.add_sized(
                                        [34.0, 34.0],
                                        egui::Button::new(
                                            RichText::new(&emoji.emoji).font(emoji_font(21.0)),
                                        ),
                                    );
                                    if button.clicked() {
                                        selection = Some((&emoji.emoji, target));
                                    }
                                    self.control_rects.insert(
                                        format!("Emoji {} ({})", emoji.emoji, emoji.label),
                                        button.rect,
                                    );
                                    button.context_menu(|ui| {
                                        let copy = ui.button("Copy Emoji");
                                        self.control_rects
                                            .insert("Emoji picker Copy Emoji".into(), copy.rect);
                                        if copy.clicked() {
                                            selection = Some((&emoji.emoji, None));
                                            ui.close();
                                        }
                                    });
                                    button.on_hover_text(&emoji.label);
                                }
                            });
                        }
                    });

                if visible.is_empty() {
                    ui.label("No matching emojis");
                }
                ui.separator();
                ui.label(if target.is_some() {
                    "Click to insert at the saved cursor. Right-click to copy."
                } else {
                    "Click an emoji to copy it to the clipboard."
                });
            });

        self.emoji_picker_open = open;
        self.emoji_picker_search = search;
        self.emoji_picker_category = category;
        if !open {
            self.emoji_picker_target = None;
        }
        match selection {
            Some((text, Some(target))) => {
                self.pending_emoji_insert = Some((target, text.clone()));
                ctx.request_repaint();
            }
            Some((text, None)) => {
                ctx.copy_text(text.clone());
                if let Some(target) = target {
                    ctx.memory_mut(|memory| memory.request_focus(target));
                }
                self.status = "Emoji copied to the clipboard.".into();
            }
            None => {}
        }
    }
}
