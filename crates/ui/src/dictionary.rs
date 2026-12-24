//! Built-in Dictionary and Thesaurus modal window powered by WordNet, Webster, Wiktionary, and NameNet.

use crate::names::InsertTarget;
use crate::*;
use scrupulous_suggest::{CharacterNameInfo, LookupResult, PartOfSpeech, SynsetEntry, WordNet};

const MAX_DICTIONARY_HISTORY: usize = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) enum DictionaryTab {
    #[default]
    All,
    Dictionary,
    Thesaurus,
    Names,
}

impl DictionaryTab {
    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Dictionary => "Dictionary",
            Self::Thesaurus => "Thesaurus",
            Self::Names => "Names",
        }
    }
}

pub(crate) struct DictionaryThesaurus {
    pub(crate) query: String,
    pub(crate) current: Option<LookupResult>,
    pub(crate) history: Vec<String>,
    pub(crate) forward: Vec<String>,
    pub(crate) tab: DictionaryTab,
    pub(crate) target: Option<InsertTarget>,
    pub(crate) target_text: String,
    pub(crate) selected_synonym: Option<String>,
    pub(crate) suggestions: Vec<String>,
    pub(crate) focus_search: bool,
    text_scale: f32,
}

impl DictionaryThesaurus {
    fn push_history(&mut self, lemma: String) {
        if self.history.len() == MAX_DICTIONARY_HISTORY {
            self.history.remove(0);
        }
        self.history.push(lemma);
    }

    pub(crate) fn new(
        initial_word: Option<&str>,
        target: Option<InsertTarget>,
        target_text: String,
        text_scale: f32,
    ) -> Self {
        let query = initial_word.unwrap_or("").trim().to_string();
        let mut state = Self {
            query: query.clone(),
            current: None,
            history: Vec::new(),
            forward: Vec::new(),
            tab: DictionaryTab::All,
            target,
            target_text,
            selected_synonym: None,
            suggestions: Vec::new(),
            focus_search: query.is_empty(),
            text_scale,
        };

        if !query.is_empty() {
            state.lookup_word(&query);
        } else {
            state.update_suggestions();
        }

        state
    }

    fn lookup_word(&mut self, word: &str) {
        let wn = WordNet::get();
        let res = wn.lookup(word);
        self.current = res;
        self.selected_synonym = None;
        self.update_suggestions();
    }

    pub(crate) fn navigate_to(&mut self, word: &str) {
        let previous = self
            .current
            .as_ref()
            .filter(|current| !current.lemma.eq_ignore_ascii_case(word))
            .map(|current| current.lemma.clone());
        if let Some(previous) = previous {
            self.push_history(previous);
            self.forward.clear();
        }
        self.query = word.to_string();
        self.lookup_word(word);
    }

    pub(crate) fn go_back(&mut self) {
        let Some(prev) = self.history.pop() else {
            return;
        };
        if let Some(curr) = &self.current {
            self.forward.push(curr.lemma.clone());
        }
        self.query = prev.clone();
        self.lookup_word(&prev);
    }

    pub(crate) fn go_forward(&mut self) {
        let Some(next) = self.forward.pop() else {
            return;
        };
        if let Some(current) = self.current.as_ref().map(|current| current.lemma.clone()) {
            self.push_history(current);
        }
        self.query = next.clone();
        self.lookup_word(&next);
    }

    fn update_suggestions(&mut self) {
        let wn = WordNet::get();
        let q = self.query.trim();
        if q.is_empty() {
            self.suggestions = vec![
                "screenplay".into(),
                "dialogue".into(),
                "protagonist".into(),
                "dramatic".into(),
                "dark".into(),
                "quick".into(),
                "fade".into(),
            ];
        } else {
            let mut suggestions = wn.suggest(q, 8);
            for word in scrupulous_suggest::webster::suggest(q, 8)
                .into_iter()
                .chain(scrupulous_suggest::webster1828::suggest(q, 8))
                .chain(scrupulous_suggest::fallows::suggest(q, 8))
                .chain(scrupulous_suggest::ordway::suggest(q, 8))
                .chain(scrupulous_suggest::roget::suggest(q, 8))
            {
                if !suggestions
                    .iter()
                    .any(|suggestion| suggestion.eq_ignore_ascii_case(&word))
                {
                    suggestions.push(word);
                }
            }
            suggestions.sort_by(|a, b| a.len().cmp(&b.len()).then_with(|| a.cmp(b)));
            suggestions.truncate(8);
            self.suggestions = suggestions;
        }
    }
}

