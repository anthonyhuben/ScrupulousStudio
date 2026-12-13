//! Suggestion review using the shared Inspector and preferences window chrome.
use crate::{
    ControlRects, ScriptApp,
    icons::{self, Icon},
    inspector::section_header,
    settings_window,
    theme::Palette,
};
use egui::{Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use scrupulous_studio_doc::{Element, Id};
use scrupulous_suggest::{Issue, IssueKind, Options};

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ReviewIssue {
    pub paragraph: Id,
    pub source: String,
    pub location: String,
    pub issue: Issue,
}

impl ReviewIssue {
    fn word(&self) -> &str {
        self.source
            .get(self.issue.start..self.issue.end)
            .unwrap_or("")
    }

    fn matches_filter(&self, filter: usize) -> bool {
        match filter {
            1 => self.issue.kind == IssueKind::Spelling,
            2 => self.issue.kind != IssueKind::Spelling,
            _ => true,
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
struct ReviewStamp {
    generation: u64,
    dictionary: u64,
    spelling: bool,
    grammar: bool,
    options: Options,
    personal_dictionary: Vec<String>,
    ignored_words: Vec<String>,
}

impl ReviewStamp {
    fn new(app: &ScriptApp) -> Self {
        Self {
            generation: app.session.generation,
            dictionary: scrupulous_suggest::dictionary_generation(),
            spelling: app.check_spelling,
            grammar: app.check_grammar,
            options: app.proof_options,
            personal_dictionary: app.writer_preferences.personal_dictionary.clone(),
            ignored_words: app.writer_preferences.ignored_words.clone(),
        }
    }

    fn enabled(&self) -> bool {
        self.spelling
            || self.options.check_repeated_words
            || (self.grammar
                && (self.options.check_punctuation
                    || self.options.check_formatting
                    || self.options.check_grammar_rules
                    || self.options.check_word_choice
                    || self.options.avoid_contractions_in_action))
    }
}

pub(crate) struct ProofreadingReview {
    document: Id,
    pub issues: Vec<ReviewIssue>,
    pub selected: Option<usize>,
    pub filter: usize,
    pub replacement: String,
    suggestions: Vec<String>,
    ignored: Vec<ReviewIssue>,
    stamp: ReviewStamp,
    focus_requested: bool,
    error: Option<String>,
}

impl ProofreadingReview {
    fn new(app: &ScriptApp) -> Self {
        let mut review = Self {
            document: app.active_document,
            issues: Vec::new(),
            selected: None,
            filter: 0,
            replacement: String::new(),
            suggestions: Vec::new(),
            ignored: Vec::new(),
            stamp: ReviewStamp::new(app),
            focus_requested: false,
            error: None,
        };
        review.refresh(app);
        let start = app
            .session
            .document
            .paragraphs
            .iter()
            .position(|p| p.id == app.session.selected)
            .unwrap_or(0);
        let index = review.issues.iter().position(|issue| {
            app.session.document.paragraphs[start..]
                .iter()
                .any(|p| p.id == issue.paragraph)
        });
        review.select(index.or(review.selected));
        review
    }

    fn refresh(&mut self, app: &ScriptApp) {
        let previous = self.current().cloned();
        self.stamp = ReviewStamp::new(app);
        self.issues.clear();
        if self.stamp.enabled() {
            let characters: std::collections::HashSet<_> = app
                .session
                .document
                .characters()
                .into_keys()
                .map(|name| name.to_lowercase())
                .collect();
            for (index, paragraph) in app.session.document.paragraphs.iter().enumerate() {
                if paragraph.omitted || !paragraph.kind.is_printed() {
                    continue;
                }
                let options = app
                    .proof_options
                    .with_parenthetical(paragraph.kind == Element::Parenthetical);
                let issues = scrupulous_suggest::check_text_in_context_with_custom_words(
                    &paragraph.text,
                    &options,
                    app.check_grammar,
                    crate::proofing_context(&app.session.document, paragraph),
                    &app.writer_preferences.personal_dictionary,
                    &app.writer_preferences.ignored_words,
                );
                for issue in issues {
                    let Some(word) = paragraph.text.get(issue.start..issue.end) else {
                        continue;
                    };
                    if issue.kind == IssueKind::Spelling
                        && (!app.check_spelling || characters.contains(&word.to_lowercase()))
                    {
                        continue;
                    }
                    let entry = ReviewIssue {
                        paragraph: paragraph.id,
                        source: paragraph.text.clone(),
                        location: format!(
                            "{} · Paragraph {}",
                            app.session.document.element_name(paragraph),
                            index + 1
                        ),
                        issue,
                    };
                    if !self.ignored.contains(&entry) {
                        self.issues.push(entry);
                    }
                }
            }
        }
        let visible = self.visible_indices();
        let selected = previous
            .as_ref()
            .and_then(|old| {
                visible.iter().copied().find(|&index| {
                    let entry = &self.issues[index];
                    entry.paragraph == old.paragraph && entry.issue == old.issue
                })
            })
            .or_else(|| {
                let index = self.selected.unwrap_or(0);
                visible.iter().copied().find(|&i| i >= index)
            })
            .or_else(|| visible.last().copied());
        self.select(selected);
    }

    pub fn current(&self) -> Option<&ReviewIssue> {
        self.selected.and_then(|index| self.issues.get(index))
    }

    fn visible_indices(&self) -> Vec<usize> {
        self.issues
            .iter()
            .enumerate()
            .filter_map(|(index, issue)| issue.matches_filter(self.filter).then_some(index))
            .collect()
    }

    fn select(&mut self, index: Option<usize>) {
        self.selected = index;
        self.suggestions = self.current().map_or_else(Vec::new, |entry| {
            if entry.issue.kind == IssueKind::Spelling {
                scrupulous_suggest::suggest(entry.word(), 5)
            } else {
                entry.issue.suggestions.clone()
            }
        });
        self.replacement = self
            .suggestions
            .first()
            .cloned()
            .unwrap_or_else(|| self.current().map_or("", ReviewIssue::word).to_string());
        self.focus_requested = true;
        self.error = None;
    }

    fn navigate(&mut self, forward: bool) {
        let visible = self.visible_indices();
        if visible.is_empty() {
            return;
        }
        let position = visible
            .iter()
            .position(|index| Some(*index) == self.selected)
            .unwrap_or(0);
        let next = if forward {
            (position + 1) % visible.len()
        } else {
            (position + visible.len() - 1) % visible.len()
        };
        self.select(Some(visible[next]));
    }
}

#[derive(Clone, Copy)]
enum ReviewAction {
    Replace,
    IgnoreOnce,
    IgnoreAll,
    AddWord,
    Recheck,
    Preferences,
    ShowAll,
}

impl ScriptApp {
    /// Open the review window, or advance to the next suggestion when already open.
    pub fn next_proofing_issue(&mut self) {
        if !self.has_document() {
            return;
        }
        self.show_script_view();
        if let Some(review) = &mut self.proofreading {
            review.navigate(true);
        } else {
            self.proofreading = Some(ProofreadingReview::new(self));
        }
        if let Some(entry) = self
            .proofreading
            .as_ref()
            .and_then(|r| r.current())
            .cloned()
        {
            self.select(entry.paragraph);
            self.status = format!(
                "{}: \"{}\" · {}",
                kind_label(entry.issue.kind),
                entry.word(),
                entry.issue.message
            );
        } else {
            self.status = "Spelling and grammar review ready.".into();
        }
    }

    pub(crate) fn close_proofreading(&mut self, ctx: &egui::Context) {
        self.proofreading = None;
        ctx.memory_mut(|memory| {
            memory.request_focus(egui::Id::unique(("paragraph", self.session.selected)));
        });
    }

    pub(crate) fn proofreading_window(&mut self, ctx: &egui::Context) {
        let Some(mut review) = self.proofreading.take() else {
            return;
        };
        if !self.has_document() || review.document != self.active_document {
            return;
        }
        if review.stamp != ReviewStamp::new(self) {
            review.refresh(self);
        }
        let palette = self.palette();
        let accent = self.inspector_accent();
        let window = settings_window::SettingsWindow::new(ctx, 760.0, 430.0);
        let mut close = false;
        let mut action = None;
        let modal = window
            .modal(ctx, "spelling-grammar-window", palette)
            .show(ctx, |ui| {
                window.begin(ui, palette, accent);
                close = settings_window::header(
                    ui,
                    "Spelling & Grammar",
                    "Proofreading Close",
                    &mut self.control_rects,
                    palette,
                );
                let before = review.filter;
                settings_window::tabs(
                    ui,
                    &[
                        (Icon::OutlineList, "All Suggestions"),
                        (Icon::Find, "Spelling"),
                        (Icon::ScriptPage, "Grammar & Style"),
                    ],
                    &mut review.filter,
                    "Proofreading Filter",
                    &mut self.control_rects,
                    palette,
                    accent,
                );
                if review.filter != before {
                    let selected = review
                        .selected
                        .filter(|&index| review.issues[index].matches_filter(review.filter))
                        .or_else(|| review.visible_indices().first().copied());
                    review.select(selected);
                }
                let count = review.visible_indices().len();
                settings_window::context(
                    ui,
                    "DOCUMENT REVIEW",
                    &format!(
                        "{count} suggestion{} remaining",
                        if count == 1 { "" } else { "s" }
                    ),
                    palette,
                    accent,
                );
                let body = window.body(ui);
                self.control_rects
                    .insert("Proofreading Content".into(), body);
                let detail = if window.width >= 620.0 && !review.issues.is_empty() {
                    let queue =
                        Rect::from_min_max(body.min, Pos2::new(body.left() + 220.0, body.bottom()));
                    let mut queue_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt("proofreading-queue-container")
                            .max_rect(queue),
                    );
                    queue_ui.set_clip_rect(queue.intersect(ui.clip_rect()));
                    review_queue(
                        &mut queue_ui,
                        &mut review,
                        &mut self.control_rects,
                        palette,
                        accent,
                    );
                    ui.painter().vline(
                        queue.right(),
                        body.y_range(),
                        Stroke::new(1.0, palette.line),
                    );
                    Rect::from_min_max(Pos2::new(queue.right() + 1.0, body.top()), body.max)
                } else {
                    body
                };
                {
                    let mut detail_ui = ui.new_child(
                        egui::UiBuilder::new()
                            .id_salt("proofreading-detail-container")
                            .max_rect(detail),
                    );
                    detail_ui.set_clip_rect(detail.intersect(ui.clip_rect()));
                    settings_window::scroll(
                        &mut detail_ui,
                        ("proofreading-detail", review.selected, review.filter),
                        |ui| {
                            if review.current().is_some() {
                                action = review_detail(
                                    ui,
                                    &mut review,
                                    &mut self.control_rects,
                                    palette,
                                    accent,
                                );
                            } else {
                                action = empty_review(
                                    ui,
                                    &review,
                                    &mut self.control_rects,
                                    palette,
                                    accent,
                                );
                            }
                            if let Some(error) = &review.error {
                                ui.label(
                                    RichText::new(error).color(Color32::from_rgb(216, 92, 82)),
                                );
                            }
                        },
                    );
                }
                close |= review_footer(ui, &mut review, &mut self.control_rects, palette, accent);
            });
        self.control_rects
            .insert("Proofreading Window".into(), modal.response.rect);
        if let Some(action) = action {
            if matches!(action, ReviewAction::Preferences) {
                self.writer_preferences_preview_section(4);
                return;
            }
            self.apply_review_action(ctx, &mut review, action);
        }
        if review.focus_requested {
            review.focus_requested = false;
            if let Some(entry) = review.current() {
                self.select(entry.paragraph);
                let start = entry.source[..entry.issue.start].chars().count();
                let end = entry.source[..entry.issue.end].chars().count();
                self.active_selection = Some((entry.paragraph, start, end));
                self.multi_selection = None;
                self.all_selected = false;
                self.pending_cursor = None;
                let id = egui::Id::unique(("paragraph", entry.paragraph));
                let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(start),
                        egui::text::CCursor::new(end),
                    )));
                state.store(ctx, id);
            }
        }
        if close || modal.should_close() {
            self.close_proofreading(ctx);
        } else {
            self.proofreading = Some(review);
        }
    }

    fn apply_review_action(
        &mut self,
        ctx: &egui::Context,
        review: &mut ProofreadingReview,
        action: ReviewAction,
    ) {
        if matches!(action, ReviewAction::ShowAll) {
            review.filter = 0;
            review.select((!review.issues.is_empty()).then_some(0));
            return;
        }
        if matches!(action, ReviewAction::Recheck) {
            review.ignored.clear();
            review.refresh(self);
            return;
        }
        let Some(entry) = review.current().cloned() else {
            return;
        };
        // Native menu actions and document switches can change the target while a modal is open.
        if self.active_document != review.document
            || self
                .session
                .document
                .paragraph(entry.paragraph)
                .is_none_or(|p| p.omitted || p.text != entry.source)
        {
            review.refresh(self);
            return;
        }
        match action {
            ReviewAction::Replace => {
                let mut text = entry.source.clone();
                text.replace_range(entry.issue.start..entry.issue.end, &review.replacement);
                self.session.end_typing_group();
                if let Err(error) =
                    self.session
                        .execute(scrupulous_studio_engine::Command::SetText {
                            id: entry.paragraph,
                            text: text.clone(),
                        })
                {
                    review.error = Some(error.to_string());
                    return;
                }
                self.session.end_typing_group();
                let position = entry.source[..entry.issue.start].chars().count()
                    + review.replacement.chars().count();
                let id = egui::Id::unique(("paragraph", entry.paragraph));
                let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::one(
                        egui::text::CCursor::new(position),
                    )));
                state.store(ctx, id);
                self.active_selection = None;
                self.pending_cursor = None;
                // Keep Ignore Once decisions for unaffected ranges after a replacement shifts text.
                let removed = entry.issue.end - entry.issue.start;
                let inserted = review.replacement.len();
                review.ignored.retain_mut(|ignored| {
                    if ignored.paragraph != entry.paragraph {
                        return true;
                    }
                    if ignored.issue.end <= entry.issue.start {
                        ignored.source = text.clone();
                        true
                    } else if ignored.issue.start >= entry.issue.end {
                        ignored.issue.start = ignored.issue.start - removed + inserted;
                        ignored.issue.end = ignored.issue.end - removed + inserted;
                        ignored.source = text.clone();
                        true
                    } else {
                        false
                    }
                });
                self.status = "Suggestion replaced.".into();
            }
            ReviewAction::IgnoreOnce => review.ignored.push(entry),
            ReviewAction::IgnoreAll => scrupulous_suggest::ignore_word(entry.word()),
            ReviewAction::AddWord => scrupulous_suggest::add_word(entry.word()),
            ReviewAction::Recheck | ReviewAction::Preferences | ReviewAction::ShowAll => return,
        }
        review.refresh(self);
        if review.issues.is_empty() {
            self.status = "Spelling and grammar review complete.".into();
        }
    }
}

