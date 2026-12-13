//! Names data is bundled separately from the original native picker implementation.
use crate::*;
use scrupulous_suggest::wordnet::character_names_source;
use std::{collections::HashMap, sync::OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Gender {
    #[default]
    Any,
    Women,
    Men,
}

impl Gender {
    fn label(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::Women => "Women",
            Self::Men => "Men",
        }
    }
}
fn starts_with_ignore_case(text: &str, prefix: &str) -> bool {
    if prefix.is_empty() {
        return true;
    }
    if prefix.len() > text.len() {
        return false;
    }
    if text.is_ascii() && prefix.is_ascii() {
        text[..prefix.len()].eq_ignore_ascii_case(prefix)
    } else {
        let mut t_chars = text.chars();
        for pc in prefix.chars() {
            let Some(tc) = t_chars.next() else {
                return false;
            };
            if tc.to_lowercase().ne(pc.to_lowercase()) {
                return false;
            }
        }
        true
    }
}

struct Name {
    text: &'static str,
    culture: u8,
    gender: Gender,
}
struct Database {
    cultures: Vec<&'static str>,
    names: Vec<Name>,
}
fn database() -> &'static Database {
    static DATA: OnceLock<Database> = OnceLock::new();
    DATA.get_or_init(|| {
        let mut d = Database {
            cultures: Vec::with_capacity(200),
            names: Vec::with_capacity(205_000),
        };
        for line in character_names_source().lines() {
            let (tag, text) = line.split_at_checked(1).unwrap_or(("", ""));
            match tag {
                "N" => d.cultures.push(text),
                "F" | "M" if !d.cultures.is_empty() && !text.is_empty() => d.names.push(Name {
                    text,
                    culture: (d.cultures.len() - 1) as u8,
                    gender: if tag == "F" {
                        Gender::Women
                    } else {
                        Gender::Men
                    },
                }),
                _ => {}
            }
        }
        d
    })
}

pub fn known_character_name(candidate: &str) -> Option<&'static str> {
    static INDEX: OnceLock<HashMap<String, &'static str>> = OnceLock::new();
    let index = INDEX.get_or_init(|| {
        database()
            .names
            .iter()
            .map(|name| (name.text.to_lowercase(), name.text))
            .collect()
    });
    index.get(&candidate.trim().to_lowercase()).copied()
}

#[derive(Clone, Copy)]
pub(crate) struct InsertTarget {
    pub(crate) document: Id,
    pub(crate) paragraph: Id,
    pub(crate) start: usize,
    pub(crate) end: usize,
}
pub(crate) struct NamesDatabase {
    query: String,
    culture: Option<u8>,
    gender: Gender,
    results: Vec<usize>,
    selected: Option<usize>,
    target: Option<InsertTarget>,
    focus_search: bool,
    reset_scroll: bool,
}
impl NamesDatabase {
    fn new(target: Option<InsertTarget>) -> Self {
        let mut state = Self {
            query: String::new(),
            culture: None,
            gender: Gender::Any,
            results: Vec::new(),
            selected: None,
            target,
            focus_search: true,
            reset_scroll: true,
        };
        state.filter();
        state
    }
    fn filter(&mut self) {
        let query = self.query.trim();
        self.results = database()
            .names
            .iter()
            .enumerate()
            .filter_map(|(i, n)| {
                (self.culture.is_none_or(|c| c == n.culture)
                    && (self.gender == Gender::Any || self.gender == n.gender)
                    && starts_with_ignore_case(n.text, query))
                .then_some(i)
            })
            .collect();
        self.selected = self.results.first().copied();
        self.reset_scroll = true;
    }
    fn selected_name(&self) -> Option<&'static str> {
        self.selected
            .and_then(|i| database().names.get(i))
            .map(|n| n.text)
    }
}