impl ScriptApp {
    /// Open the Dictionary & Thesaurus modal window, optionally with a prefilled word and script target.
    pub fn open_dictionary(&mut self, ctx: &egui::Context, initial_word: Option<&str>) {
        if self.dictionary.is_some() {
            if let Some(word) = initial_word
                && let Some(dict) = &mut self.dictionary
            {
                dict.navigate_to(word);
            }
            return;
        }

        let mut target_text = String::new();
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

                if start < end {
                    let chars: Vec<char> = paragraph.text.chars().collect();
                    if start < chars.len() && end <= chars.len() {
                        target_text = chars[start..end].iter().collect();
                    }
                }

                (!paragraph.omitted).then_some(InsertTarget {
                    document: self.active_document,
                    paragraph: paragraph.id,
                    start: start.min(len),
                    end: end.min(len),
                })
            })
            .flatten();

        let word = initial_word.map(String::from).or_else(|| {
            if !target_text.is_empty() && !target_text.contains('\n') {
                Some(target_text.trim().to_string())
            } else {
                None
            }
        });

        self.completion_active = None;
        self.dictionary = Some(DictionaryThesaurus::new(
            word.as_deref(),
            target,
            target_text,
            self.dictionary_text_scale,
        ));
    }

    /// Close the Dictionary & Thesaurus modal window and restore focus to script target.
    pub(crate) fn close_dictionary(&mut self, ctx: &egui::Context) {
        if let Some(state) = self.dictionary.take() {
            self.restore_name_target(ctx, state.target);
        }
    }

    /// Replace the selected word in the screenplay with the given replacement.
    pub(crate) fn replace_in_script(
        &mut self,
        ctx: &egui::Context,
        target: InsertTarget,
        replacement: &str,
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
        let rep = if self.session.document.element_format(p).uppercase {
            replacement.to_uppercase()
        } else {
            replacement.to_string()
        };
        let before: String = chars[..target.start].iter().collect();
        let after: String = chars[target.end..].iter().collect();
        self.session.end_typing_group();
        if let Err(e) = self.session.execute(Command::SetText {
            id: target.paragraph,
            text: format!("{before}{rep}{after}"),
        }) {
            self.error = Some(e.to_string());
            return false;
        }
        self.session.end_typing_group();
        let id = egui::Id::unique(("paragraph", target.paragraph));
        let mut text_state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
        text_state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(target.start + rep.chars().count()),
            )));
        text_state.store(ctx, id);
        self.active_selection = None;
        self.all_selected = false;
        self.select(target.paragraph);
        self.status = format!("Replaced with \"{rep}\"");
        self.restore_name_target(ctx, Some(target));
        true
    }

    /// Render the Dictionary & Thesaurus modal window.
    pub(crate) fn dictionary_thesaurus_window(&mut self, ctx: &egui::Context) {
        let Some(mut state) = self.dictionary.take() else {
            return;
        };

        let screen = ctx.content_rect();
        let mut close = false;
        let mut navigate_to_word = None;
        let mut replace_with = None;

        let modal =
            egui::Modal::new(egui::Id::unique("dictionary-thesaurus-window")).show(ctx, |ui| {
                let width = (screen.width() - 48.0).clamp(580.0, 820.0);
                let height = (screen.height() - 140.0).clamp(420.0, 680.0);
                ui.set_width(width);
                ui.set_height(height);

                // 1. Header Bar: Title, Back/Forward, Close
                ui.horizontal(|ui| {
                    ui.heading("Dictionary & Thesaurus");
                    ui.label(
                        RichText::new(
                            "·  WordNet · Webster’s 1828 · Webster’s 1913 · Roget’s 1911 · Fallows’ 1898 · Ordway’s 1913 · Wiktionary · Names",
                        )
                        .small()
                        .weak(),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let r = ui.button("Close");
                        self.control_rects.insert("Close Dictionary".into(), r.rect);
                        close = r.clicked();

                        let fwd_enabled = !state.forward.is_empty();
                        let r_fwd = ui.add_enabled(
                            fwd_enabled,
                            egui::Button::new(RichText::new("▶").color(Color32::TRANSPARENT)),
                        );
                        icons::draw_symbol(
                            ui.painter(),
                            egui::Rect::from_center_size(
                                r_fwd.rect.center(),
                                egui::Vec2::splat(12.0),
                            ),
                            icons::Symbol::ArrowRight,
                            if fwd_enabled {
                                ui.style().interact(&r_fwd).fg_stroke.color
                            } else {
                                ui.visuals()
                                    .disable(ui.style().interact(&r_fwd).fg_stroke.color)
                            },
                        );
                        if r_fwd.clicked() {
                            state.go_forward();
                        }

                        let back_enabled = !state.history.is_empty();
                        let r_back = ui.add_enabled(
                            back_enabled,
                            egui::Button::new(RichText::new("◀").color(Color32::TRANSPARENT)),
                        );
                        icons::draw_symbol(
                            ui.painter(),
                            egui::Rect::from_center_size(
                                r_back.rect.center(),
                                egui::Vec2::splat(12.0),
                            ),
                            icons::Symbol::ArrowLeft,
                            if back_enabled {
                                ui.style().interact(&r_back).fg_stroke.color
                            } else {
                                ui.visuals()
                                    .disable(ui.style().interact(&r_back).fg_stroke.color)
                            },
                        );
                        if r_back.clicked() {
                            state.go_back();
                        }
                    });
                });

                ui.add_space(4.0);

                // 2. Search & Filter Bar
                ui.horizontal(|ui| {
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut state.query)
                            .id(egui::Id::unique("dictionary-search"))
                            .hint_text("Look up a word or character name…")
                            .desired_width(280.0),
                    );
                    self.control_rects
                        .insert("Dictionary Search".into(), r.rect);

                    if state.focus_search {
                        r.request_focus();
                        state.focus_search = false;
                    }

                    if r.changed() {
                        state.update_suggestions();
                    }

                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        state.lookup_word(&state.query.clone());
                    }

                    if ui.button("Look Up").clicked() {
                        state.lookup_word(&state.query.clone());
                    }

                    if !state.query.is_empty() {
                        let clear = ui.add(egui::Button::new(
                            RichText::new("✕").color(Color32::TRANSPARENT),
                        ));
                        icons::draw(
                            ui.painter(),
                            egui::Rect::from_center_size(
                                clear.rect.center(),
                                egui::Vec2::splat(12.0),
                            ),
                            icons::Icon::Close,
                            ui.style().interact(&clear).fg_stroke.color,
                            self.palette().chrome,
                        );
                        if clear.clicked() {
                            state.query.clear();
                            state.current = None;
                            state.update_suggestions();
                        }
                    }

                    ui.separator();

                    // Tabs: All, Dictionary, Thesaurus, Names
                    for tab in [
                        DictionaryTab::All,
                        DictionaryTab::Dictionary,
                        DictionaryTab::Thesaurus,
                        DictionaryTab::Names,
                    ] {
                        let r = ui.selectable_value(&mut state.tab, tab, tab.label());
                        self.control_rects
                            .insert(format!("Dictionary Tab {}", tab.label()), r.rect);
                    }
                });

                // 3. Quick Suggestion Pills
                if !state.suggestions.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Suggestions:").small().weak());
                        for sugg in &state.suggestions {
                            let is_active = state
                                .current
                                .as_ref()
                                .is_some_and(|c| c.lemma.eq_ignore_ascii_case(sugg));
                            let pill = egui::Button::new(RichText::new(sugg).small()).small().fill(
                                if is_active {
                                    ui.visuals().selection.bg_fill
                                } else {
                                    ui.visuals().extreme_bg_color
                                },
                            );
                            if ui.add(pill).clicked() {
                                navigate_to_word = Some(sugg.clone());
                            }
                        }
                    });
                }

                ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let larger = ui
                            .button("A+")
                            .on_hover_text("Increase dictionary text size");
                        self.control_rects
                            .insert("Dictionary Text Larger".into(), larger.rect);
                        if larger.clicked() {
                            state.text_scale = (state.text_scale + 0.1).min(2.0);
                        }

                        ui.label(format!("{}%", (state.text_scale * 100.0).round() as u32));

                        let smaller = ui
                            .button("A−")
                            .on_hover_text("Decrease dictionary text size");
                        self.control_rects
                            .insert("Dictionary Text Smaller".into(), smaller.rect);
                        if smaller.clicked() {
                            state.text_scale = (state.text_scale - 0.1).max(0.8);
                        }
                        ui.label(RichText::new("Text size").weak());
                    });
                });
                ui.separator();

                // 4. Main Scrollable Content Area
                let content_height = height - 120.0;
                egui::ScrollArea::vertical()
                    .id_salt("dictionary-content-scroll")
                    .max_height(content_height)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(width - 24.0);
                        for font in ui.style_mut().text_styles.values_mut() {
                            font.size *= state.text_scale;
                        }

                        if let Some(res) = &state.current {
                            render_lookup_result(
                                ui,
                                res,
                                state.tab,
                                &mut state.selected_synonym,
                                state.target,
                                &mut navigate_to_word,
                                &mut replace_with,
                                state.text_scale,
                            );
                        } else if state.query.trim().is_empty() {
                            render_empty_welcome(ui, &mut navigate_to_word);
                        } else {
                            render_not_found(
                                ui,
                                &state.query,
                                &state.suggestions,
                                &mut navigate_to_word,
                            );
                        }
                    });

                ui.separator();

                // 5. Footer: Target in script and Replace button
                ui.horizontal(|ui| {
                    if let Some(target) = state.target {
                        if !state.target_text.is_empty() {
                            ui.label(
                                RichText::new(format!(
                                    "Selected in script: \"{}\"",
                                    state.target_text
                                ))
                                .weak(),
                            );
                        } else {
                            ui.label(RichText::new("Target cursor active in script").weak());
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(syn) = &state.selected_synonym {
                                let btn = ui.button(
                                    RichText::new(format!("Replace with \"{syn}\"")).strong(),
                                );
                                self.control_rects
                                    .insert("Dictionary Replace In Script".into(), btn.rect);
                                if btn.clicked() {
                                    replace_with = Some((target, syn.clone()));
                                }
                            } else {
                                ui.label(
                                    RichText::new("(Select a synonym above to replace)")
                                        .small()
                                        .weak(),
                                );
                            }
                        });
                    } else if let Some(res) = &state.current {
                        let mut sources = Vec::new();
                        if !res.senses.is_empty() {
                            sources.push(format!("{} WordNet sense(s)", res.senses.len()));
                        }
                        if !res.roget.is_empty() {
                            sources.push("Roget 1911".to_string());
                        }
                        if res.fallows.is_some() {
                            sources.push("Fallows 1898".to_string());
                        }
                        if res.ordway.is_some() {
                            sources.push("Ordway 1913".to_string());
                        }
                        if res.webster1828.is_some() {
                            sources.push("Webster 1828".to_string());
                        }
                        if res
                            .webster
                            .as_ref()
                            .is_some_and(|entry| !entry.entries.is_empty())
                        {
                            sources.push("Webster 1913".to_string());
                        }
                        if res
                            .wiktionary
                            .as_ref()
                            .is_some_and(|entry| !entry.definitions.is_empty())
                        {
                            sources.push("Wiktionary".to_string());
                        }
                        if res.name_info.is_some() {
                            sources.push("NameNet".to_string());
                        }
                        let summary = if sources.is_empty() {
                            "No entries found".to_string()
                        } else {
                            sources.join(" · ")
                        };
                        ui.label(RichText::new(summary).weak());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("Copy Word").clicked() {
                                ctx.copy_text(res.lemma.clone());
                                self.status = format!("Copied \"{}\"", res.lemma);
                            }
                        });
                    }
                });
            });

        self.control_rects
            .insert("Dictionary Thesaurus Window".into(), modal.response.rect);
        close |= modal.should_close();
        self.dictionary_text_scale = state.text_scale;

        if let Some(word) = navigate_to_word {
            state.navigate_to(&word);
        }

        if let Some((target, rep)) = replace_with
            && self.replace_in_script(ctx, target, &rep)
        {
            close = true;
        }

        if close {
            self.restore_name_target(ctx, state.target);
        } else {
            self.dictionary = Some(state);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn render_lookup_result(
    ui: &mut egui::Ui,
    res: &LookupResult,
    tab: DictionaryTab,
    selected_synonym: &mut Option<String>,
    target: Option<InsertTarget>,
    navigate_to_word: &mut Option<String>,
    replace_with: &mut Option<(InsertTarget, String)>,
    text_scale: f32,
) {
    // A. Headword & Metadata
    ui.horizontal(|ui| {
        ui.heading(RichText::new(&res.lemma).size(24.0 * text_scale).strong());
        if res.is_inflection {
            ui.label(
                RichText::new(format!("(inflected form of \"{}\")", res.lemma))
                    .italics()
                    .weak(),
            );
        }
    });

    ui.add_space(4.0);

    // B. Character Name Banner (if present and tab matches)
    if (tab == DictionaryTab::All || tab == DictionaryTab::Names)
        && let Some(name_info) = &res.name_info
    {
        render_name_banner(ui, name_info);
        ui.add_space(8.0);
    }

    // C. Thesaurus Section (Synonyms & Antonyms)
    if tab == DictionaryTab::All || tab == DictionaryTab::Thesaurus {
        let syns = res.all_synonyms();
        let ants = res.all_antonyms();

        if !syns.is_empty()
            || !ants.is_empty()
            || !res.roget.is_empty()
            || res.fallows.is_some()
            || res.ordway.is_some()
        {
            egui::Frame::group(ui.style())
                .inner_margin(egui::Margin::same(10))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("THESAURUS")
                            .small()
                            .strong()
                            .color(theme::accent_color(ui.visuals().dark_mode)),
                    );
                    ui.add_space(4.0);

                    if !syns.is_empty() {
                        ui.label(RichText::new(format!("Synonyms ({}):", syns.len())).strong());
                        ui.horizontal_wrapped(|ui| {
                            for syn in &syns {
                                let is_selected =
                                    selected_synonym.as_ref().is_some_and(|s| s == syn);
                                let btn =
                                    egui::Button::new(RichText::new(syn).size(13.0 * text_scale))
                                        .fill(if is_selected {
                                            ui.visuals().selection.bg_fill
                                        } else {
                                            ui.visuals().extreme_bg_color
                                        });

                                let r = ui.add(btn);
                                if r.clicked() {
                                    *selected_synonym = Some(syn.clone());
                                }
                                if r.double_clicked() {
                                    if let Some(tgt) = target {
                                        *replace_with = Some((tgt, syn.clone()));
                                    } else {
                                        *navigate_to_word = Some(syn.clone());
                                    }
                                }
                                r.on_hover_text(if target.is_some() {
                                    "Click to select · Double-click to replace in script"
                                } else {
                                    "Click to select · Double-click to look up"
                                });
                            }
                        });
                        ui.add_space(6.0);
                    }

                    if !ants.is_empty() {
                        ui.label(RichText::new(format!("Antonyms ({}):", ants.len())).strong());
                        ui.horizontal_wrapped(|ui| {
                            for ant in &ants {
                                let btn =
                                    egui::Button::new(RichText::new(ant).size(13.0 * text_scale))
                                        .fill(Color32::from_rgb(60, 40, 50));
                                if ui.add(btn).clicked() {
                                    *navigate_to_word = Some(ant.clone());
                                }
                            }
                        });
                    }
                    if let Some(entry) = &res.fallows {
                        ui.add_space(6.0);
                        ui.hyperlink_to(
                            "Samuel Fallows’ Synonyms and Antonyms (1898)",
                            "https://www.gutenberg.org/ebooks/51155",
                        );
                        ui.horizontal_wrapped(|ui| {
                            for reference in entry.senses.iter().flat_map(|sense| &sense.references)
                            {
                                if ui.small_button(format!("See {reference}")).clicked() {
                                    *navigate_to_word = Some(reference.clone());
                                }
                            }
                        });
                    }
                    if let Some(entry) = &res.ordway {
                        ui.add_space(6.0);
                        ui.hyperlink_to(
                            "Edith B. Ordway’s Synonyms and Antonyms (1913)",
                            "https://www.gutenberg.org/ebooks/73237",
                        );
                        ui.horizontal_wrapped(|ui| {
                            for reference in entry.senses.iter().flat_map(|sense| &sense.references)
                            {
                                if ui.small_button(format!("See {reference}")).clicked() {
                                    *navigate_to_word = Some(reference.clone());
                                }
                            }
                        });
                    }
                    if !res.roget.is_empty() {
                        ui.add_space(8.0);
                        ui.label(RichText::new("Roget’s Thesaurus (1911)").strong());
                        ui.label(RichText::new("Related words by concept").small().weak());
                        for concept in &res.roget {
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(format!("{}. {}", concept.number, concept.title))
                                    .italics(),
                            );
                            ui.horizontal_wrapped(|ui| {
                                for term in concept.related_terms(&res.lemma, 24) {
                                    let response = ui.add(egui::Button::new(
                                        RichText::new(term).size(13.0 * text_scale),
                                    ));
                                    if response.clicked() {
                                        *navigate_to_word = Some(term.to_owned());
                                    }
                                    if response.double_clicked()
                                        && let Some(tgt) = target
                                    {
                                        *replace_with = Some((tgt, term.to_owned()));
                                    }
                                }
                            });
                        }
                        ui.hyperlink_to(
                            "Roget source notes",
                            "https://www.gutenberg.org/ebooks/22",
                        );
                    }
                });

            ui.add_space(8.0);
        }
    }

    // D. Dictionary Definitions Section
    if tab == DictionaryTab::All || tab == DictionaryTab::Dictionary {
        let has_wiktionary_definitions = res
            .wiktionary
            .as_ref()
            .is_some_and(|entry| !entry.definitions.is_empty());
        if res.senses.is_empty()
            && !has_wiktionary_definitions
            && res.webster.is_none()
            && res.webster1828.is_none()
        {
            if tab == DictionaryTab::Dictionary {
                ui.label(
                    RichText::new("No dictionary definitions found for this entry.")
                        .italics()
                        .weak(),
                );
            }
        } else {
            ui.label(
                RichText::new("DEFINITIONS")
                    .small()
                    .strong()
                    .color(Color32::from_rgb(70, 140, 200)),
            );
            ui.add_space(4.0);

            if !res.senses.is_empty() {
                ui.label(RichText::new("Open English WordNet").small().weak());
                ui.add_space(3.0);

                // Group senses by part of speech
                for pos in [
                    PartOfSpeech::Noun,
                    PartOfSpeech::Verb,
                    PartOfSpeech::Adjective,
                    PartOfSpeech::Adverb,
                ] {
                    let pos_senses: Vec<&SynsetEntry> =
                        res.senses.iter().filter(|s| s.pos == pos).collect();
                    if pos_senses.is_empty() {
                        continue;
                    }

                    ui.horizontal(|ui| {
                        let badge_color = match pos {
                            PartOfSpeech::Noun => Color32::from_rgb(60, 120, 200),
                            PartOfSpeech::Verb => Color32::from_rgb(50, 150, 100),
                            PartOfSpeech::Adjective => Color32::from_rgb(160, 80, 180),
                            PartOfSpeech::Adverb => theme::secondary_accent(ui.visuals().dark_mode),
                        };
                        ui.label(
                            RichText::new(pos.as_str())
                                .strong()
                                .color(badge_color)
                                .size(15.0 * text_scale),
                        );
                        ui.label(
                            RichText::new(format!("({} senses)", pos_senses.len()))
                                .small()
                                .weak(),
                        );
                    });

                    ui.add_space(2.0);

                    for (idx, sense) in pos_senses.iter().enumerate() {
                        render_sense_card(ui, idx + 1, sense, navigate_to_word, text_scale);
                        ui.add_space(4.0);
                    }

                    ui.add_space(6.0);
                }
            }

            if let Some(entry) = &res.wiktionary
                && !entry.definitions.is_empty()
            {
                ui.add_space(5.0);
                ui.label(RichText::new("Wiktionary").small().weak());
                ui.horizontal_wrapped(|ui| {
                    for part_of_speech in &entry.parts_of_speech {
                        ui.label(
                            RichText::new(part_of_speech)
                                .small()
                                .strong()
                                .color(Color32::from_rgb(90, 150, 190)),
                        );
                    }
                    if let Some(pronunciation) = &entry.pronunciation {
                        ui.label(RichText::new(pronunciation).italics().weak());
                    }
                });

                const MAX_WIKTIONARY_DEFINITIONS: usize = 24;
                for (index, definition) in entry
                    .definitions
                    .iter()
                    .take(MAX_WIKTIONARY_DEFINITIONS)
                    .enumerate()
                {
                    ui.horizontal_top(|ui| {
                        ui.label(RichText::new(format!("{}. ", index + 1)).weak());
                        ui.add(egui::Label::new(definition).wrap());
                    });
                }
                if entry.definitions.len() > MAX_WIKTIONARY_DEFINITIONS {
                    ui.label(
                        RichText::new(format!(
                            "Showing {MAX_WIKTIONARY_DEFINITIONS} of {} definitions",
                            entry.definitions.len()
                        ))
                        .small()
                        .weak(),
                    );
                }
                if !entry.forms.is_empty() {
                    const MAX_WIKTIONARY_FORMS: usize = 16;
                    let forms = entry
                        .forms
                        .iter()
                        .take(MAX_WIKTIONARY_FORMS)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ");
                    let extra_forms = entry.forms.len().saturating_sub(MAX_WIKTIONARY_FORMS);
                    ui.label(
                        RichText::new(if extra_forms == 0 {
                            format!("Forms: {forms}")
                        } else {
                            format!("Forms: {forms}, … (+{extra_forms} more)")
                        })
                        .small()
                        .weak(),
                    );
                }
            }

            if let Some(entry) = &res.webster1828 {
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Webster’s American Dictionary (1828)")
                        .small()
                        .weak(),
                );
                for (index, definition) in entry.entries.iter().enumerate() {
                    if index > 0 {
                        ui.add_space(8.0);
                    }
                    for paragraph in definition.split("\n\n") {
                        ui.label(RichText::new(paragraph).size(14.0 * text_scale));
                        ui.add_space(3.0);
                    }
                }
                ui.hyperlink_to(
                    RichText::new("Webster 1828 data by akaitsurugi · CC BY-SA 4.0")
                        .small()
                        .weak(),
                    "https://github.com/akaitsurugi/webster1828",
                );
            }

            if let Some(entry) = &res.webster
                && !entry.entries.is_empty()
            {
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Webster’s Revised Unabridged Dictionary (1913)")
                        .small()
                        .weak(),
                );
                for (index, definition) in entry.entries.iter().enumerate() {
                    if index > 0 {
                        ui.add_space(8.0);
                    }
                    render_webster_entry(ui, definition, text_scale);
                }
                ui.hyperlink_to(
                    RichText::new("Public-domain source and data notes")
                        .small()
                        .weak(),
                    "https://github.com/ahacop/websters-dict-1913-stardict",
                );
            }
        }
    }

    if res.wiktionary.is_some() && tab != DictionaryTab::Names {
        ui.hyperlink_to(
            RichText::new(
                "Wiktionary contributors · compact data by Teal Dulcet · CC BY-SA / GFDL",
            )
            .small()
            .weak(),
            "https://en.wiktionary.org/wiki/Wiktionary:Copyrights",
        );
    }
}