fn kind_label(kind: IssueKind) -> &'static str {
    match kind {
        IssueKind::Spelling => "Spelling",
        IssueKind::Grammar => "Grammar",
        IssueKind::Redundancy => "Redundancy",
        IssueKind::Style => "Style",
        IssueKind::Formatting => "Formatting",
    }
}

fn review_queue(
    ui: &mut egui::Ui,
    review: &mut ProofreadingReview,
    controls: &mut ControlRects,
    palette: Palette,
    accent: Color32,
) {
    egui::Frame::NONE
        .inner_margin(egui::Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_header(
                ui,
                "Suggestions",
                Some(&review.visible_indices().len().to_string()),
                palette,
                accent,
            );
            egui::ScrollArea::vertical()
                .id_salt("proofreading-queue")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for index in review.visible_indices() {
                        let entry = &review.issues[index];
                        let selected = review.selected == Some(index);
                        let (rect, response) = ui.allocate_exact_size(
                            Vec2::new(ui.available_width(), 52.0),
                            Sense::click(),
                        );
                        response.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::Role::Button,
                                true,
                                selected,
                                &entry.issue.message,
                            )
                        });
                        if selected || response.hovered() {
                            ui.painter().rect_filled(
                                rect,
                                0,
                                if selected {
                                    accent.gamma_multiply(0.12)
                                } else {
                                    palette.lane
                                },
                            );
                        }
                        if selected {
                            ui.painter().rect_filled(
                                Rect::from_min_size(rect.min, Vec2::new(2.0, rect.height())),
                                0,
                                accent,
                            );
                        }
                        if response.has_focus() {
                            ui.painter().rect_stroke(
                                rect,
                                0,
                                Stroke::new(1.0, accent),
                                StrokeKind::Inside,
                            );
                        }
                        let mut row_ui = ui.new_child(
                            egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(10.0, 7.0))),
                        );
                        {
                            let ui = &mut row_ui;
                            ui.spacing_mut().item_spacing.y = 3.0;
                            let label = if entry.word().trim().is_empty() {
                                "Spacing".into()
                            } else {
                                entry.word().replace('\n', " ")
                            };
                            ui.add(
                                egui::Label::new(
                                    RichText::new(label).size(12.0).strong().color(if selected {
                                        accent
                                    } else {
                                        palette.ink
                                    }),
                                )
                                .truncate(),
                            );
                            ui.add(
                                egui::Label::new(
                                    RichText::new(format!(
                                        "{} · {}",
                                        kind_label(entry.issue.kind),
                                        entry.location
                                    ))
                                    .size(9.5)
                                    .color(palette.muted),
                                )
                                .truncate(),
                            );
                        }
                        if selected && review.focus_requested {
                            response.scroll_to_me(Some(egui::Align::Center));
                        }
                        controls.insert(format!("Proofreading Issue {index}"), rect);
                        if response.on_hover_text(&entry.issue.message).clicked() {
                            review.select(Some(index));
                        }
                    }
                });
        });
}