impl ScriptApp {
    pub fn open_names_database(&mut self, ctx: &egui::Context) {
        if self.names_database.is_some() {
            return;
        }
        let target = (self.has_document()
            && matches!(self.view, View::Writing | View::Pages)
            && !self.all_selected)
            .then(|| {
                let paragraph = self.session.document.paragraph(self.session.selected)?;
                let len = paragraph.text.chars().count();
                let (start, end) = self
                    .selected_char_range(ctx)
                    .filter(|(id, _, _)| *id == paragraph.id)
                    .map(|(_, a, b)| (a, b))
                    .or_else(|| {
                        egui::text_edit::TextEditState::load(
                            ctx,
                            egui::Id::unique(("paragraph", paragraph.id)),
                        )
                        .and_then(|s| s.cursor.char_range())
                        .map(|r| {
                            (
                                r.primary.index.0.min(r.secondary.index.0),
                                r.primary.index.0.max(r.secondary.index.0),
                            )
                        })
                    })
                    .unwrap_or((len, len));
                (!paragraph.omitted).then_some(InsertTarget {
                    document: self.active_document,
                    paragraph: paragraph.id,
                    start: start.min(len),
                    end: end.min(len),
                })
            })
            .flatten();
        self.completion_active = None;
        self.names_database = Some(NamesDatabase::new(target));
    }
    pub(crate) fn restore_name_target(
        &mut self,
        ctx: &egui::Context,
        target: Option<InsertTarget>,
    ) {
        if let Some(target) = target.filter(|t| {
            self.active_document == t.document
                && self.session.document.paragraph(t.paragraph).is_some()
        }) {
            ctx.memory_mut(|m| m.request_focus(egui::Id::unique(("paragraph", target.paragraph))));
        }
    }
    pub(crate) fn close_names_database(&mut self, ctx: &egui::Context) {
        if let Some(state) = self.names_database.take() {
            self.restore_name_target(ctx, state.target);
        }
    }
    fn insert_database_name(
        &mut self,
        ctx: &egui::Context,
        target: InsertTarget,
        name: &str,
    ) -> bool {
        if self.active_document != target.document {
            return false;
        }
        let Some(p) = self.session.document.paragraph(target.paragraph) else {
            return false;
        };
        let chars: Vec<_> = p.text.chars().collect();
        if target.start > target.end || target.end > chars.len() || p.omitted {
            return false;
        }
        let name = if self.session.document.element_format(p).uppercase {
            name.to_uppercase()
        } else {
            name.into()
        };
        let before: String = chars[..target.start].iter().collect();
        let after: String = chars[target.end..].iter().collect();
        self.session.end_typing_group();
        if let Err(e) = self.session.execute(Command::SetText {
            id: target.paragraph,
            text: format!("{before}{name}{after}"),
        }) {
            self.error = Some(e.to_string());
            return false;
        }
        self.session.end_typing_group();
        let id = egui::Id::unique(("paragraph", target.paragraph));
        let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(target.start + name.chars().count()),
            )));
        state.store(ctx, id);
        self.active_selection = None;
        self.all_selected = false;
        self.select(target.paragraph);
        self.status = format!("Inserted {name}");
        self.restore_name_target(ctx, Some(target));
        true
    }
    pub(crate) fn names_window(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.names_database.take() else {
            return;
        };
        let d = database();
        let screen = ctx.content_rect();
        let mut copy = false;
        let mut insert = false;
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::unique("names-database-window")).show(ctx, |ui| {
            ui.set_width((screen.width() - 64.0).clamp(520.0, 820.0));
            ui.horizontal(|ui| {
                ui.heading("Names Database");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = ui.button("Close");
                    self.control_rects
                        .insert("Close Names Database".into(), r.rect);
                    close = r.clicked();
                });
            });
            ui.label(format!(
                "{} names · {} categories",
                d.names.len(),
                d.cultures.len()
            ));
            ui.horizontal(|ui| {
                ui.label("Search");
                let r = ui.add(
                    egui::TextEdit::singleline(&mut state.query)
                        .id(egui::Id::unique("names-search"))
                        .hint_text("Starts with…")
                        .desired_width(280.0),
                );
                self.control_rects.insert("Names Search".into(), r.rect);
                if state.focus_search {
                    r.request_focus();
                    state.focus_search = false;
                }
                let mut changed = r.changed();
                for gender in [Gender::Any, Gender::Women, Gender::Men] {
                    let r = ui.selectable_value(&mut state.gender, gender, gender.label());
                    changed |= r.changed();
                    self.control_rects
                        .insert(format!("Names Gender {}", gender.label()), r.rect);
                }
                if changed {
                    state.filter();
                }
            });
            ui.separator();
            let height = (screen.height() - 265.0).clamp(180.0, 390.0);
            // A top-aligned horizontal UI inherits the Area's previous height.
            // Its separator then fills that height, growing the modal every frame.
            // Give both lists a fixed viewport so only their contents can scroll.
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), height),
                egui::Layout::left_to_right(egui::Align::Min),
                |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("names-cultures")
                        .max_width(210.0)
                        .max_height(height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(190.0);
                            ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                let mut changed = false;
                                let r =
                                    ui.selectable_value(&mut state.culture, None, "All categories");
                                changed |= r.changed();
                                self.control_rects
                                    .insert("Names Culture All".into(), r.rect);
                                for (i, culture) in d.cultures.iter().enumerate() {
                                    let r = ui.selectable_value(
                                        &mut state.culture,
                                        Some(i as u8),
                                        *culture,
                                    );
                                    changed |= r.changed();
                                    self.control_rects
                                        .insert(format!("Names Culture {culture}"), r.rect);
                                }
                                if changed {
                                    state.filter();
                                }
                            });
                        });
                    ui.separator();
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 8.0).max(260.0));
                        ui.label(format!("{} results", state.results.len()));
                        if state.results.is_empty() {
                            ui.label("No names match these filters.");
                        }
                        let mut scroll = egui::ScrollArea::vertical()
                            .id_salt("names-results")
                            .max_height(height - 25.0)
                            .auto_shrink([false, false]);
                        if state.reset_scroll {
                            scroll = scroll.vertical_scroll_offset(0.0);
                            state.reset_scroll = false;
                        }
                        scroll.show_rows(ui, 22.0, state.results.len(), |ui, rows| {
                            for row in rows {
                                let index = state.results[row];
                                let name = &d.names[index];
                                ui.horizontal(|ui| {
                                    let r = ui
                                        .add_sized(
                                            [170.0, 22.0],
                                            egui::Button::new(name.text)
                                                .selected(state.selected == Some(index))
                                                .truncate(),
                                        )
                                        .on_hover_text(name.text);
                                    self.control_rects
                                        .insert(format!("Names Result {row}"), r.rect);
                                    if r.clicked() {
                                        state.selected = Some(index);
                                    }
                                    ui.label(RichText::new(name.gender.label()).weak());
                                    ui.label(
                                        RichText::new(d.cultures[name.culture as usize]).weak(),
                                    );
                                });
                            }
                        });
                    });
                },
            );
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(state.selected_name().unwrap_or("No name selected"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let r = ui.add_enabled(
                        state.selected_name().is_some()
                            && state
                                .target
                                .is_some_and(|t| self.active_document == t.document),
                        egui::Button::new("Insert Name"),
                    );
                    self.control_rects.insert("Insert Name".into(), r.rect);
                    insert = r.clicked();
                    let r = ui.add_enabled(
                        state.selected_name().is_some(),
                        egui::Button::new("Copy Name"),
                    );
                    self.control_rects.insert("Copy Name".into(), r.rect);
                    copy = r.clicked();
                });
            });
        });
        self.control_rects
            .insert("Names Database Window".into(), modal.response.rect);
        close |= modal.should_close();
        if copy && let Some(name) = state.selected_name() {
            ctx.copy_text(name.to_owned());
            self.status = format!("Copied {name}");
        }
        if insert && let (Some(target), Some(name)) = (state.target, state.selected_name()) {
            close |= self.insert_database_name(ctx, target, name);
        }
        if close {
            self.restore_name_target(ctx, state.target);
        } else {
            self.names_database = Some(state);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    #[test]
    fn bundled_corpus_preserves_all_categories_and_gender_records() {
        let d = database();
        assert_eq!(d.cultures.len(), 182);
        assert_eq!(d.names.len(), 204_574);
        assert_eq!(
            d.names.iter().filter(|n| n.gender == Gender::Women).count(),
            82_568
        );
        assert_eq!(
            d.names.iter().filter(|n| n.gender == Gender::Men).count(),
            122_006
        );
        assert_eq!(d.names[0].text, "Akala");
        assert_eq!(d.cultures[d.names.last().unwrap().culture as usize], "Zuni");
        assert_eq!(d.names.last().unwrap().text, "Wyler");
    }
    #[test]
    fn combined_filters_use_case_insensitive_prefixes_and_handle_no_matches() {
        let mut state = NamesDatabase::new(None);
        assert_eq!(state.results.len(), 204_574);
        let d = database();
        state.culture = d
            .cultures
            .iter()
            .position(|c| *c == "Finnish")
            .map(|i| i as u8);
        state.gender = Gender::Women;
        state.query = " aI ".into();
        state.filter();
        assert!(state.results.iter().any(|i| d.names[*i].text == "Ainikki"));
        assert!(state.results.iter().all(|i| {
            let n = &d.names[*i];
            n.gender == Gender::Women
                && starts_with_ignore_case(n.text, "ai")
                && d.cultures[n.culture as usize] == "Finnish"
        }));
        state.query = "zzzzzzzz".into();
        state.filter();
        assert!(state.results.is_empty());
        assert_eq!(state.selected_name(), None);
    }
    #[test]
    fn insertion_respects_character_uppercase_and_has_its_own_undo_group() {
        let ctx = egui::Context::default();
        let mut app = ScriptApp::new(
            Session::new(scrupulous_studio_doc::Document {
                paragraphs: vec![scrupulous_studio_doc::Paragraph::new(
                    1,
                    Element::Character,
                    "OLD",
                )],
                ..Default::default()
            })
            .unwrap(),
        );
        let before = app.session.document.clone();
        assert!(app.insert_database_name(
            &ctx,
            InsertTarget {
                document: app.active_document,
                paragraph: 1,
                start: 0,
                end: 3
            },
            "Akala"
        ));
        assert_eq!(app.session.document.paragraph(1).unwrap().text, "AKALA");
        assert!(app.session.undo());
        assert_eq!(app.session.document, before);
        assert!(!app.insert_database_name(
            &ctx,
            InsertTarget {
                document: 999,
                paragraph: 1,
                start: 0,
                end: 3
            },
            "Akala"
        ));
        assert_eq!(app.session.document, before);
    }
}