fn render_name_banner(ui: &mut egui::Ui, name_info: &CharacterNameInfo) {
    egui::Frame::group(ui.style())
        .inner_margin(egui::Margin::same(10))
        .fill(Color32::from_rgba_premultiplied(40, 70, 110, 50))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("👤 Character Name Profile")
                        .strong()
                        .color(Color32::from_rgb(100, 180, 240)),
                );
                ui.label(RichText::new("· Scrupulous Names Database").small().weak());
            });

            ui.add_space(4.0);

            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Gender:").strong());
                let gender_color = match name_info.gender {
                    "Female" => Color32::from_rgb(230, 130, 180),
                    "Male" => Color32::from_rgb(120, 170, 240),
                    _ => Color32::from_rgb(200, 190, 120),
                };
                ui.label(RichText::new(name_info.gender).strong().color(gender_color));

                ui.add_space(16.0);

                ui.label(RichText::new("Cultural Origin(s):").strong());
                for (i, c) in name_info.cultures.iter().enumerate() {
                    let sep = if i + 1 < name_info.cultures.len() {
                        ", "
                    } else {
                        ""
                    };
                    ui.label(RichText::new(format!("{c}{sep}")).italics());
                }
            });
        });
}

fn render_sense_card(
    ui: &mut egui::Ui,
    num: usize,
    sense: &SynsetEntry,
    navigate_to_word: &mut Option<String>,
    text_scale: f32,
) {
    ui.horizontal_top(|ui| {
        ui.label(
            RichText::new(format!("{num}."))
                .strong()
                .size(13.0 * text_scale),
        );
        ui.add(egui::Label::new(RichText::new(&sense.definition).size(13.5 * text_scale)).wrap());
    });

    // Examples
    for ex in &sense.examples {
        ui.horizontal_top(|ui| {
            ui.add_space(16.0);
            ui.add(egui::Label::new(RichText::new(format!("\"{ex}\"")).italics().weak()).wrap());
        });
    }

    // Categories / Hypernyms
    if !sense.hypernyms.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            ui.label(RichText::new("Category:").small().weak());
            for hyp in &sense.hypernyms {
                if ui
                    .add(egui::Button::new(RichText::new(hyp).small()).small())
                    .clicked()
                {
                    *navigate_to_word = Some(hyp.clone());
                }
            }
        });
    }

    // Synset Words (if more than 1)
    if sense.words.len() > 1 {
        ui.horizontal_wrapped(|ui| {
            ui.add_space(16.0);
            ui.label(RichText::new("Also:").small().weak());
            for w in &sense.words {
                if ui
                    .add(egui::Button::new(RichText::new(w).small()).small())
                    .clicked()
                {
                    *navigate_to_word = Some(w.clone());
                }
            }
        });
    }
}