fn review_detail(
    ui: &mut egui::Ui,
    review: &mut ProofreadingReview,
    controls: &mut ControlRects,
    palette: Palette,
    accent: Color32,
) -> Option<ReviewAction> {
    let entry = review.current()?.clone();
    let mut action = None;
    ui.label(
        RichText::new(kind_label(entry.issue.kind))
            .size(10.0)
            .strong()
            .color(accent),
    );
    ui.label(
        RichText::new(&entry.issue.message)
            .size(17.0)
            .strong()
            .color(palette.ink),
    );
    ui.label(
        RichText::new(&entry.location)
            .size(10.5)
            .color(palette.muted),
    );
    section_header(ui, "In context", None, palette, accent);
    egui::Frame::NONE
        .fill(palette.lane)
        .stroke(Stroke::new(1.0, palette.line))
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut job = egui::text::LayoutJob::default();
            // Limit the excerpt to nearby Unicode characters, even for very long paragraphs.
            let before: String = entry.source[..entry.issue.start]
                .chars()
                .rev()
                .take(100)
                .collect::<Vec<_>>()
                .into_iter()
                .rev()
                .collect();
            let after: String = entry.source[entry.issue.end..].chars().take(140).collect();
            let format = egui::TextFormat {
                font_id: FontId::proportional(12.0),
                color: palette.ink,
                ..Default::default()
            };
            if before.len() < entry.issue.start {
                job.append("…", 0.0, format.clone());
            }
            job.append(&before, 0.0, format.clone());
            job.append(
                entry.word(),
                0.0,
                egui::TextFormat {
                    background: accent.gamma_multiply(0.16),
                    underline: Stroke::new(1.0, accent),
                    ..format.clone()
                },
            );
            job.append(&after, 0.0, format.clone());
            if entry.issue.end + after.len() < entry.source.len() {
                job.append("…", 0.0, format);
            }
            ui.label(job);
        });
    section_header(ui, "Suggestions", None, palette, accent);
    if review.suggestions.is_empty() {
        ui.label(
            RichText::new("No automatic suggestions. Enter your own correction below.")
                .size(11.0)
                .color(palette.muted),
        );
    } else {
        ui.horizontal_wrapped(|ui| {
            for (index, suggestion) in review.suggestions.iter().enumerate() {
                let selected = review.replacement == *suggestion;
                let label = if suggestion.is_empty() {
                    "Remove"
                } else {
                    suggestion
                };
                let response = ui.add(
                    egui::Button::new(RichText::new(label).color(if selected {
                        accent
                    } else {
                        palette.ink
                    }))
                    .fill(if selected {
                        accent.gamma_multiply(0.16)
                    } else {
                        palette.lane
                    })
                    .corner_radius(0),
                );
                controls.insert(format!("Proofreading Suggestion {index}"), response.rect);
                if response.clicked() {
                    review.replacement = suggestion.clone();
                }
            }
        });
    }
    ui.add_space(8.0);
    ui.label(RichText::new("REPLACE WITH").size(9.0).color(palette.muted));
    ui.horizontal(|ui| {
        let field = ui.add_sized(
            [(ui.available_width() - 88.0).max(60.0), 28.0],
            egui::TextEdit::singleline(&mut review.replacement)
                .id(egui::Id::unique("proofreading-replacement"))
                .desired_width(f32::INFINITY),
        );
        controls.insert("Proofreading Replacement".into(), field.rect);
        let replace = ui.add_enabled(
            review.replacement != entry.word(),
            egui::Button::new(RichText::new("Replace").color(palette.chrome))
                .fill(accent)
                .min_size(Vec2::new(80.0, 28.0))
                .corner_radius(0),
        );
        controls.insert("Proofreading Replace".into(), replace.rect);
        if replace.clicked() {
            action = Some(ReviewAction::Replace);
        }
    });
    ui.add_space(10.0);
    ui.horizontal_wrapped(|ui| {
        for (label, next_action) in [
            ("Ignore Once", ReviewAction::IgnoreOnce),
            ("Ignore All", ReviewAction::IgnoreAll),
            ("Add to Dictionary", ReviewAction::AddWord),
        ] {
            if entry.issue.kind != IssueKind::Spelling
                && !matches!(next_action, ReviewAction::IgnoreOnce)
            {
                continue;
            }
            let response = ui.button(label);
            controls.insert(format!("Proofreading {label}"), response.rect);
            if response.clicked() {
                action = Some(next_action);
            }
        }
    });
    action
}