struct WebsterHeader<'a> {
    part_of_speech: &'static str,
    pronunciation: Option<&'a str>,
    metadata: &'a str,
    notes: &'a str,
    body: &'a str,
}

fn parse_webster_header(text: &str) -> Option<WebsterHeader<'_>> {
    let search_end = text.find('[').unwrap_or(text.len());
    let searchable = text.get(..search_end)?;
    const PARTS_OF_SPEECH: &[(&str, &str)] = &[
        ("v. t.", "verb"),
        ("v. i.", "verb"),
        ("adj.", "adjective"),
        ("adv.", "adverb"),
        ("prep.", "preposition"),
        ("conj.", "conjunction"),
        ("pron.", "pronoun"),
        ("interj.", "interjection"),
        ("aux.", "auxiliary verb"),
        ("art.", "article"),
        ("part.", "particle"),
        ("a.", "adjective"),
        ("n.", "noun"),
        ("v.", "verb"),
    ];

    for (abbreviation, label) in PARTS_OF_SPEECH {
        let marker = format!(", {abbreviation}");
        let Some(marker_start) = searchable.find(&marker) else {
            continue;
        };
        let pos_end = marker_start + marker.len();
        let pronunciation = searchable
            .find('/')
            .and_then(|start| searchable.get(start + 1..))
            .and_then(|rest| rest.find('/').and_then(|end| rest.get(..end)));
        let remainder = text.get(pos_end..)?;
        let bracket_start = remainder.find('[').unwrap_or(remainder.len());
        let metadata = remainder.get(..bracket_start)?.trim();
        if bracket_start == remainder.len() {
            return Some(WebsterHeader {
                part_of_speech: label,
                pronunciation,
                metadata: "",
                notes: "",
                body: remainder.trim(),
            });
        }

        let mut notes_end = bracket_start;
        loop {
            let Some(open) = remainder.get(notes_end..)?.find('[') else {
                break;
            };
            let open = notes_end + open;
            let mut depth = 0usize;
            let mut close = None;
            for (offset, character) in remainder.get(open..)?.char_indices() {
                match character {
                    '[' => depth += 1,
                    ']' => {
                        depth = depth.saturating_sub(1);
                        if depth == 0 {
                            close = Some(open + offset + character.len_utf8());
                            break;
                        }
                    }
                    _ => {}
                }
            }
            let Some(close) = close else {
                break;
            };
            notes_end = close;
            let after_notes = remainder.get(notes_end..)?.trim_start();
            let consumed_spaces = remainder
                .get(notes_end..)?
                .len()
                .saturating_sub(after_notes.len());
            notes_end += consumed_spaces;
            if !after_notes.starts_with('[') {
                break;
            }
        }

        let notes = remainder.get(bracket_start..notes_end)?.trim();
        let body = remainder.get(notes_end..)?.trim();
        return Some(WebsterHeader {
            part_of_speech: label,
            pronunciation,
            metadata,
            notes,
            body,
        });
    }
    None
}

fn numbered_webster_sense(text: &str) -> Option<(usize, &str)> {
    let text = text.trim_start();
    let dot = text.find('.')?;
    let number = text.get(..dot)?.parse::<usize>().ok()?;
    let definition = text.get(dot + 1..)?.trim_start();
    Some((number, definition))
}

/// Entries can contain several headwords, each with an inline definition
/// or a standalone pronunciation/etymology followed by numbered senses.
pub(crate) fn webster_definitions(entry: &str) -> impl Iterator<Item = &str> {
    let mut after_header = true;
    entry
        .split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .filter_map(move |paragraph| {
            if let Some((_, definition)) = numbered_webster_sense(paragraph) {
                after_header = false;
                return (!definition.is_empty()).then_some(definition);
            }
            if paragraph.contains('/')
                && let Some(header) = parse_webster_header(paragraph)
            {
                // A usage label such as [Poetic] can follow the definition.
                let body = if header.metadata.starts_with(char::is_uppercase)
                    && !header.metadata.contains(';')
                {
                    header.metadata
                } else {
                    header.body
                };
                after_header = body.is_empty();
                return (!after_header).then_some(body);
            }
            std::mem::take(&mut after_header).then_some(paragraph)
        })
}

fn render_webster_entry(ui: &mut egui::Ui, entry: &str, text_scale: f32) {
    let mut rendered_header = false;
    for paragraph in entry
        .split("\n\n")
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        if let Some(header) = parse_webster_header(paragraph) {
            if rendered_header {
                ui.add_space(6.0);
            }
            rendered_header = true;
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(header.part_of_speech)
                        .strong()
                        .color(Color32::from_rgb(90, 150, 190))
                        .size(14.0 * text_scale),
                );
                if let Some(pronunciation) = header.pronunciation {
                    ui.label(
                        RichText::new(format!("/{pronunciation}/"))
                            .italics()
                            .weak()
                            .size(13.0 * text_scale),
                    );
                }
                if !header.metadata.is_empty() {
                    ui.label(
                        RichText::new(header.metadata)
                            .small()
                            .weak()
                            .size(12.0 * text_scale),
                    );
                }
            });
            if !header.notes.is_empty() {
                ui.add(
                    egui::Label::new(RichText::new(header.notes).weak().size(12.0 * text_scale))
                        .wrap(),
                );
            }
            if !header.body.is_empty() {
                render_webster_paragraph(ui, header.body, Some(1), text_scale);
            }
        } else if let Some((number, definition)) = numbered_webster_sense(paragraph) {
            render_webster_paragraph(ui, definition, Some(number), text_scale);
        } else {
            render_webster_paragraph(ui, paragraph, None, text_scale);
        }
    }
}