fn empty_review(
    ui: &mut egui::Ui,
    review: &ProofreadingReview,
    controls: &mut ControlRects,
    palette: Palette,
    accent: Color32,
) -> Option<ReviewAction> {
    ui.add_space(28.0);
    let (title, description) = if !review.stamp.enabled() {
        (
            "Proofreading is turned off",
            "Enable spelling or grammar checks in Writer’s Preferences to review suggestions.",
        )
    } else if !review.issues.is_empty() {
        (
            "No suggestions in this category",
            "Choose another category to continue reviewing your document.",
        )
    } else {
        (
            "Review complete",
            "No suggestions remain. You can keep writing or check the document again.",
        )
    };
    settings_window::heading(ui, title, description, palette);
    ui.add_space(12.0);
    let (label, action) = if !review.issues.is_empty() {
        ("Review All Suggestions", ReviewAction::ShowAll)
    } else if review.stamp.enabled() {
        ("Check Again", ReviewAction::Recheck)
    } else {
        ("Writer’s Preferences", ReviewAction::Preferences)
    };
    let response = ui.add(
        egui::Button::new(RichText::new(label).color(palette.chrome))
            .fill(accent)
            .corner_radius(0),
    );
    controls.insert(format!("Proofreading {label}"), response.rect);
    response.clicked().then_some(action)
}