fn render_webster_paragraph(ui: &mut egui::Ui, text: &str, number: Option<usize>, text_scale: f32) {
    if let Some(number) = number {
        ui.horizontal_top(|ui| {
            ui.label(
                RichText::new(format!("{number}."))
                    .strong()
                    .size(13.0 * text_scale),
            );
            ui.add(egui::Label::new(RichText::new(text).size(13.5 * text_scale)).wrap());
        });
        return;
    }

    if let Some((label, remainder)) = ["Syn:", "Usage:", "Note:"]
        .iter()
        .find_map(|label| text.strip_prefix(label).map(|rest| (*label, rest.trim())))
    {
        ui.horizontal_top(|ui| {
            ui.add_space(14.0);
            ui.label(RichText::new(label).small().strong().weak());
            ui.add(
                egui::Label::new(RichText::new(remainder).weak().size(12.5 * text_scale)).wrap(),
            );
        });
    } else if let Some(term_end) = text.find('}')
        && text.starts_with('{')
    {
        ui.horizontal_top(|ui| {
            ui.add_space(14.0);
            ui.label(
                RichText::new(text.get(..=term_end).unwrap_or(text))
                    .strong()
                    .size(12.5 * text_scale),
            );
            if let Some(remainder) = text.get(term_end + 1..).map(str::trim)
                && !remainder.is_empty()
            {
                ui.add(egui::Label::new(RichText::new(remainder).size(12.5 * text_scale)).wrap());
            }
        });
    } else if let Some((quotation, attribution)) = text.rsplit_once(" —")
        && !quotation.is_empty()
        && !attribution.is_empty()
        && attribution.chars().count() <= 30
    {
        ui.horizontal_top(|ui| {
            ui.add_space(16.0);
            ui.add(
                egui::Label::new(RichText::new(text).italics().weak().size(12.5 * text_scale))
                    .wrap(),
            );
        });
    } else {
        ui.add(egui::Label::new(RichText::new(text).size(13.5 * text_scale)).wrap());
    }
}

fn render_empty_welcome(ui: &mut egui::Ui, navigate_to_word: &mut Option<String>) {
    ui.vertical_centered(|ui| {
        ui.add_space(30.0);
        ui.heading("Search the Offline Dictionary & Thesaurus");
        ui.add_space(8.0);
        ui.label("Over 160,000 English words, 120,000 synsets, and 204,000 character names.");
        ui.label("Includes definitions, parts of speech, usage examples, synonyms, antonyms, and name origins.");
        ui.add_space(20.0);

        ui.label(RichText::new("Common screenplay terms to explore:").strong());
        ui.add_space(6.0);

        ui.horizontal_wrapped(|ui| {
            for term in [
                "screenplay",
                "protagonist",
                "antagonist",
                "dialogue",
                "scene",
                "climax",
                "dramatic",
                "fade",
                "montage",
                "character",
                "Shakespeare",
                "Arthur",
            ] {
                if ui.button(term).clicked() {
                    *navigate_to_word = Some(term.to_string());
                }
            }
        });
    });
}

fn render_not_found(
    ui: &mut egui::Ui,
    query: &str,
    suggestions: &[String],
    navigate_to_word: &mut Option<String>,
) {
    ui.vertical_centered(|ui| {
        ui.add_space(20.0);
        ui.heading(format!("No entry found for \"{query}\""));
        ui.add_space(8.0);
        ui.label("Check the spelling or try searching for a base word.");

        if !suggestions.is_empty() {
            ui.add_space(16.0);
            ui.label(RichText::new("Did you mean:").strong());
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                for sugg in suggestions {
                    if ui.button(sugg).clicked() {
                        *navigate_to_word = Some(sugg.clone());
                    }
                }
            });
        }
    });
}