fn review_footer(
    ui: &mut egui::Ui,
    review: &mut ProofreadingReview,
    controls: &mut ControlRects,
    palette: Palette,
    accent: Color32,
) -> bool {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 52.0), Sense::hover());
    let mut footer = ui.new_child(
        egui::UiBuilder::new()
            .scope_id(egui::Id::unique("proofreading-footer"))
            .max_rect(rect),
    );
    let ui = &mut footer;
    ui.painter()
        .hline(rect.x_range(), rect.top(), Stroke::new(1.0, palette.line));
    let previous_rect =
        Rect::from_min_size(rect.min + Vec2::new(20.0, 12.0), Vec2::new(32.0, 28.0));
    let next_rect = Rect::from_min_size(
        previous_rect.min + Vec2::new(40.0, 0.0),
        Vec2::new(32.0, 28.0),
    );
    let enabled = review.visible_indices().len() > 1;
    ui.add_enabled_ui(enabled, |ui| {
        let previous = ui
            .put(
                previous_rect,
                egui::Button::new(RichText::new("<").color(Color32::TRANSPARENT)).corner_radius(0),
            )
            .on_hover_text("Previous suggestion");
        let next = ui
            .put(
                next_rect,
                egui::Button::new(RichText::new(">").color(Color32::TRANSPARENT)).corner_radius(0),
            )
            .on_hover_text("Next suggestion · F7");
        for (response, symbol) in [
            (&previous, icons::Symbol::ChevronLeft),
            (&next, icons::Symbol::ChevronRight),
        ] {
            icons::draw_symbol(
                ui.painter(),
                Rect::from_center_size(response.rect.center(), Vec2::splat(14.0)),
                symbol,
                if enabled { palette.ink } else { palette.muted },
            );
        }
        previous.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, enabled, "Previous suggestion")
        });
        next.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, enabled, "Next suggestion")
        });
        controls.insert("Proofreading Previous".into(), previous.rect);
        controls.insert("Proofreading Next".into(), next.rect);
        if previous.clicked() {
            review.navigate(false);
        }
        if next.clicked() {
            review.navigate(true);
        }
    });
    if rect.width() >= 620.0 {
        let visible = review.visible_indices();
        let position = visible
            .iter()
            .position(|index| Some(*index) == review.selected)
            .map_or(0, |index| index + 1);
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            format!("{position} of {}", visible.len()),
            FontId::proportional(10.5),
            palette.muted,
        );
    }
    let done = ui.put(
        Rect::from_min_size(
            Pos2::new(rect.right() - 100.0, rect.top() + 12.0),
            Vec2::new(80.0, 28.0),
        ),
        egui::Button::new(RichText::new("Done").color(palette.chrome))
            .fill(accent)
            .corner_radius(0),
    );
    controls.insert("Proofreading Done".into(), done.rect);
    done.clicked()
}
