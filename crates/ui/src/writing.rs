use crate::*;
use egui::{Align2, Pos2, Rect, Sense, Stroke, TextEdit};
use scrupulous_studio_layout::{CHAR_WIDTH, FONT_SIZE, character_width};
use std::hash::{Hash, Hasher};

mod context_menu;
mod paragraph_layout;
use context_menu::{document_context_menu_frame, editor_menu_id, style_document_context_menu};
use paragraph_layout::layout_indented_paragraph;

const ELEMENT_PICKER_KEYS: [(char, egui::Key); 26] = [
    ('A', egui::Key::A),
    ('B', egui::Key::B),
    ('C', egui::Key::C),
    ('D', egui::Key::D),
    ('E', egui::Key::E),
    ('F', egui::Key::F),
    ('G', egui::Key::G),
    ('H', egui::Key::H),
    ('I', egui::Key::I),
    ('J', egui::Key::J),
    ('K', egui::Key::K),
    ('L', egui::Key::L),
    ('M', egui::Key::M),
    ('N', egui::Key::N),
    ('O', egui::Key::O),
    ('P', egui::Key::P),
    ('Q', egui::Key::Q),
    ('R', egui::Key::R),
    ('S', egui::Key::S),
    ('T', egui::Key::T),
    ('U', egui::Key::U),
    ('V', egui::Key::V),
    ('W', egui::Key::W),
    ('X', egui::Key::X),
    ('Y', egui::Key::Y),
    ('Z', egui::Key::Z),
];

pub(crate) fn screenplay_tab_target(
    document: &scrupulous_studio_doc::Document,
    paragraph: &scrupulous_studio_doc::Paragraph,
) -> String {
    match paragraph.kind {
        Element::SceneHeading => "Action",
        Element::Action => "Character",
        Element::Character if !document.smart_types.tab_extensions => "Parenthetical",
        Element::Parenthetical => "Dialogue",
        Element::Dialogue => "Parenthetical",
        Element::Transition => "Scene Heading",
        Element::Shot => "Action",
        _ => return document.element_format(paragraph).next_element,
    }
    .into()
}

pub(crate) fn screenplay_tab_hint(
    document: &scrupulous_studio_doc::Document,
    paragraph: &scrupulous_studio_doc::Paragraph,
) -> String {
    if !document.kind.is_screenplay() {
        return paragraph.kind.after_tab().label().into();
    }

    let text = document.paragraph_text(paragraph);
    match paragraph.kind {
        Element::SceneHeading => {
            let intro_separator = document.smart_types.intro_separator.trim();
            let time_separator = document.smart_types.time_separator.trim();
            if !text.contains(intro_separator) {
                "Location".into()
            } else if !text.contains(time_separator) {
                "Time".into()
            } else {
                "Action".into()
            }
        }
        Element::Character if text.trim().is_empty() => paragraph.kind.after_tab().label().into(),
        Element::Character
            if document.smart_types.tab_extensions
                && document.smart_types.character_matching
                && !text.contains('(') =>
        {
            "Character Extension".into()
        }
        Element::Character if document.smart_types.tab_extensions && text.contains('(') => {
            document.element_format(paragraph).next_element
        }
        Element::Character if !document.smart_types.tab_extensions => "Parenthetical".into(),
        _ => screenplay_tab_target(document, paragraph),
    }
}

fn append_scene_separator(text: &str, separator: &str) -> String {
    let marker = separator.trim();
    if marker.is_empty() {
        return format!("{text}{separator}");
    }
    if let Some(marker_start) = separator.find(marker)
        && text.ends_with(marker)
    {
        return format!("{text}{}", &separator[marker_start + marker.len()..]);
    }
    format!("{text}{separator}")
}

fn set_document_scroll_style(ui: &mut egui::Ui) {
    let mut scroll = egui::style::ScrollStyle::floating();
    scroll.bar_width = 18.0;
    scroll.floating_width = 11.0;
    scroll.floating_allocated_width = 12.0;
    scroll.foreground_color = true;
    scroll.dormant_handle_opacity = 0.82;
    scroll.active_handle_opacity = 0.94;
    scroll.interact_handle_opacity = 1.0;
    scroll.dormant_background_opacity = 0.2;
    scroll.active_background_opacity = 0.32;
    scroll.interact_background_opacity = 0.46;
    scroll.fade.strength = 0.04;
    scroll.fade.size = 10.0;
    ui.style_mut().spacing.scroll = scroll;
}

fn retain_relevant_proof_issues(
    issues: &mut Vec<scrupulous_suggest::Issue>,
    text: &str,
    check_spelling: bool,
    parenthetical: bool,
    script_chars: &std::collections::HashSet<String>,
) {
    issues.retain(|issue| {
        if issue.kind == scrupulous_suggest::IssueKind::Spelling && !check_spelling {
            return false;
        }
        if parenthetical && issue.message.contains("Capitalize") {
            return false;
        }
        if issue.kind != scrupulous_suggest::IssueKind::Spelling {
            return true;
        }
        let word = text.get(issue.start..issue.end).unwrap_or("");
        !script_chars.contains(&word.to_lowercase())
    });
}

pub(crate) type VisibleParagraph = (Id, Rect, Pos2, std::sync::Arc<egui::Galley>, usize);

pub(crate) fn find_para_at_pos(pos: Pos2, paras: &[VisibleParagraph]) -> Option<(Id, usize)> {
    if paras.is_empty() {
        return None;
    }

    let horiz_dist = |rect: &Rect| -> f32 {
        if pos.x < rect.left() {
            rect.left() - pos.x
        } else if pos.x > rect.right() {
            pos.x - rect.right()
        } else {
            0.0
        }
    };

    // 1. Check for paragraphs containing pos.y
    if let Some(best) = paras
        .iter()
        .filter(|(_, rect, _, _, _)| pos.y >= rect.top() && pos.y <= rect.bottom())
        .min_by(|a, b| {
            horiz_dist(&a.1)
                .partial_cmp(&horiz_dist(&b.1))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    {
        let (id, _, galley_pos, galley, count) = best;
        let rel = pos - *galley_pos;
        let cursor = galley.cursor_from_pos(rel);
        let char_idx = cursor.index.0.min(*count);
        return Some((*id, char_idx));
    }

    // 2. Above all visible paragraphs
    let min_top = paras
        .iter()
        .map(|(_, rect, _, _, _)| rect.top())
        .fold(f32::INFINITY, f32::min);
    if pos.y < min_top {
        let best = paras
            .iter()
            .filter(|(_, rect, _, _, _)| (rect.top() - min_top).abs() < 4.0)
            .min_by(|a, b| {
                horiz_dist(&a.1)
                    .partial_cmp(&horiz_dist(&b.1))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .or_else(|| paras.first());
        if let Some(best) = best {
            return Some((best.0, 0));
        }
    }

    // 3. Below all visible paragraphs
    let max_bottom = paras
        .iter()
        .map(|(_, rect, _, _, _)| rect.bottom())
        .fold(f32::NEG_INFINITY, f32::max);
    if pos.y > max_bottom {
        let best = paras
            .iter()
            .filter(|(_, rect, _, _, _)| (rect.bottom() - max_bottom).abs() < 4.0)
            .min_by(|a, b| {
                horiz_dist(&a.1)
                    .partial_cmp(&horiz_dist(&b.1))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
            .or_else(|| paras.last());
        if let Some(best) = best {
            return Some((best.0, best.4));
        }
    }

    // 4. In between rows: find the row above pos.y and row below pos.y
    let mut best_above_bottom = f32::NEG_INFINITY;
    for (_, rect, _, _, _) in paras {
        if rect.bottom() <= pos.y && rect.bottom() > best_above_bottom {
            best_above_bottom = rect.bottom();
        }
    }
    let mut best_below_top = f32::INFINITY;
    for (_, rect, _, _, _) in paras {
        if rect.top() >= pos.y && rect.top() < best_below_top {
            best_below_top = rect.top();
        }
    }

    if best_above_bottom > f32::NEG_INFINITY && best_below_top < f32::INFINITY {
        let mid_y = (best_above_bottom + best_below_top) / 2.0;
        if pos.y < mid_y {
            if let Some(best) = paras
                .iter()
                .filter(|(_, rect, _, _, _)| (rect.bottom() - best_above_bottom).abs() < 4.0)
                .min_by(|a, b| {
                    horiz_dist(&a.1)
                        .partial_cmp(&horiz_dist(&b.1))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
            {
                return Some((best.0, best.4));
            }
        } else if let Some(best) = paras
            .iter()
            .filter(|(_, rect, _, _, _)| (rect.top() - best_below_top).abs() < 4.0)
            .min_by(|a, b| {
                horiz_dist(&a.1)
                    .partial_cmp(&horiz_dist(&b.1))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        {
            return Some((best.0, 0));
        }
    }

    paras.last().map(|(id, _, _, _, count)| (*id, *count))
}

impl ScriptApp {
    fn script_scale(&mut self, available_width: f32) -> f32 {
        if self.fit_page_width {
            self.zoom = ((available_width - 30.0) / self.session.document.paper.size().0 / 1.25)
                .clamp(0.6, 5.0);
        } else {
            self.zoom = self.zoom.clamp(0.6, 5.0);
        }
        (self.zoom * 1.25).clamp(0.75, 6.25)
    }

    fn margin_ruler(&mut self, ui: &mut egui::Ui, scale: f32, scroll_salt: &str) {
        if !self.show_ruler || self.hide_writing_panels() {
            return;
        }
        let palette = self.palette();
        let page_width = self.session.document.paper.size().0 * scale;
        let (r, response) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
        self.control_rects.insert("Margin ruler".into(), r);
        let scroll = egui::scroll_area::State::load(ui.ctx(), ui.make_persistent_id(scroll_salt))
            .map_or(0.0, |s| s.clamped_offset().x);
        // Match the solid scrollbar and the 20-point horizontal page inset.
        let viewport_width = (r.width() - 10.0).max(0.0);
        let content_width = viewport_width.max(page_width + 20.0);
        let page_left = r.left() + (content_width - page_width) / 2.0 - scroll;
        let page = Rect::from_min_size(
            Pos2::new(page_left, r.top()),
            Vec2::new(page_width, r.height()),
        );
        let painter = ui.painter_at(r);
        painter.rect_filled(r, 0, palette.chrome);
        painter.rect_filled(page, 0, palette.paper);
        let format = self
            .session
            .document
            .paragraph(self.session.selected)
            .map(|p| self.session.document.element_format_ref(p));
        if let Some(format) = &format {
            for disabled in [
                Rect::from_min_max(
                    page.min,
                    Pos2::new(page.left() + format.left * 72.0 * scale, page.bottom()),
                ),
                Rect::from_min_max(
                    Pos2::new(page.left() + format.right * 72.0 * scale, page.top()),
                    page.max,
                ),
            ] {
                painter.rect_filled(
                    disabled,
                    0,
                    palette.paper.lerp_to_gamma(palette.paper_ink, 0.12),
                );
            }
        }
        let inches = self.session.document.paper.size().0 / 72.0;
        for tick in 0..=(inches * 8.0).floor() as usize {
            let x = page_left + tick as f32 * 9.0 * scale;
            let length = if tick % 8 == 0 {
                10.0
            } else if tick % 4 == 0 {
                7.0
            } else if tick % 2 == 0 {
                5.0
            } else {
                3.0
            };
            painter.line_segment(
                [
                    Pos2::new(x, r.bottom() - length - 2.0),
                    Pos2::new(x, r.bottom() - 2.0),
                ],
                Stroke::new(0.7, palette.paper_muted),
            );
            if tick % 8 == 0 && tick > 0 {
                painter.text(
                    Pos2::new(x, r.top() + 6.0),
                    Align2::CENTER_CENTER,
                    (tick / 8).to_string(),
                    FontId::proportional(9.0),
                    palette.paper_ink,
                );
            }
        }
        if let Some(format) = format {
            let left = page_left + format.left * 72.0 * scale;
            let right = page_left + format.right * 72.0 * scale;
            for (label, x) in [("Left indent", left), ("Right indent", right)] {
                let marker =
                    Rect::from_center_size(Pos2::new(x, r.bottom() - 7.0), Vec2::new(10.0, 12.0));
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        Pos2::new(x - 4.0, r.bottom() - 9.0),
                        Pos2::new(x + 4.0, r.bottom() - 9.0),
                        Pos2::new(x, r.bottom() - 3.0),
                    ],
                    palette.paper,
                    Stroke::new(1.0, palette.paper_ink),
                ));
                if label == "Left indent" {
                    painter.rect_stroke(
                        Rect::from_min_size(
                            Pos2::new(x - 3.5, r.bottom() - 3.0),
                            Vec2::new(7.0, 3.0),
                        ),
                        0,
                        Stroke::new(1.0, palette.paper_ink),
                        egui::StrokeKind::Inside,
                    );
                }
                self.control_rects.insert(label.into(), marker);
                ui.interact(
                    marker,
                    egui::Id::unique((scroll_salt, label)),
                    Sense::hover(),
                )
                .on_hover_text(format!(
                    "{label}: {:.2} in",
                    if label == "Left indent" {
                        format.left
                    } else {
                        format.right
                    }
                ));
            }
            if format.first_line_indent.abs() > f32::EPSILON {
                let first_x = page_left + (format.left + format.first_line_indent) * 72.0 * scale;
                let marker = Rect::from_center_size(
                    Pos2::new(first_x, r.top() + 7.0),
                    Vec2::new(10.0, 12.0),
                );
                painter.add(egui::Shape::convex_polygon(
                    vec![
                        Pos2::new(first_x - 4.0, r.top() + 3.0),
                        Pos2::new(first_x + 4.0, r.top() + 3.0),
                        Pos2::new(first_x, r.top() + 9.0),
                    ],
                    palette.paper,
                    Stroke::new(1.0, palette.paper_ink),
                ));
                self.control_rects
                    .insert("First line indent".into(), marker);
                ui.interact(
                    marker,
                    egui::Id::unique((scroll_salt, "First line indent")),
                    Sense::hover(),
                )
                .on_hover_text(if format.first_line_indent < 0.0 {
                    format!("Hanging indent: {:.2} in", -format.first_line_indent)
                } else {
                    format!("First line indent: {:.2} in", format.first_line_indent)
                });
            }
        }
        painter.line_segment(
            [r.left_bottom(), r.right_bottom()],
            Stroke::new(0.7, palette.line),
        );
        response.on_hover_text("Page ruler in inches · Indents follow the selected element");
    }

    #[allow(clippy::too_many_arguments)]
    fn render_paragraph_editor(
        &mut self,
        ui: &mut egui::Ui,
        p: &scrupulous_studio_doc::Paragraph,
        format: &scrupulous_studio_doc::ElementDefinition,
        indent: f32,
        available: f32,
        space_before: f32,
        paper_left: f32,
        scale: f32,
        foreground: Color32,
        background: Color32,
        palette: crate::theme::Palette,
        page_revision: Option<Id>,
        scroll_viewport_min_y: f32,
        paragraph_index: usize,
        selection: Option<crate::OrderedSelection>,
        numbers: &std::collections::BTreeMap<Id, String>,
        script_chars: &std::collections::HashSet<String>,
        tags_by_paragraph: &std::collections::HashMap<Id, Vec<String>>,
        free_form: bool,
        visible_paras: &mut Vec<VisibleParagraph>,
        queued: &mut Option<Command>,
    ) {
        ui.push_id(p.id, |ui| {
            let foreground = if p.kind == Element::SceneHeading && palette.details.scene.is_some() {
                palette.heading_ink()
            } else {
                foreground
            };
            let foreground = if self.typewriter_active()
                && self.typewriter.dim_others
                && p.id != self.session.selected
            {
                foreground.lerp_to_gamma(background, 0.62)
            } else {
                foreground
            };
            if matches!(
                p.kind,
                Element::Section | Element::Synopsis | Element::PageBreak
            ) {
                return;
            }
            if ui.input(|i| {
                i.pointer.any_pressed()
                    || i.key_pressed(egui::Key::ArrowLeft)
                    || i.key_pressed(egui::Key::ArrowRight)
                    || i.key_pressed(egui::Key::Home)
                    || i.key_pressed(egui::Key::End)
            }) {
                self.preferred_cursor_col = None;
            }
            if space_before > 0.0 {
                ui.add_space(space_before);
            }
            // Script rows follow document leading, rather than the minimum height
            // used by buttons and ordinary form fields elsewhere in the app.
            let line_height = format.font_size * format.spacing * scale
                * self.session.page_metrics().leading_scale;
            ui.spacing_mut().interact_size.y = line_height;
            ui.horizontal(|ui| {
                if indent > 0.0 {
                    ui.add_space(indent);
                }
                ui.vertical(|ui| {
                    ui.visuals_mut().text_cursor.stroke =
                        if self.all_selected || self.multi_selection.is_some() {
                            Stroke::NONE
                        } else {
                            Stroke::new(1.5, foreground)
                        };
                    ui.set_width(available);
                    let id = egui::Id::unique(("paragraph", p.id));
                    self.editor_states.visit(p.id);
                    if self.pending_cursor.is_some_and(|(pid, _)| pid == p.id)
                        && let Some((_, pos)) = self.pending_cursor.take()
                    {
                        let mut state =
                            egui::text_edit::TextEditState::load(ui.ctx(), id).unwrap_or_default();
                        state
                            .cursor
                            .set_char_range(Some(egui::text::CCursorRange::one(
                                egui::text::CCursor::new(pos),
                            )));
                        state.store(ui.ctx(), id);
                        ui.ctx().memory_mut(|m| m.request_focus(id));
                    }
                    let focused = ui.is_enabled() && ui.ctx().memory(|m| m.has_focus(id));
                    let picker_open =
                        self.element_picker_active == Some((self.active_document, p.id));
                    let range = egui::text_edit::TextEditState::load(ui.ctx(), id)
                        .and_then(|s| s.cursor.char_range());
                    if self.multi_selection.is_none() {
                        if let Some(r) = range {
                            let a = r.primary.index.0.min(r.secondary.index.0);
                            let b = r.primary.index.0.max(r.secondary.index.0);
                            if a < b {
                                self.active_selection = Some((p.id, a, b));
                                self.all_selected = false;
                            }
                        } else if let Some((sel_id, a, b)) = self.active_selection
                            && ui.is_enabled()
                            && sel_id == p.id
                            && a < b
                        {
                            let mut state = egui::text_edit::TextEditState::default();
                            state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::two(
                                    egui::text::CCursor::new(a),
                                    egui::text::CCursor::new(b),
                                )));
                            state.store(ui.ctx(), id);
                            ui.ctx().memory_mut(|m| m.request_focus(id));
                        }
                    }
                    let source_len = p.text.chars().count();
                    let cursor = range.map(|r| r.primary.index.0).unwrap_or(source_len);
                    let picker_escape = picker_open
                        && focused
                        && ui
                            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
                    let picker_arrow_down = picker_open
                        && focused
                        && ui.input_mut(|i| {
                            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)
                        });
                    let picker_arrow_up = picker_open
                        && focused
                        && ui.input_mut(|i| {
                            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)
                        });
                    let picker_letter = if picker_open && focused {
                        ELEMENT_PICKER_KEYS.into_iter().find_map(|(letter, key)| {
                            ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key))
                                .then_some(letter)
                        })
                    } else {
                        None
                    };
                    if picker_open && focused {
                        ui.input_mut(|input| {
                            input
                                .events
                                .retain(|event| !matches!(event, egui::Event::Text(_)));
                        });
                    }
                    let cmd_shift_enter = focused
                        && ui.input_mut(|i| {
                            i.consume_key(
                                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                                egui::Key::Enter,
                            )
                        });
                    let cmd_shift_x = focused
                        && ui.input_mut(|i| {
                            i.consume_key(
                                egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
                                egui::Key::X,
                            )
                        });
                    let cmd_enter = focused
                        && ui.input_mut(|i| {
                            i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter)
                        });
                    let shift_enter = focused
                        && ui
                            .input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Enter));
                    let enter = focused
                        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                    let shift_tab = !free_form
                        && focused
                        && ui.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::Tab));
                    let tab = !free_form
                        && focused
                        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Tab));
                    let back = focused
                        && cursor == 0
                        && range.is_none_or(|r| r.secondary.index.0 == 0)
                        && ui.input_mut(|i| {
                            i.consume_key(egui::Modifiers::NONE, egui::Key::Backspace)
                        });
                    let mut text = if p.omitted {
                        "OMITTED".into()
                    } else {
                        self.session.document.paragraph_text(p)
                    };
                    let quick_query_enabled = !p.omitted
                        && !format.uppercase
                        && !matches!(
                            p.kind,
                            Element::Character
                                | Element::Parenthetical
                                | Element::SceneHeading
                                | Element::Transition
                                | Element::Shot
                        );
                    if picker_open {
                        let names: Vec<_> = self
                            .session
                            .document
                            .element_definitions
                            .iter()
                            .map(|definition| definition.name.as_str())
                            .collect();
                        if !names.is_empty() {
                            self.element_picker_selection = self
                                .element_picker_selection
                                .min(names.len().saturating_sub(1));
                            if picker_arrow_down {
                                self.element_picker_selection =
                                    (self.element_picker_selection + 1) % names.len();
                            } else if picker_arrow_up {
                                self.element_picker_selection = self
                                    .element_picker_selection
                                    .checked_sub(1)
                                    .unwrap_or(names.len() - 1);
                            }
                            if let Some(letter) = picker_letter {
                                let start = (self.element_picker_selection + 1) % names.len();
                                if let Some(offset) = (0..names.len()).find(|offset| {
                                    let index = (start + offset) % names.len();
                                    names[index]
                                        .chars()
                                        .next()
                                        .is_some_and(|first| first.eq_ignore_ascii_case(&letter))
                                }) {
                                    self.element_picker_selection = (start + offset) % names.len();
                                }
                            }
                        }
                    }
                    if focused && self.completion_active != Some(p.id) {
                        self.completion_active = Some(p.id);
                        self.completion_selection = 0;
                        self.completion_selection_by_keyboard = false;
                        self.completion_scroll_target = None;
                        self.completion_dismissed = false;
                    }
                    if focused
                        && self.quick_query_facts.waiting(self.active_document, p.id)
                        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
                    {
                        self.quick_query_facts.cancel_answer();
                        self.status = "Quick Query cancelled".into();
                        ui.ctx().request_repaint();
                    }
                    let contextual_completion = self.session.document.kind.is_screenplay()
                        && self.session.document.writer_preferences.screenplay_completion_mode
                            != scrupulous_studio_doc::ScreenplayCompletionMode::Words;
                    let prose_completion = self.session.document.kind.is_screenplay()
                        && matches!(p.kind, Element::Action | Element::Dialogue);
                    let completion_caret = if prose_completion {
                        text.char_indices().nth(cursor).map_or(text.len(), |(i, _)| i)
                    } else {
                        text.len()
                    };
                    let completion_text = text[..completion_caret].to_owned();
                    let completion_at_caret = !prose_completion
                        || range.is_none_or(|r| r.primary.index == r.secondary.index);
                    let completion_count = if focused
                        && completion_at_caret
                        && !(quick_query_enabled && quick_query::editing_request(&text, cursor))
                        && !picker_open
                        && self.completion_active == Some(p.id)
                        && self.elements_editor.is_none()
                        && self.smart_types_editor.is_none()
                        && self.names_database.is_none()
                        && self.dictionary.is_none()
                        && self.appearance_map.is_none()
                        && self.rename_character.is_none()
                        && !self.typewriter_settings_open
                    {
                        let suggestions = self.completion_suggestions(p.id, &completion_text);
                        if !suggestions.is_empty()
                            && !(text.trim().is_empty()
                                && !matches!(p.kind, Element::Character | Element::SceneHeading))
                            && !self.completion_dismissed
                        {
                            suggestions.len()
                        } else {
                            0
                        }
                    } else {
                        0
                    };
                    let smarttype_cycle = if p.kind == Element::Character
                        && self.session.document.smart_types.show_window
                        && cursor == 1
                        && text.chars().count() == 1
                        && completion_count > 1
                    {
                        let initial = text.chars().next().unwrap_or_default();
                        ELEMENT_PICKER_KEYS.into_iter().find_map(|(letter, key)| {
                            (letter.eq_ignore_ascii_case(&initial)
                                && ui.input_mut(|input| {
                                    input.consume_key(egui::Modifiers::NONE, key)
                                }))
                            .then_some(initial)
                        })
                    } else {
                        None
                    };
                    if let Some(letter) = smarttype_cycle {
                        let next = (self.completion_selection + 1) % completion_count;
                        self.completion_selection = next;
                        self.completion_selection_by_keyboard = true;
                        self.completion_scroll_target = Some(next);
                        let typed_letter = letter.to_string();
                        let mut removed_text_event = false;
                        ui.input_mut(|input| {
                            input.events.retain(|event| {
                                if !removed_text_event
                                    && matches!(event, egui::Event::Text(text) if text.eq_ignore_ascii_case(&typed_letter))
                                {
                                    removed_text_event = true;
                                    false
                                } else {
                                    true
                                }
                            });
                        });
                        ui.ctx().request_repaint();
                    }
                    let completion_escape = completion_count > 0
                        && ui
                            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
                    if completion_escape {
                        self.completion_dismissed = true;
                        self.completion_selection_by_keyboard = false;
                        self.completion_scroll_target = None;
                        self.completion_rect = None;
                    }
                    let completion_count = if completion_escape {
                        0
                    } else {
                        completion_count
                    };
                    // Keep ordinary cursor navigation available inside a paragraph.
                    let completion_navigation = completion_count > 0
                        && (!prose_completion || cursor == source_len
                            || self.completion_selection_by_keyboard);
                    let completion_arrow_down = completion_navigation
                        && ui.input_mut(|i| {
                            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)
                        });
                    let completion_arrow_up = completion_navigation
                        && ui.input_mut(|i| {
                            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)
                        });
                    let completion_page_down = completion_navigation
                        && ui.input_mut(|i| {
                            i.consume_key(egui::Modifiers::NONE, egui::Key::PageDown)
                        });
                    let completion_page_up = completion_navigation
                        && ui
                            .input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::PageUp));
                    let scene_heading = p.kind == Element::SceneHeading;
                    let completion_end = !scene_heading
                        && completion_navigation
                        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::End));
                    if completion_arrow_down
                        || completion_arrow_up
                        || completion_page_down
                        || completion_page_up
                    {
                        let delta = if completion_page_down {
                            crate::smart_types::COMPLETION_VISIBLE_ROWS as isize
                        } else if completion_page_up {
                            -(crate::smart_types::COMPLETION_VISIBLE_ROWS as isize)
                        } else if completion_arrow_down {
                            1
                        } else {
                            -1
                        };
                        self.completion_selection = (self.completion_selection as isize + delta)
                            .clamp(0, completion_count as isize - 1)
                            as usize;
                        self.completion_selection_by_keyboard = true;
                        self.completion_scroll_target = Some(self.completion_selection);
                        ui.ctx().request_repaint();
                    }
                    let style = self.session.document.paragraph_style(p);
                    let is_novel =
                        self.session.document.kind == scrupulous_studio_doc::DocumentKind::Novel;
                    let font = document_display_font(
&self.session.document,
                        format.font_size * scale,
                        &style,
                    );
                    let align = match format.alignment {
                        scrupulous_studio_doc::TitleAlignment::Right => egui::Align::Max,
                        scrupulous_studio_doc::TitleAlignment::Center => egui::Align::Center,
                        _ => egui::Align::Min,
                    };
                    let is_all_selected = self.all_selected;
                    let p_sel_range =
                        self.paragraph_selection_range_at(p, paragraph_index, selection);
                    let table_read_range = self
                        .table_read_highlight()
                        .filter(|(read_id, _, _)| *read_id == p.id)
                        .map(|(_, start, end)| (start, end));
                    let is_in_multi_or_all = self.multi_selection.is_some() || is_all_selected;
                    let sel_bg = palette.paper_selection();
                    let needs_display_source = (is_in_multi_or_all && p_sel_range.is_some())
                        || !self.session.document.revisions.is_empty()
                        || table_read_range.is_some()
                        || !p.style_ranges.is_empty();
                    let display_source: Option<Vec<usize>> = if format.uppercase
                        && needs_display_source
                        && !p.text.is_ascii()
                    {
                        Some(
                            p.text
                                .chars()
                                .enumerate()
                                .flat_map(|(i, c)| std::iter::repeat_n(i, c.to_uppercase().count()))
                                .collect(),
                        )
                    } else {
                        None
                    };
                    let display_revisions: Option<Vec<Option<Id>>> =
                        if self.session.document.revisions.is_empty()
                            || (p.revision.is_none() && p.revision_ranges.is_empty())
                        {
                            None
                        } else {
                            Some(
                                p.text
                                    .chars()
                                    .enumerate()
                                    .flat_map(|(i, c)| {
                                        let rev = p.revision_for_offset(i).filter(|id| {
                                            self.session
                                                .document
                                                .visible_revision(*id, page_revision)
                                        });
                                        let count = if format.uppercase {
                                            c.to_uppercase().count()
                                        } else {
                                            1
                                        };
                                        std::iter::repeat_n(rev, count)
                                    })
                                    .collect(),
                            )
                        };
                    let revisions = self.session.document.revisions.as_slice();
                    let hanging_indent_px = if format.alignment
                        == scrupulous_studio_doc::TitleAlignment::Left
                    {
                        -format.first_line_indent.min(0.0) * 72.0 * scale
                    } else {
                        0.0
                    };
                    let screenplay = self.session.document.kind.is_screenplay();
                    let layout_job = |ui: &egui::Ui, mut job: egui::text::LayoutJob| {
                        if screenplay {
                            for section in &mut job.sections {
                                section.format.extra_letter_spacing =
                                    (scrupulous_studio_layout::SCREENPLAY_CHAR_WIDTH - CHAR_WIDTH)
                                        * section.format.font_id.size / FONT_SIZE;
                            }
                        }
                        let has_text = !job.text.is_empty();
                        let mut galley = layout_indented_paragraph(ui, job);
                        if hanging_indent_px > 0.0 && has_text {
                            // Avoid a negative first-line offset: TextEdit clips that part of
                            // the row until typed glyphs advance past the widget's left edge.
                            let galley = std::sync::Arc::make_mut(&mut galley);
                            for row in galley.rows.iter_mut().skip(1) {
                                row.pos.x += hanging_indent_px;
                            }
                            galley.mesh_bounds = galley.rows.iter().fold(
                                egui::Rect::NOTHING,
                                |bounds, row| {
                                    bounds
                                        | row
                                            .row
                                            .visuals
                                            .mesh_bounds
                                            .translate(row.pos.to_vec2())
                                },
                            );
                        }
                        galley
                    };
                    let mut layouter = |ui: &egui::Ui, buffer: &dyn egui::TextBuffer, w: f32| {
                        let mut job = egui::text::LayoutJob::default();
                        job.wrap.max_width = (w - hanging_indent_px).max(18.0);
                        job.halign = align;
                        job.justify = format.alignment == scrupulous_studio_doc::TitleAlignment::Justify;
                        let s = buffer.as_str();
                        let effective_indent_px = if matches!(format.alignment,
                            scrupulous_studio_doc::TitleAlignment::Left | scrupulous_studio_doc::TitleAlignment::Justify)
                        {
                            format.first_line_indent.max(0.0) * 72.0 * scale
                        } else {
                            0.0
                        };
                        if s.is_empty() {
                            // Empty paragraph (e.g. a brand-new line): a section-less job has a
                            // zero-height row, which made the caret invisible.
                            let fmt = span_format(
                                SpanStyle::default(),
                                format.font_size * scale,
                                &style,
                                Some(line_height),
                                foreground,
                                scale,
                                &self.session.document,
                            );
                            job.append("", effective_indent_px, fmt);
                            return layout_job(ui, job);
                        }
                        let markup = self.session.document.writer_preferences.markup;
                        let pairs = scrupulous_studio_doc::emphasis::pairs(s);
                        let links = if markup.links { scrupulous_studio_doc::markup::links(s) } else { Vec::new() };
                        let term = markup.term_lists.then(|| scrupulous_studio_doc::markup::term_separator(s)).flatten();
                        let find_pairs = |marker| {
                            pairs.iter().filter(|pair| markup.allows_marker(marker) && pair.marker(s) == marker)
                                .map(|pair| (pair.open.clone(), pair.open.end..pair.close.start, pair.close.clone()))
                                .collect::<Vec<_>>()
                        };
                        let bold_pairs = find_pairs("**");
                        let strike_pairs = find_pairs("~~");
                        let italic_pairs = find_pairs("*");
                        let underline_pairs = find_pairs("_");
                        let highlight_pairs = find_pairs("+");
                        let quick_query_pairs = find_pairs("%%");
                        let quick_query_requests = if quick_query_enabled && s.contains('/') {
                            quick_query::request_spans(s)
                        } else {
                            Vec::new()
                        };
                        let escapes = scrupulous_studio_doc::emphasis::escapes(s);
                        let placeholder_spans: Vec<(usize, usize)> =
                            if is_novel && s.contains("[XXX]") {
                                scrupulous_studio_engine::find(s, "[XXX]", false)
                            } else {
                                Vec::new()
                            };
                        let tag_spans: Vec<(usize, usize)> = tags_by_paragraph
                            .get(&p.id)
                            .map(|items| {
                                let mut spans: Vec<(usize, usize)> = items
                                    .iter()
                                    .take(64)
                                    .flat_map(|item| scrupulous_studio_engine::find(s, item, true))
                                    .collect();
                                spans.sort_unstable();
                                spans
                            })
                            .unwrap_or_default();

                        let line_height = Some(line_height);
                        let font_size = format.font_size * scale;

                        let has_formatting = !p.style_ranges.is_empty()
                            || !escapes.is_empty()
                            || !bold_pairs.is_empty()
                            || !strike_pairs.is_empty()
                            || !italic_pairs.is_empty()
                            || !underline_pairs.is_empty()
                            || !highlight_pairs.is_empty()
                            || !quick_query_pairs.is_empty()
                            || !quick_query_requests.is_empty()
                            || !links.is_empty()
                            || term.is_some()
                            || !placeholder_spans.is_empty()
                            || !tag_spans.is_empty();
                        let has_revisions = display_revisions
                            .as_ref()
                            .is_some_and(|r| r.iter().any(|rev| rev.is_some()));
                        let has_partial_selection = is_in_multi_or_all && !is_all_selected;
                        let has_table_read_highlight = table_read_range.is_some();

                        if !has_formatting
                            && !has_revisions
                            && !has_partial_selection
                            && !has_table_read_highlight
                        {
                            if is_novel && format.name == "First Paragraph" && !focused
                                && !is_all_selected && s == p.text && paragraph_index > 0
                                && matches!(self.session.document.element_name(
                                    &self.session.document.paragraphs[paragraph_index - 1]
                                ), "Chapter Title" | "Chapter Subtitle")
                            {
                                let end = scrupulous_studio_layout::paragraph_line_ends(
                                    &self.session.document, p
                                ).first().copied().unwrap_or(0);
                                let mut normal = String::new();
                                let mut reduced = String::new();
                                let normal_fmt = span_format(
                                    SpanStyle::default(), font_size, &style, line_height,
                                    foreground, scale, &self.session.document,
                                );
                                let reduced_fmt = span_format(
                                    SpanStyle::default(), font_size * 0.8, &style, line_height,
                                    foreground, scale, &self.session.document,
                                );
                                for ch in s.chars().take(end) {
                                    let upper: String = ch.to_uppercase().collect();
                                    if ch.is_lowercase() && upper.chars().count() == 1 {
                                        if !normal.is_empty() {
                                            job.append(&normal, 0.0, normal_fmt.clone());
                                            normal.clear();
                                        }
                                        reduced.push_str(&upper);
                                    } else {
                                        if !reduced.is_empty() {
                                            job.append(&reduced, 0.0, reduced_fmt.clone());
                                            reduced.clear();
                                        }
                                        normal.push(ch);
                                    }
                                }
                                if !normal.is_empty() { job.append(&normal, 0.0, normal_fmt.clone()); }
                                if !reduced.is_empty() { job.append(&reduced, 0.0, reduced_fmt); }
                                let rest: String = s.chars().skip(end).collect();
                                job.append(&rest, 0.0, normal_fmt);
                                return layout_job(ui, job);
                            }
                            if is_novel && format.name == "Chapter Title" && s.is_ascii() {
                                let (label, subtitle) = self.session.document.chapter_heading_parts(s);
                                // Keep the number of display characters equal to the source so
                                // TextEdit cursor offsets remain valid.
                                if !label.is_empty() && s == s.trim() {
                                    let title_fmt = span_format(
                                        SpanStyle::default(), font_size, &style, line_height,
                                        foreground, scale, &self.session.document,
                                    );
                                    job.append(&label.to_ascii_uppercase(), 0.0, title_fmt);
                                    if let Some(subtitle) = subtitle
                                        && s == format!("{label}. {subtitle}")
                                    {
                                        let subtitle_fmt = span_format(
                                            SpanStyle::default(), 16.0 * scale,
                                            &Default::default(), line_height, foreground, scale,
                                            &self.session.document,
                                        );
                                        job.append("\n ", 0.0, subtitle_fmt.clone());
                                        job.append(subtitle, 0.0, subtitle_fmt);
                                        let mut galley = layout_job(ui, job);
                                        let galley_mut = std::sync::Arc::make_mut(&mut galley);
                                        for row in galley_mut.rows.iter_mut().skip(1) {
                                            row.pos.y += 35.0 * scale;
                                        }
                                        galley_mut.rect.max.y += 35.0 * scale;
                                        galley_mut.mesh_bounds.max.y += 35.0 * scale;
                                        return galley;
                                    }
                                    return layout_job(ui, job);
                                }
                            }
                            let mut fmt = span_format(
                                SpanStyle::default(),
                                font_size,
                                &style,
                                line_height,
                                foreground,
                                scale,
                                &self.session.document,
                            );
                            if is_all_selected {
                                fmt.background = sel_bg;
                            }
                            job.append(s, effective_indent_px, fmt);
                            return layout_job(ui, job);
                        }

                        let is_display_char_selected = |c_idx: usize| -> bool {
                            if !is_in_multi_or_all {
                                return false;
                            }
                            if is_all_selected {
                                return true;
                            }
                            if let Some((sel_start, sel_end)) = p_sel_range {
                                let p_idx = display_source
                                    .as_ref()
                                    .and_then(|ds| ds.get(c_idx).copied())
                                    .unwrap_or(c_idx);
                                p_idx >= sel_start && p_idx < sel_end
                            } else {
                                false
                            }
                        };

                        let is_display_char_read = |c_idx: usize| -> bool {
                            let Some((start, end)) = table_read_range else {
                                return false;
                            };
                            let source_idx = display_source
                                .as_ref()
                                .and_then(|ds| ds.get(c_idx).copied())
                                .unwrap_or(c_idx);
                            source_idx >= start && source_idx < end
                        };

                        let get_style = |b: usize| -> SpanStyle {
                            let marker_visible =
                                |open: &std::ops::Range<usize>,
                                 inner: &std::ops::Range<usize>,
                                 close: &std::ops::Range<usize>| {
                                    if !focused {
                                        return false;
                                    }
                                    let Some(active) = range else {
                                        return false;
                                    };
                                    let active_start_char = active.primary.index.0;
                                    let active_end_char = active.secondary.index.0;
                                    let char_to_byte = |index: usize| {
                                        s.char_indices()
                                            .nth(index)
                                            .map_or(s.len(), |(byte, _)| byte)
                                    };
                                    let active_start =
                                        char_to_byte(active_start_char.min(active_end_char));
                                    let active_end =
                                        char_to_byte(active_start_char.max(active_end_char));
                                    let pair_start = open.start;
                                    let pair_end = close.end;
                                    if active_start < active_end {
                                        active_start < pair_end && pair_start < active_end
                                    } else {
                                        let sentence = sentence_range_at(s, active_start);
                                        sentence.start < inner.end && inner.start < sentence.end
                                    }
                                };
                            let marker_visible_for = |pairs: &[(
                                std::ops::Range<usize>,
                                std::ops::Range<usize>,
                                std::ops::Range<usize>,
                            )]| {
                                pairs.iter().any(|(open, inner, close)| {
                                    (open.contains(&b) || close.contains(&b))
                                        && marker_visible(open, inner, close)
                                })
                            };
                            if escapes.binary_search(&b).is_ok() {
                                return SpanStyle {
                                    is_marker: true,
                                    marker_visible: focused && range.is_some_and(|active| {
                                        let cursor = s.char_indices().nth(active.primary.index.0).map_or(s.len(), |(offset, _)| offset);
                                        sentence_range_at(s, cursor).contains(&b)
                                    }),
                                    ..Default::default()
                                };
                            }
                            let in_marker = bold_pairs
                                .iter()
                                .any(|(o, _, c)| o.contains(&b) || c.contains(&b))
                                || strike_pairs
                                    .iter()
                                    .any(|(o, _, c)| o.contains(&b) || c.contains(&b))
                                || italic_pairs
                                    .iter()
                                    .any(|(o, _, c)| o.contains(&b) || c.contains(&b))
                                || underline_pairs
                                    .iter()
                                    .any(|(o, _, c)| o.contains(&b) || c.contains(&b));
                            let in_quick_query_marker = quick_query_pairs
                                .iter()
                                .any(|(o, _, c)| o.contains(&b) || c.contains(&b));
                            let link = links.iter().find(|link| {
                                (link.label.start - 1..=link.destination.end).contains(&b)
                            });
                            if let Some(link) = link && !link.label.contains(&b) {
                                return SpanStyle {
                                    is_marker: true,
                                    marker_visible: focused && range.is_some_and(|active| {
                                        let cursor = s.char_indices().nth(active.primary.index.0).map_or(s.len(), |(offset, _)| offset);
                                        (link.label.start - 1..=link.destination.end).contains(&cursor)
                                    }),
                                    ..Default::default()
                                };
                            }
                            if term.as_ref().is_some_and(|term| term.contains(&b)) {
                                return SpanStyle { is_marker: true, marker_visible: focused, ..Default::default() };
                            }
                            let highlight = highlight_pairs.iter().any(|(_, inner, _)| inner.contains(&b));
                            let in_marker = in_marker
                                || highlight_pairs
                                    .iter()
                                    .any(|(open, _, close)| open.contains(&b) || close.contains(&b))
                                || in_quick_query_marker;
                            if in_marker {
                                return SpanStyle {
                                    is_marker: true,
                                    marker_visible: marker_visible_for(&bold_pairs)
                                        || marker_visible_for(&strike_pairs)
                                        || marker_visible_for(&italic_pairs)
                                        || marker_visible_for(&underline_pairs)
                                        || marker_visible_for(&highlight_pairs)
                                        || marker_visible_for(&quick_query_pairs),
                                    ..Default::default()
                                };
                            }
                            let is_placeholder =
                                placeholder_spans.iter().any(|(pa, pb)| b >= *pa && b < *pb);
                            let is_tag = tag_spans.iter().any(|(ta, tb)| b >= *ta && b < *tb);
                            let bold = bold_pairs.iter().any(|(_, inn, _)| inn.contains(&b))
                                || term.as_ref().is_some_and(|term| b < term.start.saturating_sub(1));
                            let italic = italic_pairs.iter().any(|(_, inn, _)| inn.contains(&b));
                            let underline =
                                underline_pairs.iter().any(|(_, inn, _)| inn.contains(&b));
                            let strikethrough =
                                strike_pairs.iter().any(|(_, inn, _)| inn.contains(&b));
                            let is_quick_query = quick_query_requests
                                .iter()
                                .any(|line| line.contains(&b))
                                || quick_query_pairs
                                    .iter()
                                    .any(|(_, inner, _)| inner.contains(&b));
                            SpanStyle {
                                is_marker: false,
                                marker_visible: false,
                                bold,
                                italic,
                                underline: underline || link.is_some(),
                                strikethrough,
                                highlight,
                                is_tag,
                                is_placeholder,
                                is_link: link.is_some() && palette.details.notes.is_some(),
                                is_quick_query,
                            }
                        };

                        let base_style_at = |index| {
                            let source = display_source.as_ref()
                                .and_then(|offsets| offsets.get(index).copied()).unwrap_or(index);
                            scrupulous_studio_doc::TextStyleRange::at(&p.style_ranges, source).unwrap_or(style)
                        };
                        let mut char_indices = s.char_indices().peekable();
                        if let Some(&(first_idx, _)) = char_indices.peek() {
                            let mut run_start = first_idx;
                            let mut current_style = get_style(first_idx);
                            let mut current_base = base_style_at(0);
                            let mut current_revision = display_revisions
                                .as_ref()
                                .and_then(|dr| dr.first().copied().flatten());
                            let mut current_selected = is_display_char_selected(0);
                            let mut current_table_read = is_display_char_read(0);
                            let mut is_first_append = true;

                            let mut display_index = 0;
                            while let Some((idx, ch)) = char_indices.next() {
                                display_index += 1;
                                let next_end = idx + ch.len_utf8();
                                let next_style = if let Some(&(peek_idx, _)) = char_indices.peek() {
                                    get_style(peek_idx)
                                } else {
                                    current_style
                                };
                                let next_revision = display_revisions
                                    .as_ref()
                                    .and_then(|dr| dr.get(display_index).copied().flatten());
                                let next_selected = if char_indices.peek().is_some() {
                                    is_display_char_selected(display_index)
                                } else {
                                    current_selected
                                };
                                let next_table_read = if char_indices.peek().is_some() {
                                    is_display_char_read(display_index)
                                } else {
                                    current_table_read
                                };
                                let next_base = base_style_at(display_index);
                                if next_style != current_style
                                    || next_base != current_base
                                    || next_revision != current_revision
                                    || next_selected != current_selected
                                    || next_table_read != current_table_read
                                    || char_indices.peek().is_none()
                                {
                                    let chunk = s.get(run_start..next_end).unwrap_or("");
                                    let mut fmt = span_format(
                                        current_style,
                                        font_size,
                                        &current_base,
                                        line_height,
                                        if current_style.is_link { palette.notes_ink() } else { foreground },
                                        scale,
                                        &self.session.document,
                                    );
                                    if let Some(r) = current_revision
                                        .and_then(|id| revisions.iter().find(|r| r.id == id))
                                    {
                                        if let Some(c) = r.text_color {
                                            fmt.color = color(c);
                                        }
                                        let mut overlay = current_base;
                                        overlay.bold |= current_style.bold || r.style.bold;
                                        overlay.italic |= current_style.italic || r.style.italic;
                                        overlay.strikethrough |=
                                            current_style.strikethrough || r.style.strikethrough;
                                        fmt.font_id = document_display_font(
&self.session.document,
                                            font_size,
                                            &overlay,
                                        );
                                        if r.style.underline {
                                            fmt.underline = Stroke::new(0.7, fmt.color);
                                        }
                                        if r.style.strikethrough {
                                            fmt.strikethrough = Stroke::new(0.7, fmt.color);
                                        }
                                    }
                                    if current_style.is_quick_query {
                                        fmt.color = crate::theme::contrasting_color(
                                            Color32::from_rgb(244, 199, 100),
                                            background,
                                            crate::theme::CustomTheme::MIN_CONTRAST,
                                        );
                                    }
                                    if current_selected {
                                        fmt.background = sel_bg;
                                    }
                                    if current_table_read {
                                        fmt.background =
                                            Color32::from_rgba_unmultiplied(255, 214, 104, 145);
                                    }
                                    let lead = if is_first_append {
                                        is_first_append = false;
                                        effective_indent_px
                                    } else {
                                        0.0
                                    };
                                    job.append(chunk, lead, fmt);
                                    run_start = next_end;
                                    current_style = next_style;
                                    current_base = next_base;
                                    current_revision = next_revision;
                                    current_selected = next_selected;
                                    current_table_read = next_table_read;
                                }
                            }
                        }
                        layout_job(ui, job)
                    };
                    // TextEdit also reserves a natural font row even with a custom
                    // layouter. Match that floor to the layouter's explicit leading.
                    let font_row_height = ui.fonts_mut(|fonts| fonts.row_height(&font));
                    ui.spacing_mut().extra_text_line_spacing = line_height - font_row_height;
                    let old_cursor_stroke = ui.visuals().text_cursor.stroke;
                    ui.visuals_mut().text_cursor.stroke.color = egui::Color32::TRANSPARENT;
                    let typing_frame = if p.omitted {
                        None
                    } else {
                        self.typing_animation.capture(ui, p.id, &text, focused)
                    };
                    let mut output = TextEdit::multiline(&mut text)
                        .id(id)
                        .font(font.clone())
                        .layouter(&mut layouter)
                        .align(egui::Align2([align, egui::Align::TOP]))
                        .lock_focus(true)
                        .interactive(!p.omitted)
                        .text_color(foreground)
                        .frame(Frame::NONE)
                        .desired_width(available)
                        .desired_rows(1)
                        .margin(Vec2::ZERO)
                        .show(ui);
                    if let Some(typing_frame) = typing_frame {
                        self.typing_animation.paint(ui, p.id, &output, typing_frame);
                    }
                    // Session owns document undo/redo. egui otherwise retains up to
                    // 100 complete copies of this paragraph in a second history.
                    output.state.clear_undoer();
                    if !self.session.document.writer_preferences.smart_selection
                        && output.response.double_clicked()
                        && let Some(pointer_pos) = output.response.interact_pointer_pos()
                    {
                        let cursor = output.galley.cursor_from_pos(
                            pointer_pos - output.galley_pos
                                + egui::vec2(output.galley.rect.left(), 0.0),
                        );
                        let range = egui::text::CCursorRange::one(cursor);
                        output.cursor_range = Some(range);
                        output.state.cursor.set_char_range(Some(range));
                        output.state.clone().store(ui.ctx(), id);
                    }
                    ui.visuals_mut().text_cursor.stroke = old_cursor_stroke;
                    visible_paras.push((
                        p.id,
                        output.response.rect,
                        output.galley_pos,
                        output.galley.clone(),
                        p.text.chars().count(),
                    ));
                    if p.kind == Element::Dialogue && self.writer_preferences.alternative_dialogue {
                        self.alternate_dialogue_controls(
                            ui.ctx(),
                            p,
                            output.response.rect,
                            output.response.hovered(),
                            queued,
                        );
                    }
                    if output.response.has_focus() {
                        let cursor = output
                            .cursor_range
                            .map(|r| r.primary.index.0)
                            .unwrap_or(source_len);
                        let shift_down = (cursor >= source_len || output.galley.rows.len() <= 1)
                            && ui.input_mut(|i| {
                                i.consume_key(egui::Modifiers::SHIFT, egui::Key::ArrowDown)
                            });
                        let shift_up = (cursor == 0 || output.galley.rows.len() <= 1)
                            && ui.input_mut(|i| {
                                i.consume_key(egui::Modifiers::SHIFT, egui::Key::ArrowUp)
                            });
                        if shift_down {
                            self.extend_selection_down();
                            ui.ctx().request_repaint();
                        } else if shift_up {
                            self.extend_selection_up();
                            ui.ctx().request_repaint();
                        } else if ui.input(|i| i.modifiers.is_none())
                            && !completion_arrow_down
                            && !completion_arrow_up
                        {
                            let (prev_row, prev_col) = if let Some(c) = range.map(|r| r.primary) {
                                let layout = output.galley.layout_from_cursor(c);
                                (Some(layout.row), Some(layout.column.0))
                            } else {
                                (None, None)
                            };
                            let cur_layout = output
                                .cursor_range
                                .map(|r| output.galley.layout_from_cursor(r.primary));
                            let row = prev_row.or_else(|| cur_layout.map(|l| l.row)).unwrap_or(0);
                            let col = prev_col
                                .or_else(|| cur_layout.map(|l| l.column.0))
                                .unwrap_or(0);
                            let num_rows = output.galley.rows.len();
                            let last_row = num_rows.saturating_sub(1);

                            if ui.input(|i| i.key_pressed(egui::Key::ArrowDown)) {
                                ui.ctx()
                                    .memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                                let preferred = *self.preferred_cursor_col.get_or_insert(col);
                                if row >= last_row || num_rows <= 1 {
                                    if ui.input_mut(|i| {
                                        i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)
                                    }) {
                                        self.navigate_paragraph_down(
                                            ui.ctx(),
                                            p.id,
                                            preferred,
                                            visible_paras,
                                        );
                                    }
                                } else {
                                    ui.input_mut(|i| {
                                        i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)
                                    });
                                    self.active_selection = None;
                                    ui.ctx().request_repaint();
                                }
                            } else if ui.input(|i| i.key_pressed(egui::Key::ArrowUp)) {
                                ui.ctx()
                                    .memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                                let preferred = *self.preferred_cursor_col.get_or_insert(col);
                                if row == 0 || num_rows <= 1 {
                                    if ui.input_mut(|i| {
                                        i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)
                                    }) {
                                        self.navigate_paragraph_up(
                                            ui.ctx(),
                                            p.id,
                                            preferred,
                                            visible_paras,
                                        );
                                    }
                                } else {
                                    ui.input_mut(|i| {
                                        i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)
                                    });
                                    self.active_selection = None;
                                    ui.ctx().request_repaint();
                                }
                            }
                        }
                    }
                    if self.show_invisibles && !p.omitted {
                        crate::invisibles::paint(
                            ui.painter(),
                            &output.galley,
                            output.galley_pos - egui::vec2(output.galley.rect.left(), 0.0),
                            format.font_size * scale,
                            palette.paper_muted,
                            true,
                            &self.session.document,
                        );
                    }
                    self.render_screenplay_cursor(ui, &output);
                    self.control_rects
                        .insert(format!("Editing paragraph {}", p.id), output.response.rect);
                    if output.response.has_focus() || output.response.clicked() {
                        let moved = ui.input(|i| {
                            i.pointer
                                .press_origin()
                                .zip(i.pointer.interact_pos())
                                .is_some_and(|(o, c)| o.distance(c) > 4.0)
                        });
                        if output.response.clicked()
                            && !ui.input(|i| i.modifiers.shift)
                            && !self.is_dragging_multi
                            && !moved
                        {
                            if self.all_selected {
                                self.all_selected = false;
                            }
                            self.active_selection = None;
                            if self.multi_selection.is_some() {
                                self.multi_selection = None;
                            }
                        }
                        self.session.select(p.id);
                    }
                    if self
                        .active_selection
                        .is_some_and(|(sel_id, a, b)| sel_id == p.id && a < b)
                        && ui.is_enabled()
                        && !output.response.has_focus()
                        && !egui::Popup::is_id_open(ui.ctx(), editor_menu_id(&output.response))
                    {
                        output.response.request_focus();
                    }
                    if self.scroll_to == Some(p.id) && ui.is_enabled() {
                        output.response.scroll_to_me(self.scroll_align);
                        output.response.request_focus();
                        ui.ctx()
                            .memory_mut(|m| m.move_focus(egui::FocusDirection::None));
                        // Focus applies next frame; make sure that frame happens so the
                        // caret is drawn immediately on the new line.
                        ui.ctx().request_repaint();
                        self.session.select(p.id);
                        self.scroll_to = None;
                    }
                    self.typewriter_caret(ui, p.id, &output, scroll_viewport_min_y);
                    let now = ui.input(|input| input.time);
                    if output.response.changed() {
                        self.proofreading_last_edit = Some(now);
                    }
                    let timer = self.session.document.writer_preferences.proofreading_timer;
                    let show_proofreading_marks = proofreading_marks_visible(
                        timer,
                        self.proofreading_last_edit,
                        now,
                        self.proofreading.is_some(),
                    );
                    if !show_proofreading_marks
                        && timer == scrupulous_studio_doc::ProofreadingTimer::AfterPause
                        && let Some(last_edit) = self.proofreading_last_edit
                    {
                        let remaining = (PROOFREADING_PAUSE_SECONDS - (now - last_edit)).max(0.0);
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_secs_f64(remaining));
                    }
                    let proofing_enabled = self.check_spelling
                        || self.check_grammar
                        || self.proof_options.check_repeated_words;
                    let issues: std::sync::Arc<Vec<scrupulous_suggest::Issue>> =
                        if show_proofreading_marks && proofing_enabled {
                            let proof_context = crate::proofing_context(&self.session.document, p);
                            let opts = self
                                .proof_options
                                .with_parenthetical(p.kind == Element::Parenthetical);
                            let writer_preferences = &self.session.document.writer_preferences;
                            let parenthetical = p.kind == Element::Parenthetical;
                            if let Some(cached) =
                                self.proof_cache.get(&text, proof_context, parenthetical)
                            {
                                cached
                            } else {
                                let mut computed =
                                    scrupulous_suggest::check_text_in_context_with_custom_words(
                                        &text,
                                        &opts,
                                        self.check_grammar,
                                        proof_context,
                                        &writer_preferences.personal_dictionary,
                                        &writer_preferences.ignored_words,
                                    );
                                retain_relevant_proof_issues(
                                    &mut computed,
                                    &text,
                                    self.check_spelling,
                                    parenthetical,
                                    script_chars,
                                );
                                let issues = std::sync::Arc::new(computed);
                                self.proof_cache.insert(
                                    &text,
                                    proof_context,
                                    parenthetical,
                                    issues.clone(),
                                );
                                issues
                            }
                        } else {
                            Default::default()
                        };

                    let hover_pos = if output.response.hovered()
                        && !output.response.secondary_clicked()
                        && !egui::Popup::is_any_open(ui.ctx())
                    {
                        ui.input(|i| i.pointer.hover_pos())
                    } else {
                        None
                    };

                    for issue in issues.as_slice() {
                        let start_char = text
                            .get(..issue.start)
                            .map(|s| s.chars().count())
                            .unwrap_or(0);
                        let end_char = text
                            .get(..issue.end)
                            .map(|s| s.chars().count())
                            .unwrap_or(0);

                        let cursor_start = output
                            .galley
                            .pos_from_cursor(egui::text::CCursor::new(start_char));
                        let cursor_end = output
                            .galley
                            .pos_from_cursor(egui::text::CCursor::new(end_char));

                        let color = match issue.kind {
                            scrupulous_suggest::IssueKind::Spelling => {
                                Color32::from_rgb(235, 55, 45)
                            }
                            scrupulous_suggest::IssueKind::Grammar => {
                                Color32::from_rgb(45, 115, 230)
                            }
                            scrupulous_suggest::IssueKind::Redundancy => {
                                theme::accent_color(ui.visuals().dark_mode)
                            }
                            scrupulous_suggest::IssueKind::Style => Color32::from_rgb(35, 150, 125),
                            scrupulous_suggest::IssueKind::Formatting => {
                                Color32::from_rgb(155, 91, 205)
                            }
                        };

                        let x0 = output.galley_pos.x + cursor_start.min.x;
                        let x1 = output.galley_pos.x + cursor_end.min.x;
                        let y = output.galley_pos.y + cursor_start.max.y + 1.0;

                        if (cursor_start.min.y - cursor_end.min.y).abs() < 2.0 {
                            draw_squiggle(ui.painter(), x0, x1, y, color);
                        } else {
                            let x_end_line = output.galley_pos.x + cursor_start.max.x + 30.0;
                            draw_squiggle(ui.painter(), x0, x_end_line, y, color);
                            let y2 = output.galley_pos.y + cursor_end.max.y + 1.0;
                            draw_squiggle(ui.painter(), output.galley_pos.x, x1, y2, color);
                        }

                        if let Some(hp) = hover_pos {
                            let rect = Rect::from_min_max(
                                Pos2::new(
                                    x0.min(x1) - 2.0,
                                    output.galley_pos.y + cursor_start.min.y,
                                ),
                                Pos2::new(x0.max(x1) + 2.0, y + 3.0),
                            );
                            if rect.contains(hp) {
                                output.response.show_tooltip_text(format!(
                                    "{}: {}",
                                    match issue.kind {
                                        scrupulous_suggest::IssueKind::Spelling => "Spelling",
                                        scrupulous_suggest::IssueKind::Grammar => "Grammar",
                                        scrupulous_suggest::IssueKind::Redundancy => "Redundancy",
                                        scrupulous_suggest::IssueKind::Style => "Style",
                                        scrupulous_suggest::IssueKind::Formatting => "Formatting",
                                    },
                                    issue.message
                                ));
                            }
                        }
                    }

                    if !p.omitted {
                        self.editor_context_menu(ui, p.id, &text, &output, &issues, p_sel_range);
                    }

                    if !self.query.is_empty()
                        && !scrupulous_studio_engine::find(&p.text, &self.query, self.match_case)
                            .is_empty()
                    {
                        ui.painter().line_segment(
                            [
                                output.response.rect.left_top(),
                                output.response.rect.left_bottom(),
                            ],
                            Stroke::new(2.0, theme::accent_color(ui.visuals().dark_mode)),
                        );
                    }
                    if self.quick_query_facts.waiting(self.active_document, p.id) {
                        let rect = egui::Rect::from_center_size(
                            output.response.rect.right_top() + egui::vec2(-8.0, 8.0),
                            egui::Vec2::splat(12.0),
                        );
                        egui::Spinner::new().size(12.0).paint_at(ui, rect);
                    }
                    let edit_range = output.cursor_range.or(range);
                    let edit_cursor = edit_range
                        .map_or_else(|| text.chars().count(), |range| range.primary.index.0);
                    if output.response.changed()
                        && quick_query_enabled
                        && quick_query::editing_request(&text, edit_cursor)
                    {
                        self.last_space_press = None;
                        self.command(Command::SetText {
                            id: p.id,
                            text: text.clone(),
                        });
                    } else if output.response.changed() {
                        let now = ui.input(|i| i.time);
                        let mut chars: Vec<char> = text.chars().collect();
                        let current_range = egui::text_edit::TextEditState::load(ui.ctx(), id)
                            .and_then(|s| s.cursor.char_range());
                        let current_cursor = current_range
                            .map(|r| r.primary.index.0)
                            .unwrap_or(chars.len());
                        let mut updated_cursor = current_cursor;
                        let mut double_spaced = false;

                        if current_cursor >= 2 && current_cursor <= chars.len() {
                            let c1 = chars.get(current_cursor.saturating_sub(1)).copied();
                            let c2 = chars.get(current_cursor.saturating_sub(2)).copied();
                            if c1 == Some(' ') && c2 == Some(' ') {
                                if current_cursor >= 3
                                    && is_word_char(chars[current_cursor - 3])
                                    && self.last_space_press.is_some_and(
                                        |(last_id, last_t, last_pos)| {
                                            last_id == p.id
                                                && last_pos == current_cursor - 1
                                                && now - last_t <= 0.55
                                        },
                                    )
                                {
                                    chars[current_cursor - 2] = '.';
                                    chars[current_cursor - 1] = ' ';
                                    double_spaced = true;
                                    self.last_space_press = None;
                                }
                            } else if c1 == Some(' ') && c2 != Some(' ') {
                                self.last_space_press = Some((p.id, now, current_cursor));
                            } else {
                                self.last_space_press = None;
                            }
                        } else {
                            self.last_space_press = None;
                        }

                        let typed_space = ui.input(|input| {
                            input.events.iter().any(|event| {
                                matches!(event, egui::Event::Text(value) if value.ends_with(' '))
                            })
                        });
                        if self.session.document.writer_preferences.sentence_spacing == 2
                            && typed_space
                            && current_cursor > 0
                            && current_cursor <= chars.len()
                            && chars[current_cursor - 1] == ' '
                            && sentence_ending_before_space(&chars, current_cursor - 1)
                            && chars.get(current_cursor) != Some(&' ')
                        {
                            chars.insert(current_cursor, ' ');
                            updated_cursor += 1;
                        }

                        let preferences = self.session.document.writer_preferences.clone();
                        let typed_character = ui.input(|input| {
                            input.events.iter().find_map(|event| match event {
                                egui::Event::Text(value) => {
                                    let mut chars = value.chars();
                                    let first = chars.next()?;
                                    chars.next().is_none().then_some(first)
                                }
                                _ => None,
                            })
                        });
                        let selection_is_empty =
                            range.is_none_or(|range| range.primary.index == range.secondary.index);
                        let mut auto_paired = false;
                        let pair_this_delimiter =
                            typed_character.is_some_and(|typed| match typed {
                                '(' | ')' => preferences.auto_pair_parentheses,
                                '[' | ']' | '{' | '}' => preferences.auto_pair_brackets,
                                '"' | '\'' => preferences.auto_pair_quotes,
                                _ => false,
                            });
                        if pair_this_delimiter
                            && selection_is_empty
                            && let Some(typed) = typed_character
                            && current_cursor > 0
                            && chars.get(current_cursor - 1) == Some(&typed)
                        {
                            let next = chars.get(current_cursor).copied();
                            if is_pair_closer(typed, next, preferences.smart_quotes) {
                                chars.remove(current_cursor - 1);
                                updated_cursor = current_cursor;
                                auto_paired = true;
                            } else if let Some(closer) = opening_pair_closer(
                                typed,
                                &chars,
                                current_cursor - 1,
                                p.kind == Element::Parenthetical,
                            ) && next != Some(closer)
                            {
                                chars.insert(current_cursor, closer);
                                auto_paired = true;
                            }
                        }

                        let mut cursor_adjusted = double_spaced || auto_paired;
                        let raw: String = chars.into_iter().collect();
                        let mut raw = raw;
                        if preferences.autocorrect {
                            let (corrected, corrected_cursor) = apply_custom_autocorrect(
                                &raw,
                                updated_cursor,
                                &preferences.autocorrect_replacements,
                                false,
                            );
                            if corrected != raw {
                                raw = corrected;
                                updated_cursor = corrected_cursor;
                                cursor_adjusted = true;
                            }
                            let (corrected, corrected_cursor) = apply_builtin_autocorrect(
                                &raw,
                                updated_cursor,
                                preferences.autocorrect_apostrophe_fixes,
                                preferences.autocorrect_common_typos,
                                &preferences.personal_dictionary,
                                false,
                            );
                            if corrected != raw {
                                raw = corrected;
                                updated_cursor = corrected_cursor;
                                cursor_adjusted = true;
                            }
                            raw = autocorrect_text(&raw);
                        }
                        let is_novel = self.session.document.kind.is_novel();
                        let (converted, typo_cursor) = apply_punctuation_conversions(
                            &raw,
                            updated_cursor,
                            self.session.document.kind,
                            preferences.convert_dashes,
                            preferences.convert_ellipses,
                        );
                        if typo_cursor != updated_cursor {
                            cursor_adjusted = true;
                        }
                        let smart_punctuation = if preferences.smart_quotes {
                            apply_smart_quotes(&converted)
                        } else {
                            converted
                        };
                        updated_cursor = typo_cursor;

                        text = smart_punctuation;
                        if preferences.autocorrect_double_capitals {
                            text = autocorrect_double_capitals(&text);
                        }
                        if p.kind != Element::Parenthetical && preferences.autocapitalize_first_word
                        {
                            text = auto_capitalize_text(&text);
                        }

                        if is_novel {
                            let trimmed = text.trim();
                            let current_elem = self.session.document.element_name(p);
                            if (trimmed == "***"
                                || trimmed == "* * *"
                                || trimmed == "---"
                                || trimmed == "#")
                                && current_elem != "Scene Break"
                            {
                                text = "* * *".to_string();
                                updated_cursor = 5;
                                cursor_adjusted = true;
                                self.command(Command::SetElement {
                                    id: p.id,
                                    name: "Scene Break".into(),
                                });
                            } else {
                                let prev_elem_is_quote = if let Some(idx) = self
                                    .session
                                    .document
                                    .paragraphs
                                    .iter()
                                    .position(|para| para.id == p.id)
                                {
                                    if idx > 0 {
                                        let prev = &self.session.document.paragraphs[idx - 1];
                                        let name = self.session.document.element_name(prev);
                                        name == "Epigraph"
                                            || name == "Block Quote"
                                            || name == "Poetry / Verse"
                                    } else {
                                        false
                                    }
                                } else {
                                    false
                                };
                                if (trimmed.starts_with('—') || trimmed.starts_with("--"))
                                    && (current_elem == "Epigraph"
                                        || current_elem == "Block Quote"
                                        || current_elem == "Poetry / Verse"
                                        || ((current_elem == "First Paragraph"
                                            || current_elem == "Body Text")
                                            && prev_elem_is_quote))
                                    && current_elem != "Attribution"
                                {
                                    self.command(Command::SetElement {
                                        id: p.id,
                                        name: "Attribution".into(),
                                    });
                                }
                            }
                        }
                        if p.kind == Element::Parenthetical {
                            let added_open = !text.starts_with('(');
                            text = scrupulous_studio_engine::format_parenthetical_text(&text);
                            if added_open {
                                updated_cursor += 1;
                                cursor_adjusted = true;
                            }
                            let max_inner = text.chars().count().saturating_sub(1).max(1);
                            if updated_cursor > max_inner {
                                updated_cursor = max_inner;
                                cursor_adjusted = true;
                            } else if updated_cursor == 0 {
                                updated_cursor = 1;
                                cursor_adjusted = true;
                            }
                        }
                        let trimmed = text.trim_start();
                        if self.session.document.kind.is_screenplay() {
                            let is_new_scene_heading = p.kind == Element::Action
                                && is_scene_heading_prefix(&self.session.document, trimmed);
                            if preferences.format_scene_headings
                                && (p.kind == Element::SceneHeading || is_new_scene_heading)
                            {
                                text = text.to_uppercase();
                                if is_new_scene_heading {
                                    self.command(Command::SetKind {
                                        id: p.id,
                                        kind: Element::SceneHeading,
                                    });
                                }
                            } else {
                                let is_new_transition = p.kind == Element::Action
                                    && is_transition(&self.session.document, trimmed);
                                if preferences.auto_format_transitions
                                    && (p.kind == Element::Transition || is_new_transition)
                                {
                                    text = text.to_uppercase();
                                    if is_new_transition {
                                        self.command(Command::SetKind {
                                            id: p.id,
                                            kind: Element::Transition,
                                        });
                                    }
                                } else {
                                    let is_new_shot_heading =
                                        p.kind == Element::Action && is_shot_heading(trimmed);
                                    if preferences.auto_format_shot_headings
                                        && (p.kind == Element::Shot || is_new_shot_heading)
                                    {
                                        text = text.to_uppercase();
                                        if is_new_shot_heading {
                                            self.command(Command::SetKind {
                                                id: p.id,
                                                kind: Element::Shot,
                                            });
                                        }
                                    }
                                }
                            }
                        }
                        self.command(Command::SetText {
                            id: p.id,
                            text: text.clone(),
                        });

                        if cursor_adjusted
                            && let Some(mut state) =
                                egui::text_edit::TextEditState::load(ui.ctx(), id)
                        {
                            state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::one(
                                    egui::text::CCursor::new(updated_cursor),
                                )));
                            state.store(ui.ctx(), id);
                        }
                    }
                    if picker_open {
                        let selected_name = if enter && !picker_escape {
                            self.session
                                .document
                                .element_definitions
                                .get(self.element_picker_selection)
                                .map(|definition| definition.name.clone())
                        } else {
                            None
                        };
                        let clicked_name = if selected_name.is_none() && !picker_escape {
                            self.element_picker_ui(ui, p.id, output.response.rect)
                        } else {
                            None
                        };
                        if let Some(name) = selected_name.or(clicked_name) {
                            self.command(Command::SetElement { id: p.id, name });
                            self.element_picker_active = None;
                            self.element_picker_rect = None;
                            self.element_picker_source_rect = None;
                            self.completion_source_rect = None;
                            self.active_selection = None;
                            output.response.request_focus();
                            if let Some(mut state) =
                                egui::text_edit::TextEditState::load(ui.ctx(), id)
                            {
                                state
                                    .cursor
                                    .set_char_range(Some(egui::text::CCursorRange::one(
                                        egui::text::CCursor::new(0),
                                    )));
                                state.store(ui.ctx(), id);
                            }
                            ui.ctx().memory_mut(|memory| {
                                memory.request_focus(id);
                                memory.move_focus(egui::FocusDirection::None);
                            });
                            ui.ctx().request_repaint();
                        } else if picker_escape {
                            self.element_picker_active = None;
                            self.element_picker_rect = None;
                            self.element_picker_source_rect = None;
                            self.completion_source_rect = None;
                            output.response.request_focus();
                            ui.ctx().request_repaint();
                        }
                        return;
                    }
                    if enter
                        && quick_query_enabled
                        && edit_range
                            .is_none_or(|range| range.primary.index == range.secondary.index)
                        && let Some(mutation) = quick_query::QuickQueryMutation::prepare(
                            &text,
                            edit_cursor,
                            self.quick_query_facts.available(),
                            self.quick_query_facts.ready(),
                        )
                        && let Some(paragraph) = self.session.document.paragraph(p.id).cloned()
                    {
                        let focus = match mutation {
                            quick_query::QuickQueryMutation::Fact { line, question } => {
                                self.start_quick_query_fact(&paragraph, line, question, ui.ctx())
                            }
                            mutation => self.apply_quick_query_mutation(&paragraph, mutation),
                        };
                        if let Some((target, offset)) = focus {
                            self.finish_quick_query_focus(ui.ctx(), p.id, target, offset);
                        }
                        return;
                    }
                    let accepts_guessed_character = enter
                        && p.kind == Element::Character
                        && self.session.document.smart_types.show_window
                        && completion_count > 0;
                    if enter
                        && text.trim().is_empty()
                        && self.session.document.kind.is_screenplay()
                        && !scene_heading
                        && !accepts_guessed_character
                    {
                        if !text.is_empty() {
                            self.command(Command::SetText {
                                id: p.id,
                                text: String::new(),
                            });
                        }
                        self.element_picker_active = Some((self.active_document, p.id));
                        self.element_picker_selection = self
                            .session
                            .document
                            .element_definitions
                            .iter()
                            .position(|definition| {
                                definition.name == self.session.document.element_name(p)
                            })
                            .unwrap_or(0);
                        self.completion_active = None;
                        self.completion_rect = None;
                        self.completion_source_rect = None;
                        self.element_picker_ui(ui, p.id, output.response.rect);
                        output.response.request_focus();
                        ui.ctx().request_repaint();
                        return;
                    }
                    // The text edit may have moved the caret during this frame.
                    let completion_caret = if prose_completion {
                        let current = output.cursor_range
                            .map_or(cursor, |range| range.primary.index.0);
                        text.char_indices().nth(current).map_or(text.len(), |(i, _)| i)
                    } else {
                        text.len()
                    };
                    let completion_text = &text[..completion_caret];
                    let mut completion = if completion_count > 0
                        && (enter && !scene_heading
                            || completion_end
                            || tab && p.kind == Element::Transition)
                    {
                        self.keyboard_completion(p.id, completion_text, enter)
                    } else if !completion_at_caret {
                        self.completion_rect = None;
                        None
                    } else {
                        let completion_cursor = output.cursor_range.and_then(|range| {
                            (range.primary.index == range.secondary.index
                                && (prose_completion || range.primary.index.0 == text.chars().count()))
                            .then(|| {
                                output
                                    .galley
                                    .pos_from_cursor(range.primary)
                                    .translate(output.galley_pos.to_vec2())
                            })
                        });
                        self.completion_ui(
                            ui,
                            p.id,
                            output.response.rect,
                            completion_text,
                            output.response.has_focus(),
                            completion_cursor,
                        )
                    };
                    let scene_heading_enter = enter
                        && completion_count > 0
                        && scene_heading
                        && crate::smart_types::scene_heading_accepts_enter(
                            &text,
                            &self.session.document.smart_types,
                        );
                    if scene_heading
                        && (tab || scene_heading_enter)
                        && range.is_none_or(|range| range.primary.index == range.secondary.index)
                        && cursor >= text.chars().count()
                    {
                        let settings = &self.session.document.smart_types;
                        let intro_separator = settings.intro_separator.clone();
                        let time_separator = settings.time_separator.clone();
                        let intro_marker = intro_separator.trim();
                        let time_marker = time_separator.trim();
                        let suggestions = self.completion_suggestions(p.id, &text);
                        let selected = suggestions
                            .get(self.completion_selection)
                            .cloned()
                            .or_else(|| suggestions.first().cloned());
                        if !text.contains(intro_marker) {
                            completion = Some(selected.unwrap_or_else(|| {
                                append_scene_separator(text.trim_end(), &intro_separator)
                            }));
                        } else if !text.contains(time_marker) {
                            let location = text
                                .split_once(intro_marker)
                                .map(|(_, location)| location.trim());
                            if location.is_some_and(|location| !location.is_empty()) {
                                completion = Some(append_scene_separator(
                                    &selected.unwrap_or_else(|| text.clone()),
                                    &time_separator,
                                ));
                            } else if let Some(selected) = selected {
                                completion =
                                    Some(append_scene_separator(&selected, &time_separator));
                            } else {
                                self.completion_selection_by_keyboard = true;
                                self.status = "Type a location, then press Tab for the time".into();
                                return;
                            }
                        } else if completion_count > 0 {
                            completion = selected;
                        }
                    }
                    let mut character_extension = false;
                    let prose_word_completion =
                        matches!(p.kind, Element::Action | Element::Dialogue)
                            && text
                                .trim_end()
                                .rsplit_once(char::is_whitespace)
                                .is_some_and(|(before_word, _)| !before_word.trim().is_empty());
                    if tab
                        && (p.kind == Element::Character || prose_word_completion || contextual_completion)
                        && !text.trim().is_empty()
                    {
                        if p.kind == Element::Character
                            && self.session.document.smart_types.tab_extensions
                            && self.session.document.smart_types.character_matching
                            && !text.contains('(')
                            && !self.completion_selection_by_keyboard
                        {
                            completion = Some(format!("{} (", text.trim_end()));
                            character_extension = true;
                        } else if completion_count > 0 {
                            completion = completion.or_else(|| {
                                let suggestions = self.completion_suggestions(p.id, completion_text);
                                suggestions
                                    .get(self.completion_selection)
                                    .cloned()
                                    .or_else(|| suggestions.first().cloned())
                            });
                        }
                    }
                    if let Some(value) = completion {
                        let sentence_suggestion = prose_completion
                            && crate::smart_types::completion_is_sentence(
                                &self.completion_cache,
                                self.completion_selection,
                            );
                        let replacement_end = if prose_completion {
                            if sentence_suggestion {
                                crate::smart_types::completion_sentence_end(&text, completion_caret)
                            } else {
                                completion_caret
                                    + text[completion_caret..]
                                        .chars()
                                        .take_while(|ch| ch.is_alphabetic())
                                        .map(char::len_utf8)
                                        .sum::<usize>()
                            }
                        } else {
                            text.len()
                        };
                        let value = if sentence_suggestion {
                            let start = completion_text.len()
                                - scrupulous_switcher::text::completion_fragment(p.kind, completion_text).len();
                            if let Some(sentence) = value.get(start..) {
                                let end = crate::smart_types::completion_sentence_end(sentence, 0);
                                value[..start + end].to_owned()
                            } else {
                                value
                            }
                        } else {
                            value
                        };
                        let mut formatted_value = if prose_completion {
                            let start = completion_text.len()
                                - scrupulous_switcher::text::completion_fragment(p.kind, completion_text).len();
                            if let Some(fragment) = value.get(start..) {
                                format!(
                                    "{}{}",
                                    &text[..start],
                                    format_completion_text_with_preferences(
                                        p.kind, fragment, &self.session.document.writer_preferences,
                                    )
                                )
                            } else {
                                value
                            }
                        } else {
                            format_completion_text_with_preferences(
                                p.kind, &value, &self.session.document.writer_preferences,
                            )
                        };
                        let suffix = &text[replacement_end..];
                        if (enter || tab || matches!(p.kind, Element::Action | Element::Dialogue))
                            && !matches!(p.kind, Element::Character | Element::Parenthetical)
                            && suffix.is_empty()
                            && !formatted_value
                                .chars()
                                .last()
                                .is_some_and(|character| character.is_whitespace())
                        {
                            formatted_value.push(' ');
                        }
                        let completion_cursor = formatted_value.chars().count();
                        formatted_value.push_str(suffix);
                        self.command(Command::SetText {
                            id: p.id,
                            text: formatted_value.clone(),
                        });
                        output.response.request_focus();
                        if let Some(mut state) = egui::text_edit::TextEditState::load(ui.ctx(), id)
                        {
                            state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::one(
                                    egui::text::CCursor::new(completion_cursor
                                        .saturating_sub(usize::from(p.kind == Element::Parenthetical))),
                                )));
                            state.store(ui.ctx(), id);
                        }
                        ui.ctx().memory_mut(|memory| {
                            memory.request_focus(id);
                            memory.move_focus(egui::FocusDirection::None);
                        });
                        self.active_selection = None;
                        if p.kind == Element::Character && !character_extension {
                            if enter {
                                *queued = Some(Command::Split {
                                    id: p.id,
                                    offset: formatted_value.chars().count(),
                                });
                                ui.ctx().request_repaint();
                            } else if tab && !self.session.document.smart_types.tab_extensions {
                                *queued = Some(Command::SplitToElement {
                                    id: p.id,
                                    offset: formatted_value.chars().count(),
                                    element: "Parenthetical".into(),
                                });
                                ui.ctx().request_repaint();
                            }
                        } else if tab && p.kind == Element::Transition {
                            *queued = Some(Command::SplitToElement {
                                id: p.id,
                                offset: formatted_value.chars().count(),
                                element: screenplay_tab_target(&self.session.document, p),
                            });
                            ui.ctx().request_repaint();
                        }
                        // Accepting a completion consumes Enter; don't let it
                        // fall through to the paragraph-splitting handler.
                        return;
                    }
                    if cmd_shift_enter
                        || cmd_shift_x
                        || cmd_enter
                        || shift_enter
                        || enter
                        || tab
                        || shift_tab
                        || back
                    {
                        self.preferred_cursor_col = None;
                    }
                    if cmd_shift_x {
                        let mut chars: Vec<char> = text.chars().collect();
                        let current_range = egui::text_edit::TextEditState::load(ui.ctx(), id)
                            .and_then(|s| s.cursor.char_range())
                            .or(range);
                        let (start, end) = if let Some(r) = current_range {
                            let a = r.primary.index.0.min(r.secondary.index.0);
                            let b = r.primary.index.0.max(r.secondary.index.0);
                            (a.min(chars.len()), b.min(chars.len()))
                        } else {
                            (cursor.min(chars.len()), cursor.min(chars.len()))
                        };
                        let placeholder = "[XXX] ";
                        let placeholder_chars: Vec<char> = placeholder.chars().collect();
                        chars.splice(start..end, placeholder_chars.clone());
                        let new_pos = start + placeholder_chars.len();
                        let new_text: String = chars.into_iter().collect();
                        self.command(Command::SetText {
                            id: p.id,
                            text: new_text,
                        });
                        self.active_selection = None;
                        if let Some(mut state) = egui::text_edit::TextEditState::load(ui.ctx(), id)
                        {
                            state
                                .cursor
                                .set_char_range(Some(egui::text::CCursorRange::one(
                                    egui::text::CCursor::new(new_pos),
                                )));
                            state.store(ui.ctx(), id);
                        }
                        output.response.request_focus();
                        ui.ctx().request_repaint();
                        return;
                    } else if cmd_shift_enter {
                        if self.session.document.kind == scrupulous_studio_doc::DocumentKind::Novel {
                            if text.trim().is_empty() {
                                self.command(Command::SetElement {
                                    id: p.id,
                                    name: "Poetry / Verse".into(),
                                });
                                output.response.request_focus();
                                ui.ctx().request_repaint();
                                return;
                            } else {
                                let mut offset = cursor;
                                if let Some(r) = range {
                                    let a = r.primary.index.0.min(r.secondary.index.0);
                                    let b = r.primary.index.0.max(r.secondary.index.0);
                                    if a != b {
                                        let before: String = text.chars().take(a).collect();
                                        let after: String = text.chars().skip(b).collect();
                                        self.command(Command::SetText {
                                            id: p.id,
                                            text: format!("{before}{after}"),
                                        });
                                        offset = a;
                                    }
                                }
                                *queued = Some(Command::SplitToElement {
                                    id: p.id,
                                    offset,
                                    element: "Poetry / Verse".into(),
                                });
                                ui.ctx().request_repaint();
                                return;
                            }
                        } else {
                            self.insert_page_break_after_selection();
                            ui.ctx().request_repaint();
                            return;
                        }
                    } else if cmd_enter {
                        self.insert_page_break_after_selection();
                        ui.ctx().request_repaint();
                        return;
                    } else if shift_enter {
                        if self.session.document.kind == scrupulous_studio_doc::DocumentKind::Novel {
                            let current_elem = self.session.document.element_name(p);
                            if current_elem == "Poetry / Verse" {
                                let mut offset = cursor;
                                if let Some(r) = range {
                                    let a = r.primary.index.0.min(r.secondary.index.0);
                                    let b = r.primary.index.0.max(r.secondary.index.0);
                                    if a != b {
                                        let before: String = text.chars().take(a).collect();
                                        let after: String = text.chars().skip(b).collect();
                                        self.command(Command::SetText {
                                            id: p.id,
                                            text: format!("{before}{after}"),
                                        });
                                        offset = a;
                                    }
                                }
                                *queued = Some(Command::SplitToElement {
                                    id: p.id,
                                    offset,
                                    element: "Poetry / Verse".into(),
                                });
                                ui.ctx().request_repaint();
                                return;
                            }

                            if text.trim().is_empty() {
                                self.command(Command::SetElement {
                                    id: p.id,
                                    name: "Flush Paragraph".into(),
                                });
                                output.response.request_focus();
                                ui.ctx().request_repaint();
                                return;
                            } else {
                                let mut offset = cursor;
                                if let Some(r) = range {
                                    let a = r.primary.index.0.min(r.secondary.index.0);
                                    let b = r.primary.index.0.max(r.secondary.index.0);
                                    if a != b {
                                        let before: String = text.chars().take(a).collect();
                                        let after: String = text.chars().skip(b).collect();
                                        self.command(Command::SetText {
                                            id: p.id,
                                            text: format!("{before}{after}"),
                                        });
                                        offset = a;
                                    }
                                }
                                *queued = Some(Command::SplitToElement {
                                    id: p.id,
                                    offset,
                                    element: "Flush Paragraph".into(),
                                });
                                ui.ctx().request_repaint();
                                return;
                            }
                        } else {
                            let current_range = egui::text_edit::TextEditState::load(ui.ctx(), id)
                                .and_then(|s| s.cursor.char_range())
                                .or(range);
                            let mut chars: Vec<char> = text.chars().collect();
                            let (start, end) = if let Some(r) = current_range {
                                let a = r.primary.index.0.min(r.secondary.index.0);
                                let b = r.primary.index.0.max(r.secondary.index.0);
                                (a.min(chars.len()), b.min(chars.len()))
                            } else {
                                (cursor.min(chars.len()), cursor.min(chars.len()))
                            };
                            chars.splice(start..end, ['\n']);
                            let new_pos = start + 1;
                            let raw: String = chars.into_iter().collect();
                            let (new_text, new_pos) =
                                format_completion_text_with_preferences_at_cursor(
                                    p.kind,
                                    &raw,
                                    &self.session.document.writer_preferences,
                                    new_pos,
                                );
                            self.command(Command::SetText {
                                id: p.id,
                                text: new_text,
                            });
                            self.active_selection = None;
                            self.last_space_press = None;
                            if let Some(mut state) =
                                egui::text_edit::TextEditState::load(ui.ctx(), id)
                            {
                                state
                                    .cursor
                                    .set_char_range(Some(egui::text::CCursorRange::one(
                                        egui::text::CCursor::new(new_pos),
                                    )));
                                state.store(ui.ctx(), id);
                            }
                            output.response.request_focus();
                            ui.ctx().request_repaint();
                        }
                    } else if enter {
                        let is_novel =
                            self.session.document.kind == scrupulous_studio_doc::DocumentKind::Novel;
                        let current_elem = self.session.document.element_name(p);

                        if is_novel
                            && (current_elem == "Poetry / Verse"
                                || current_elem == "Flush Paragraph")
                            && text.trim().is_empty()
                        {
                            self.command(Command::SetElement {
                                id: p.id,
                                name: "Body Text".into(),
                            });
                            output.response.request_focus();
                            ui.ctx().request_repaint();
                            return;
                        }

                        if is_novel && text.trim().is_empty() {
                            let p_idx = self
                                .session
                                .document
                                .paragraphs
                                .iter()
                                .position(|para| para.id == p.id);
                            if let Some(idx) = p_idx
                                && idx > 0
                            {
                                let prev = &self.session.document.paragraphs[idx - 1];
                                let prev_elem = self.session.document.element_name(prev);
                                if prev_elem == "Scene Break" {
                                    self.command(Command::SetElement {
                                        id: p.id,
                                        name: "Chapter Title".into(),
                                    });
                                    output.response.request_focus();
                                    ui.ctx().request_repaint();
                                    return;
                                } else if prev_elem != "Chapter Title"
                                    && prev_elem != "Part Heading"
                                {
                                    self.command(Command::SetElement {
                                        id: p.id,
                                        name: "Scene Break".into(),
                                    });
                                    self.command(Command::SetText {
                                        id: p.id,
                                        text: "* * *".into(),
                                    });
                                    output.response.request_focus();
                                    ui.ctx().request_repaint();
                                    return;
                                }
                            }
                        }

                        let mut offset = egui::text_edit::TextEditState::load(ui.ctx(), id)
                            .and_then(|state| state.cursor.char_range())
                            .map(|range| range.primary.index.0)
                            .unwrap_or(cursor);
                        let preferences = self.session.document.writer_preferences.clone();
                        if preferences.autocorrect
                            && range
                                .is_none_or(|range| range.primary.index == range.secondary.index)
                        {
                            let (custom_corrected, custom_cursor) = apply_custom_autocorrect(
                                &text,
                                offset,
                                &preferences.autocorrect_replacements,
                                true,
                            );
                            let (corrected, corrected_cursor) = apply_builtin_autocorrect(
                                &custom_corrected,
                                custom_cursor,
                                preferences.autocorrect_apostrophe_fixes,
                                preferences.autocorrect_common_typos,
                                &preferences.personal_dictionary,
                                true,
                            );
                            let corrected = autocorrect_text(&corrected);
                            if corrected != text {
                                text = corrected;
                                self.command(Command::SetText {
                                    id: p.id,
                                    text: text.clone(),
                                });
                                offset = corrected_cursor;
                            }
                        }
                        if preferences.auto_format_character_cues
                            && self.session.document.kind.is_screenplay()
                            && p.kind == Element::Action
                            && range
                                .is_none_or(|range| range.primary.index == range.secondary.index)
                            && offset >= text.chars().count()
                            && is_known_character_cue(&self.session.document, &text)
                        {
                            text = text.trim().to_uppercase();
                            self.command(Command::SetText {
                                id: p.id,
                                text: text.clone(),
                            });
                            self.command(Command::SetKind {
                                id: p.id,
                                kind: Element::Character,
                            });
                            offset = text.chars().count();
                        }
                        if let Some(r) = range {
                            let a = r.primary.index.0.min(r.secondary.index.0);
                            let b = r.primary.index.0.max(r.secondary.index.0);
                            if a != b {
                                let before: String = text.chars().take(a).collect();
                                let after: String = text.chars().skip(b).collect();
                                self.command(Command::SetText {
                                    id: p.id,
                                    text: format!("{before}{after}"),
                                });
                                offset = a;
                            }
                        }
                        if p.kind == Element::Parenthetical {
                            let len = self
                                .session
                                .document
                                .paragraph(p.id)
                                .map_or(source_len, |para| para.text.chars().count());
                            if offset + 1 == len
                                && self
                                    .session
                                    .document
                                    .paragraph(p.id)
                                    .is_some_and(|para| para.text.ends_with(')'))
                            {
                                offset = len;
                            }
                        }
                        *queued = Some(Command::Split { id: p.id, offset });
                    } else if tab {
                        if self.session.document.kind.is_long_form() {
                            let current_elem = self.session.document.element_name(p);
                            let norm_elem = match current_elem {
                                "Section Separator" => "Scene Break",
                                other => other,
                            };
                            let cycle = if self.session.document.kind.is_academic_writing() {
                                ACADEMIC_ELEMENT_CYCLE
                            } else {
                                NOVEL_ELEMENT_CYCLE
                            };
                            let idx = cycle
                                .iter()
                                .position(|&name| name == norm_elem)
                                .unwrap_or(0);
                            let next_elem = cycle[(idx + 1) % cycle.len()];
                            *queued = Some(Command::SetElement {
                                id: p.id,
                                name: next_elem.into(),
                            });
                        } else if text.trim().is_empty()
                            || !self.session.document.kind.is_screenplay()
                        {
                            *queued = Some(Command::SetKind {
                                id: p.id,
                                kind: p.kind.after_tab(),
                            });
                        } else {
                            *queued = Some(Command::SplitToElement {
                                id: p.id,
                                offset: cursor.min(text.chars().count()),
                                element: screenplay_tab_target(&self.session.document, p),
                            });
                        }
                    } else if shift_tab {
                        if self.session.document.kind.is_long_form() {
                            let current_elem = self.session.document.element_name(p);
                            let norm_elem = match current_elem {
                                "Section Separator" => "Scene Break",
                                other => other,
                            };
                            let cycle = if self.session.document.kind.is_academic_writing() {
                                ACADEMIC_ELEMENT_CYCLE
                            } else {
                                NOVEL_ELEMENT_CYCLE
                            };
                            let idx = cycle
                                .iter()
                                .position(|&name| name == norm_elem)
                                .unwrap_or(0);
                            let prev_elem = cycle[(idx + cycle.len() - 1) % cycle.len()];
                            *queued = Some(Command::SetElement {
                                id: p.id,
                                name: prev_elem.into(),
                            });
                        } else {
                            *queued = Some(Command::SetKind {
                                id: p.id,
                                kind: p.kind.before_tab(),
                            });
                        }
                    } else if back {
                        *queued = Some(Command::MergePrevious { id: p.id });
                    }
                    if !self.session.document.revisions.is_empty() {
                        let mut start = 0;
                        for row in &output.galley.rows {
                            let end = start
                                + row.char_count_excluding_newline().0
                                + usize::from(row.ends_with_newline);
                            let raw_start = display_source
                                .as_ref()
                                .and_then(|ds| ds.get(start).copied())
                                .unwrap_or(start);
                            let raw_end = display_source
                                .as_ref()
                                .and_then(|ds| ds.get(end).copied())
                                .unwrap_or(end);
                            let ids = self
                                .session
                                .document
                                .revision_at_with_len(p, raw_start, raw_end, source_len);
                            if let Some(r) = ids
                                .into_iter()
                                .filter(|id| {
                                    self.session.document.visible_revision(*id, page_revision)
                                })
                                .max_by_key(|id| self.session.document.revision_index(*id))
                                .and_then(|id| {
                                    self.session.document.revisions.iter().find(|r| r.id == id)
                                })
                            {
                                let pos = egui::pos2(
                                    paper_left
                                        + self.session.document.revision_settings.mark_location
                                            * 72.0
                                            * scale,
                                    output.galley_pos.y + row.pos.y,
                                );
                                ui.painter().text(
                                    pos,
                                    Align2::LEFT_TOP,
                                    &r.mark,
                                    document_display_font(
&self.session.document,
                                        FONT_SIZE * scale,
                                        &Default::default(),
                                    ),
                                    foreground,
                                );
                                self.control_rects.insert(
                                    format!("Revision mark {} {}", p.id, start),
                                    Rect::from_min_size(pos, Vec2::splat(12.0 * scale)),
                                );
                            }
                            start = end;
                        }
                    }
                    if p.kind == Element::SceneHeading && self.session.document.show_scene_numbers {
                        let ns = &self.session.document.scene_number_settings;
                        let number = numbers.get(&p.id).map_or("", String::as_str);
                        let number_width = number.chars().count() as f32
                            * character_width(&self.session.document, FONT_SIZE);
                        let text_right = output.galley.rows.first().map_or(0.0, |row| {
                            (output.galley_pos.x + row.rect().right() - paper_left) / scale
                        });
                        let right_x = (ns.right * 72.0 - number_width)
                            .min(self.session.document.revision_settings.mark_location * 72.0
                                - number_width - 12.0)
                            .max(text_right + 7.0)
                            .min(self.session.document.paper.size().0 - 6.0 - number_width);
                        for x in [
                            ns.show_left.then_some(ns.left * 72.0),
                            ns.show_right.then_some(right_x),
                        ]
                        .into_iter()
                        .flatten()
                        {
                            ui.painter().text(
                                egui::pos2(paper_left + x * scale, output.galley_pos.y),
                                Align2::LEFT_TOP,
                                number,
                                document_display_font(
&self.session.document,
                                    FONT_SIZE * scale,
                                    &Default::default(),
                                ),
                                foreground,
                            );
                        }
                    }
                });
            });
        });
    }

    pub(crate) fn writing(&mut self, ui: &mut egui::Ui) {
        let storage_bin_press = self.storage_bin_selection_on_press(ui);
        if self
            .element_picker_active
            .is_some_and(|(document, paragraph)| {
                document != self.active_document
                    || self.session.document.paragraph(paragraph).is_none()
            })
        {
            self.element_picker_active = None;
            self.element_picker_rect = None;
            self.element_picker_source_rect = None;
        }
        if ui.input(|input| input.pointer.any_pressed())
            && let Some(pos) = ui.input(|input| input.pointer.interact_pos())
            && !self.completion_rect.is_some_and(|r| r.contains(pos))
            && !self.completion_source_rect.is_some_and(|r| r.contains(pos))
        {
            self.completion_active = None;
        }
        if ui.input(|input| input.pointer.any_pressed())
            && let Some(pos) = ui.input(|input| input.pointer.interact_pos())
            && self.element_picker_active.is_some()
            && !self
                .element_picker_rect
                .is_some_and(|rect| rect.contains(pos))
            && !self
                .element_picker_source_rect
                .is_some_and(|rect| rect.contains(pos))
        {
            self.element_picker_active = None;
            self.element_picker_rect = None;
            self.element_picker_source_rect = None;
        }
        let paper_width = self.session.document.paper.size().0;
        let paper_height = self.session.document.paper.size().1;
        let paged = self.view == View::Pages;
        let metrics = self.session.page_metrics();
        let scale = self.script_scale(ui.available_width());
        self.margin_ruler(ui, scale, "writing-scroll");
        let width = paper_width * scale;
        let free_form = self.session.document.kind == scrupulous_studio_doc::DocumentKind::FreeForm;
        let palette = self.palette();
        let foreground = palette.paper_ink;
        let background = palette.paper;
        let typewriter_anchored = self.typewriter_active() && self.typewriter.center_caret;
        let typewriter_position = match self.typewriter.position {
            crate::TypewriterPosition::OneThird => 1.0 / 3.0,
            crate::TypewriterPosition::Center => 0.5,
        };
        let typewriter_top_padding = if typewriter_anchored {
            ui.available_height() * typewriter_position
        } else {
            0.0
        };
        let typewriter_bottom_padding = if typewriter_anchored {
            ui.available_height() * (1.0 - typewriter_position)
        } else {
            0.0
        };
        let mut queued = None;

        let scale_bits = scale.to_bits();
        let ppp_bits = ui.ctx().pixels_per_point().to_bits();
        let paper_height_bits = paper_height.to_bits();

        let (numbers, script_chars, page_groups, tags_by_paragraph, paragraph_indices) = {
            let is_valid = self.writing_cache.as_ref().is_some_and(|c| {
                c.document_id == self.active_document
                    && c.generation == self.session.generation
                    && c.para_count == self.session.document.paragraphs.len()
                    && c.paper_height_bits == paper_height_bits
            });

            if is_valid {
                let cached = self.writing_cache.as_ref().map(|c| {
                    (
                        c.numbers.clone(),
                        c.script_chars.clone(),
                        c.page_groups.clone(),
                        c.tags_by_paragraph.clone(),
                        c.paragraph_indices.clone(),
                    )
                });
                if let Some(tup) = cached {
                    tup
                } else {
                    (
                        std::sync::Arc::new(std::collections::BTreeMap::new()),
                        std::sync::Arc::new(std::collections::HashSet::new()),
                        std::sync::Arc::new(Vec::new()),
                        std::sync::Arc::new(std::collections::HashMap::new()),
                        std::sync::Arc::new(std::collections::HashMap::new()),
                    )
                }
            } else {
                let numbers = std::sync::Arc::new(self.session.document.scene_numbers());
                let script_chars =
                    std::sync::Arc::new(self.session.document.character_names_lowercase());
                let mut tags_by_paragraph = std::collections::HashMap::<Id, Vec<String>>::new();
                for tag in &self.session.document.tags {
                    tags_by_paragraph
                        .entry(tag.paragraph)
                        .or_default()
                        .push(tag.item.clone());
                }
                let tags_by_paragraph = std::sync::Arc::new(tags_by_paragraph);

                let mut paragraph_pages = std::collections::BTreeMap::new();
                let mut paragraph_rows = std::collections::BTreeMap::<Id, usize>::new();
                for page in &self.session.layout.pages {
                    let mut previous_row: Option<(Id, f32)> = None;
                    for line in &page.lines {
                        paragraph_pages.entry(line.paragraph).or_insert(page.number);
                        if !line.generated
                            && previous_row.is_none_or(|(id, y)| {
                                id != line.paragraph || (y - line.y).abs() > 4.0
                            })
                        {
                            *paragraph_rows.entry(line.paragraph).or_default() += 1;
                            previous_row = Some((line.paragraph, line.y));
                        }
                    }
                }

                let page_count = self.session.layout.pages.len().max(1);
                let mut page_groups = vec![Vec::new(); page_count];
                let mut paragraph_indices = std::collections::HashMap::with_capacity(
                    self.session.document.paragraphs.len(),
                );
                let mut current_page = 1;

                let mut omitted_scene = false;
                for (index, p) in self.session.document.paragraphs.iter().enumerate() {
                    paragraph_indices.insert(p.id, index);
                    if p.kind == Element::SceneHeading {
                        omitted_scene = p.omitted;
                    }
                    if omitted_scene && p.kind != Element::SceneHeading {
                        continue;
                    }
                    if let Some(pg) = paragraph_pages.get(&p.id) {
                        current_page = (*pg).clamp(1, page_count);
                    }
                    let target_idx = (current_page.max(1) - 1).min(page_count - 1);
                    page_groups[target_idx].push(index);
                }

                // Retain measured heights for unchanged pages, including paragraphs spanning sheets.
                // Layout row counts provide an initial estimate without creating hidden TextEdits.
                let mut height_estimates = Vec::with_capacity(page_count);
                for group in &page_groups {
                    let mut hash = std::collections::hash_map::DefaultHasher::new();
                    document_display_family(&self.session.document).hash(&mut hash);
                    document_display_weights(&self.session.document).hash(&mut hash);
                    let margins = metrics.top_margin + metrics.bottom_margin;
                    let mut height = 0.0;
                    for value in [
                        metrics.top_margin,
                        metrics.bottom_margin,
                        metrics.leading_scale,
                    ] {
                        value.to_bits().hash(&mut hash);
                    }
                    let mut item = 0;
                    while item < group.len() {
                        let index = group[item];
                        let p = &self.session.document.paragraphs[index];
                        if matches!(
                            p.kind,
                            Element::Section | Element::Synopsis | Element::PageBreak
                        ) {
                            item += 1;
                            continue;
                        }
                        let format = self.session.document.element_format_ref(p);
                        p.id.hash(&mut hash);
                        p.text.hash(&mut hash);
                        p.omitted.hash(&mut hash);
                        p.dual.hash(&mut hash);
                        for value in [
                            format.font_size,
                            format.spacing,
                            format.space_before,
                            format.left,
                            format.right,
                        ] {
                            value.to_bits().hash(&mut hash);
                        }
                        // Style can affect line metrics, so keep it in the layout cache key.
                        let style = self.session.document.paragraph_style(p);
                        (style.bold, style.italic, format.uppercase).hash(&mut hash);
                        numbers.get(&p.id).hash(&mut hash);
                        self.session
                            .document
                            .scene_number_settings
                            .right
                            .to_bits()
                            .hash(&mut hash);
                        self.session
                            .document
                            .scene_number_settings
                            .show_right
                            .hash(&mut hash);
                        self.session.document.show_scene_numbers.hash(&mut hash);

                        // Check for dual dialogue pair
                        let mut is_dual_pair = false;
                        let mut left_end = item + 1;
                        let mut right_end = left_end;
                        if p.kind == Element::Character {
                            while left_end < group.len() {
                                let next_p = &self.session.document.paragraphs[group[left_end]];
                                if matches!(next_p.kind, Element::Dialogue | Element::Parenthetical)
                                {
                                    left_end += 1;
                                } else {
                                    break;
                                }
                            }
                            if left_end < group.len() {
                                let right_p = &self.session.document.paragraphs[group[left_end]];
                                if right_p.kind == Element::Character && right_p.dual {
                                    right_end = left_end + 1;
                                    while right_end < group.len() {
                                        let next_p =
                                            &self.session.document.paragraphs[group[right_end]];
                                        if matches!(
                                            next_p.kind,
                                            Element::Dialogue | Element::Parenthetical
                                        ) {
                                            right_end += 1;
                                        } else {
                                            break;
                                        }
                                    }
                                    is_dual_pair = true;
                                }
                            }
                        }

                        if is_dual_pair {
                            for &p_idx in &group[item + 1..right_end] {
                                let sub_p = &self.session.document.paragraphs[p_idx];
                                let sub_fmt = self.session.document.element_format_ref(sub_p);
                                sub_p.id.hash(&mut hash);
                                sub_p.text.hash(&mut hash);
                                sub_p.omitted.hash(&mut hash);
                                sub_p.dual.hash(&mut hash);
                                for value in [
                                    sub_fmt.font_size,
                                    sub_fmt.spacing,
                                    sub_fmt.space_before,
                                    sub_fmt.left,
                                    sub_fmt.right,
                                ] {
                                    value.to_bits().hash(&mut hash);
                                }
                                let sub_style = self.session.document.paragraph_style(sub_p);
                                (sub_style.bold, sub_style.italic, sub_fmt.uppercase)
                                    .hash(&mut hash);
                                numbers.get(&sub_p.id).hash(&mut hash);
                            }

                            if item > 0 {
                                let effective_space_before =
                                    if self.session.document.kind
                                        == scrupulous_studio_doc::DocumentKind::Novel
                                        && format.name == "Poetry / Verse"
                                        && self.session.document.element_name(
                                            &self.session.document.paragraphs[item - 1],
                                        ) == "Poetry / Verse"
                                    {
                                        0.0
                                    } else {
                                        format.space_before
                                    };
                                height += effective_space_before * format.font_size;
                            }
                            let mut left_h = 0.0;
                            for (offset, sub_idx) in group[item..left_end].iter().enumerate() {
                                let sub_p = &self.session.document.paragraphs[*sub_idx];
                                let sub_fmt = self.session.document.element_format_ref(sub_p);
                                if offset > 0 {
                                    left_h += sub_fmt.space_before * sub_fmt.font_size;
                                }
                                left_h += paragraph_rows.get(&sub_p.id).copied().unwrap_or(1).max(1)
                                    as f32
                                    * sub_fmt.font_size
                                    * sub_fmt.spacing;
                            }
                            let mut right_h = 0.0;
                            for (offset, sub_idx) in group[left_end..right_end].iter().enumerate() {
                                let sub_p = &self.session.document.paragraphs[*sub_idx];
                                let sub_fmt = self.session.document.element_format_ref(sub_p);
                                if offset > 0 {
                                    right_h += sub_fmt.space_before * sub_fmt.font_size;
                                }
                                right_h +=
                                    paragraph_rows.get(&sub_p.id).copied().unwrap_or(1).max(1)
                                        as f32
                                        * sub_fmt.font_size
                                        * sub_fmt.spacing;
                            }
                            height += left_h.max(right_h);
                            item = right_end;
                        } else {
                            if item > 0 {
                                let effective_space_before =
                                    if self.session.document.kind
                                        == scrupulous_studio_doc::DocumentKind::Novel
                                        && format.name == "Poetry / Verse"
                                        && self.session.document.element_name(
                                            &self.session.document.paragraphs[item - 1],
                                        ) == "Poetry / Verse"
                                    {
                                        0.0
                                    } else {
                                        format.space_before
                                    };
                                height += effective_space_before * format.font_size;
                            }
                            height += paragraph_rows.get(&p.id).copied().unwrap_or(1).max(1) as f32
                                * format.font_size
                                * format.spacing;
                            item += 1;
                        }
                    }
                    height_estimates
                        .push((hash.finish(), margins + height * metrics.leading_scale));
                }

                let page_groups = std::sync::Arc::new(page_groups);
                let paragraph_indices = std::sync::Arc::new(paragraph_indices);
                self.writing_cache = Some(crate::WritingCache {
                    document_id: self.active_document,
                    generation: self.session.generation,
                    para_count: self.session.document.paragraphs.len(),
                    scale_bits: 0,
                    ppp_bits: 0,
                    paper_height_bits,
                    paged,
                    numbers: numbers.clone(),
                    script_chars: script_chars.clone(),
                    page_groups: page_groups.clone(),
                    paragraph_indices: paragraph_indices.clone(),
                    tags_by_paragraph: tags_by_paragraph.clone(),
                    height_estimates: std::sync::Arc::new(height_estimates),
                });
                (
                    numbers,
                    script_chars,
                    page_groups,
                    tags_by_paragraph,
                    paragraph_indices,
                )
            }
        };
        let selection = self
            .multi_selection
            .and_then(|selection| selection.ordered_with_indices(&paragraph_indices));

        // Scaling changes estimates, not document analysis or paragraph-to-page groups.
        if let Some(cache) = &mut self.writing_cache
            && (cache.scale_bits != scale_bits
                || cache.ppp_bits != ppp_bits
                || cache.paper_height_bits != paper_height_bits
                || cache.paged != paged)
        {
            self.writing_heights
                .resize(cache.height_estimates.len(), (0, 0.0));
            for (page, &(content_key, height)) in cache.height_estimates.iter().enumerate() {
                let mut hash = std::collections::hash_map::DefaultHasher::new();
                content_key.hash(&mut hash);
                scale_bits.hash(&mut hash);
                ppp_bits.hash(&mut hash);
                paper_height_bits.hash(&mut hash);
                paged.hash(&mut hash);
                let key = hash.finish();
                if self.writing_heights[page].0 != key {
                    self.writing_heights[page] = (
                        key,
                        height.max(paper_height) * scale + if paged { 1.4 } else { 0.0 },
                    );
                }
            }
            cache.scale_bits = scale_bits;
            cache.ppp_bits = ppp_bits;
            cache.paper_height_bits = paper_height_bits;
            cache.paged = paged;
        }

        self.proof_cache.configure(
            self.proof_options,
            self.check_spelling,
            self.check_grammar,
            &self.session.document.writer_preferences,
            &script_chars,
        );

        if self.all_selected && ui.is_enabled() {
            let mut typed = None;
            ui.input_mut(|i| {
                i.events.retain(|e| {
                    if let egui::Event::Text(s) = e
                        && typed.is_none()
                        && !s.is_empty()
                    {
                        typed = Some(s.clone());
                        return false;
                    }
                    true
                });
            });
            if let Some(s) = typed {
                self.clear_document();
                if let Some(first) = self.session.document.paragraphs.first() {
                    let first_id = first.id;
                    self.command(Command::SetText {
                        id: first_id,
                        text: s.clone(),
                    });
                    let text_id = egui::Id::unique(("paragraph", first_id));
                    if let Some(mut state) = egui::text_edit::TextEditState::load(ui.ctx(), text_id)
                    {
                        state
                            .cursor
                            .set_char_range(Some(egui::text::CCursorRange::one(
                                egui::text::CCursor::new(s.chars().count()),
                            )));
                        state.store(ui.ctx(), text_id);
                    }
                    ui.ctx().memory_mut(|m| m.request_focus(text_id));
                }
                self.all_selected = false;
                self.active_selection = None;
                ui.ctx().request_repaint();
                return;
            }
        }

        set_document_scroll_style(ui);
        let mut visible_paras = Vec::new();
        egui::ScrollArea::both()
            .id_salt("writing-scroll")
            .auto_shrink([false, false])
            .show_viewport(ui, |ui, scroll_viewport| {
                ui.set_min_width(width + 20.0);
                ui.style_mut().spacing.item_spacing = Vec2::ZERO;
                ui.visuals_mut().text_cursor.stroke = Stroke::new(1.5, foreground);
                ui.add_space(typewriter_top_padding);
                ui.add_space(if paged { 10.0 } else { 0.0 });

                for (page_idx, group) in page_groups.iter().enumerate() {
                    let page_num = page_idx + 1;
                    let page_end = group.iter().rev().find_map(|index| {
                        self.session
                            .document
                            .paragraphs
                            .get(*index)
                            .map(|paragraph| paragraph.id)
                    });
                    let page_revision = self
                        .session
                        .layout
                        .pages
                        .get(page_idx)
                        .and_then(|p| p.revision);

                    if page_idx > 0 {
                        if paged {
                            ui.add_space(12.0);
                        } else {
                            ui.horizontal(|ui| {
                                ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
                                let (separator, _) =
                                    ui.allocate_exact_size(Vec2::new(width, 1.0), Sense::hover());
                                ui.painter().line_segment(
                                    [separator.left_center(), separator.right_center()],
                                    Stroke::new(1.0, palette.paper_muted.gamma_multiply(0.6)),
                                );
                                self.control_rects
                                    .insert(format!("Writing break {page_num}"), separator);
                            });
                        }
                    }

                    let top = ui.next_widget_position().y;
                    let height = self.writing_heights[page_idx].1;
                    let visible = top <= ui.clip_rect().bottom() + 100.0
                        && top + height >= ui.clip_rect().top() - 100.0;
                    let targeted = group.iter().any(|i| {
                        let id = self.session.document.paragraphs[*i].id;
                        self.scroll_to == Some(id)
                            || ui
                                .ctx()
                                .memory(|m| m.has_focus(egui::Id::unique(("paragraph", id))))
                            || self
                                .active_selection
                                .is_some_and(|(selected, _, _)| selected == id)
                    });
                    if !visible && !targeted {
                        // Reserve the complete sheet, but do no text layout, proofing or editing.
                        let left = ui.next_widget_position().x
                            + ((ui.available_width() - width) / 2.0).max(0.0);
                        self.control_rects.insert(
                            format!("Writing page {page_num}"),
                            Rect::from_min_size(egui::pos2(left, top), Vec2::new(width, height)),
                        );
                        ui.add_space(height);
                        continue;
                    }
                    #[derive(Clone, Copy)]
                    struct ParaMeta {
                        index: usize,
                        kind: Element,
                        dual: bool,
                    }
                    let page_paras: Vec<ParaMeta> = group
                        .iter()
                        .filter_map(|&i| {
                            self.session.document.paragraphs.get(i).map(|p| ParaMeta {
                                index: i,
                                kind: p.kind,
                                dual: p.dual,
                            })
                        })
                        .collect();
                    ui.horizontal(|ui| {
                        ui.add_space(((ui.available_width() - width) / 2.0).max(0.0));
                        let paper = Frame::NONE
                            .fill(background)
                            .stroke(if paged {
                                Stroke::new(0.7, palette.line)
                            } else {
                                Stroke::NONE
                            })
                            .show(ui, |ui| {
                                ui.vertical(|ui| {
                                    ui.visuals_mut().text_cursor.stroke =
                                        if self.all_selected || self.multi_selection.is_some() {
                                            Stroke::NONE
                                        } else {
                                            Stroke::new(1.5, foreground)
                                        };
                                    ui.visuals_mut().selection.bg_fill =
                                        if self.all_selected || self.multi_selection.is_some() {
                                            Color32::TRANSPARENT
                                        } else {
                                            palette.paper_selection()
                                        };
                                    ui.visuals_mut().selection.stroke = Stroke::new(
                                        1.0,
                                        if palette.has_dark_paper() {
                                            Color32::from_rgb(169, 193, 225)
                                        } else {
                                            Color32::from_rgb(60, 120, 215)
                                        },
                                    );
                                    ui.set_width(width);
                                    ui.set_min_height(
                                        (paper_height - metrics.bottom_margin) * scale,
                                    );
                                    ui.style_mut().spacing.item_spacing = Vec2::ZERO;
                                    ui.add_space(metrics.top_margin * scale);
                                    if self.session.document.kind.is_novel()
                                        && group.first().is_some_and(|&index| {
                                            self.session.document.element_name(
                                                &self.session.document.paragraphs[index],
                                            ) == "Chapter Title"
                                        })
                                    {
                                        ui.add_space(
                                            (paper_height * 0.255 - metrics.top_margin).max(0.0)
                                                * scale,
                                        );
                                    }
                                    let col_w =
                                        ((paper_width - 180.0 - 18.0) / 2.0 * scale).max(50.0);
                                    let gutter_w = 18.0 * scale;
                                    let paper_left = ui.cursor().left();

                                    let mut p_idx = 0;
                                    while p_idx < page_paras.len() {
                                        let p_meta = page_paras[p_idx];

                                        // Check for dual dialogue pair
                                        let mut is_dual_pair = false;
                                        let mut left_end = p_idx + 1;
                                        let mut right_end = left_end;
                                        if p_meta.kind == Element::Character {
                                            while left_end < page_paras.len()
                                                && matches!(
                                                    page_paras[left_end].kind,
                                                    Element::Dialogue | Element::Parenthetical
                                                )
                                            {
                                                left_end += 1;
                                            }
                                            if left_end < page_paras.len() {
                                                let right_meta = page_paras[left_end];
                                                if right_meta.kind == Element::Character
                                                    && right_meta.dual
                                                {
                                                    right_end = left_end + 1;
                                                    while right_end < page_paras.len()
                                                        && matches!(
                                                            page_paras[right_end].kind,
                                                            Element::Dialogue
                                                                | Element::Parenthetical
                                                        )
                                                    {
                                                        right_end += 1;
                                                    }
                                                    is_dual_pair = true;
                                                }
                                            }
                                        }

                                        if is_dual_pair {
                                            if p_idx > 0 {
                                                ui.add_space(
                                                    FONT_SIZE * metrics.leading_scale * scale,
                                                );
                                            }
                                            ui.horizontal_top(|ui| {
                                                ui.spacing_mut().item_spacing = Vec2::ZERO;
                                                ui.add_space(108.0 * scale);

                                                // Left column
                                                ui.allocate_ui_with_layout(
                                                    Vec2::new(col_w, 0.0),
                                                    egui::Layout::top_down(egui::Align::Min),
                                                    |ui| {
                                                        ui.set_width(col_w);
                                                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                                                        for left_meta in
                                                            &page_paras[p_idx..left_end]
                                                        {
                                                            let left_p =
                                                                self.session.document.paragraphs
                                                                    [left_meta.index]
                                                                    .clone();
                                                            let fmt = self
                                                                .session
                                                                .document
                                                                .element_format(&left_p);
                                                            let indent = match left_p.kind {
                                                                Element::Character => 42.0,
                                                                Element::Parenthetical => 24.0,
                                                                _ => 0.0,
                                                            } * scale;
                                                            let available =
                                                                (col_w - indent).max(18.0);

                                                            self.render_paragraph_editor(
                                                                ui,
                                                                &left_p,
                                                                &fmt,
                                                                indent,
                                                                available,
                                                                0.0,
                                                                paper_left,
                                                                scale,
                                                                foreground,
                                                                background,
                                                                palette,
                                                                page_revision,
                                                                scroll_viewport.min.y,
                                                                left_meta.index,
                                                                selection,
                                                                &numbers,
                                                                &script_chars,
                                                                &tags_by_paragraph,
                                                                free_form,
                                                                &mut visible_paras,
                                                                &mut queued,
                                                            );
                                                        }
                                                    },
                                                );

                                                // Gutter
                                                ui.add_space(gutter_w);

                                                // Right column
                                                ui.allocate_ui_with_layout(
                                                    Vec2::new(col_w, 0.0),
                                                    egui::Layout::top_down(egui::Align::Min),
                                                    |ui| {
                                                        ui.set_width(col_w);
                                                        ui.spacing_mut().item_spacing = Vec2::ZERO;
                                                        for right_meta in
                                                            &page_paras[left_end..right_end]
                                                        {
                                                            let right_p =
                                                                self.session.document.paragraphs
                                                                    [right_meta.index]
                                                                    .clone();
                                                            let fmt = self
                                                                .session
                                                                .document
                                                                .element_format(&right_p);
                                                            let indent = match right_p.kind {
                                                                Element::Character => 42.0,
                                                                Element::Parenthetical => 24.0,
                                                                _ => 0.0,
                                                            } * scale;
                                                            let available =
                                                                (col_w - indent).max(18.0);

                                                            self.render_paragraph_editor(
                                                                ui,
                                                                &right_p,
                                                                &fmt,
                                                                indent,
                                                                available,
                                                                0.0,
                                                                paper_left,
                                                                scale,
                                                                foreground,
                                                                background,
                                                                palette,
                                                                page_revision,
                                                                scroll_viewport.min.y,
                                                                right_meta.index,
                                                                selection,
                                                                &numbers,
                                                                &script_chars,
                                                                &tags_by_paragraph,
                                                                free_form,
                                                                &mut visible_paras,
                                                                &mut queued,
                                                            );
                                                        }
                                                    },
                                                );
                                            });
                                            p_idx = right_end;
                                        } else {
                                            let p = self.session.document.paragraphs[p_meta.index]
                                                .clone();
                                            let format = self.session.document.element_format(&p);
                                            let follows_chapter =
                                                self.session.document.kind.is_novel()
                                                    && format.name == "First Paragraph"
                                                    && p_meta.index > 0
                                                    && matches!(
                                                        self.session.document.element_name(
                                                            &self.session.document.paragraphs
                                                                [p_meta.index - 1]
                                                        ),
                                                        "Chapter Title" | "Chapter Subtitle"
                                                    );
                                            let effective_space_before = if follows_chapter {
                                                2.5
                                            } else if self.session.document.kind
                                                == scrupulous_studio_doc::DocumentKind::Novel
                                                && format.name == "Poetry / Verse"
                                                && p_meta.index > 0
                                                && self.session.document.element_name(
                                                    &self.session.document.paragraphs
                                                        [p_meta.index - 1],
                                                ) == "Poetry / Verse"
                                            {
                                                0.0
                                            } else {
                                                format.space_before
                                            };
                                            let space_before = if p_idx > 0 {
                                                effective_space_before
                                                    * format.font_size
                                                    * metrics.leading_scale
                                                    * scale
                                            } else {
                                                0.0
                                            };
                                            let editor_left = format.left
                                                + if format.alignment
                                                    == scrupulous_studio_doc::TitleAlignment::Left
                                                {
                                                    format.first_line_indent.min(0.0)
                                                } else {
                                                    0.0
                                                };
                                            let indent = editor_left * 72.0 * scale;
                                            let right =
                                                (format.right * 72.0).min(paper_width - 18.0);
                                            let available =
                                                ((right - editor_left * 72.0) * scale).max(18.0);
                                            self.render_paragraph_editor(
                                                ui,
                                                &p,
                                                &format,
                                                indent,
                                                available,
                                                space_before,
                                                paper_left,
                                                scale,
                                                foreground,
                                                background,
                                                palette,
                                                page_revision,
                                                scroll_viewport.min.y,
                                                p_meta.index,
                                                selection,
                                                &numbers,
                                                &script_chars,
                                                &tags_by_paragraph,
                                                free_form,
                                                &mut visible_paras,
                                                &mut queued,
                                            );
                                            p_idx += 1;
                                        }
                                    }
                                    ui.add_space(metrics.bottom_margin * scale);
                                })
                            });
                        let pr = paper.response.rect;
                        let headers = &self.session.document.header_footer;
                        if headers.show_header && (page_num > 1 || headers.header_first_page) {
                            if self.session.document.kind.is_novel()
                                && let Some(page) = self.session.layout.pages.get(page_idx)
                            {
                                paint_novel_header(
                                    ui.painter(),
                                    pr.min,
                                    scale,
                                    &self.session.document,
                                    page,
                                    foreground,
                                );
                            } else {
                                let page_label = self
                                    .session
                                    .layout
                                    .pages
                                    .get(page_idx)
                                    .map_or_else(|| page_num.to_string(), |p| p.label.clone());
                                ui.painter().text(
                                    pr.min + Vec2::new(width - 90.0 * scale, 36.0 * scale),
                                    Align2::RIGHT_TOP,
                                    format!("{page_label}."),
                                    document_display_font(
                                        &self.session.document,
                                        FONT_SIZE * scale,
                                        &scrupulous_studio_doc::TextStyle::default(),
                                    ),
                                    foreground,
                                );
                            }
                        }
                        if paged
                            && self.session.document.revision_settings.show_page_colors
                            && let Some(revision) = page_revision.and_then(|id| {
                                self.session.document.revisions.iter().find(|r| r.id == id)
                            })
                        {
                            let tint = color(revision.color);
                            ui.painter().rect_filled(
                                Rect::from_min_size(pr.min, Vec2::new(9.0 * scale, pr.height())),
                                0,
                                tint,
                            );
                            ui.painter().rect_filled(
                                Rect::from_min_size(
                                    egui::pos2(pr.right() - 9.0 * scale, pr.top()),
                                    Vec2::new(9.0 * scale, pr.height()),
                                ),
                                0,
                                tint,
                            );
                        }
                        if let Some(revision) = page_revision.and_then(|id| {
                            self.session.document.revisions.iter().find(|r| r.id == id)
                        }) {
                            ui.painter().text(
                                pr.min + Vec2::new(54.0 * scale, 36.0 * scale),
                                Align2::LEFT_TOP,
                                revision.label(),
                                document_display_font(
                                    &self.session.document,
                                    FONT_SIZE * scale,
                                    &Default::default(),
                                ),
                                foreground,
                            );
                        }
                        self.control_rects
                            .insert(format!("Writing page {page_num}"), pr);
                        self.writing_heights[page_idx].1 = pr.height();
                        // The content UI is registered behind its editors. The frame response
                        // is allocated afterward and would intercept clicks on their text.
                        let page_response = paper.inner.response.interact(Sense::click());
                        if page_response.clicked() {
                            let moved = ui.input(|i| {
                                i.pointer
                                    .press_origin()
                                    .zip(i.pointer.interact_pos())
                                    .is_some_and(|(o, c)| o.distance(c) > 4.0)
                            });
                            if !self.is_dragging_multi && !moved {
                                if self.all_selected {
                                    self.all_selected = false;
                                    self.active_selection = None;
                                }
                                self.multi_selection = None;
                                if self.session.document.word_count() == 0 || page_paras.is_empty()
                                {
                                    ui.ctx().memory_mut(|m| {
                                        m.request_focus(egui::Id::unique((
                                            "paragraph",
                                            self.session.selected,
                                        )))
                                    });
                                }
                            }
                        }
                        egui::Popup::context_menu(&page_response)
                            .frame(document_context_menu_frame(ui, palette))
                            .show(|ui| self.page_context_menu(ui, page_num, page_end));
                    });
                }

                let interacting_with_completion = self.completion_rect.is_some_and(|r| {
                    ui.input(|i| i.pointer.interact_pos())
                        .is_some_and(|p| r.contains(p))
                });
                if let Some(selection) = storage_bin_press {
                    self.capture_storage_bin_press(ui, &visible_paras, selection);
                }
                let dragging_storage_bin = self.storage_bin_script_drop(ui, &visible_paras);
                if !dragging_storage_bin
                    && !visible_paras.is_empty()
                    && !interacting_with_completion
                {
                    let primary_down = ui.input(|i| i.pointer.primary_down());
                    let is_decidedly_dragging = ui.input(|i| i.pointer.is_decidedly_dragging());
                    let press_origin = ui.input(|i| i.pointer.press_origin());
                    let interact_pos = ui.input(|i| i.pointer.interact_pos());
                    let shift = ui.input(|i| i.modifiers.shift);
                    let clicked =
                        ui.input(|i| i.pointer.button_clicked(egui::PointerButton::Primary));
                    let primary_released = ui.input(|i| i.pointer.primary_released());

                    let drag_dist = press_origin
                        .zip(interact_pos)
                        .map_or(0.0, |(o, c)| o.distance(c));
                    let is_dragging = is_decidedly_dragging || drag_dist > 4.0;

                    if is_dragging && primary_down {
                        self.completion_active = None;
                        self.completion_rect = None;
                        if let (Some(origin), Some(current)) = (press_origin, interact_pos)
                            && let (Some((orig_id, orig_char)), Some((curr_id, curr_char))) = (
                                find_para_at_pos(origin, &visible_paras),
                                find_para_at_pos(current, &visible_paras),
                            )
                        {
                            if orig_id != curr_id {
                                self.is_dragging_multi = true;
                                self.multi_selection = Some(MultiSelection {
                                    anchor_id: orig_id,
                                    anchor_char: orig_char,
                                    head_id: curr_id,
                                    head_char: curr_char,
                                });
                                self.active_selection = None;
                                self.all_selected = false;
                                self.session.select(curr_id);
                                ui.ctx().request_repaint();
                            } else if self.multi_selection.is_some() {
                                self.multi_selection = None;
                                ui.ctx().request_repaint();
                            }
                        }
                    }

                    if primary_released {
                        self.is_dragging_multi = false;
                    }

                    if clicked
                        && shift
                        && let Some(pos) = interact_pos
                        && let Some((clicked_id, clicked_char)) =
                            find_para_at_pos(pos, &visible_paras)
                    {
                        if let Some(ms) = &self.multi_selection {
                            self.multi_selection = Some(MultiSelection {
                                anchor_id: ms.anchor_id,
                                anchor_char: ms.anchor_char,
                                head_id: clicked_id,
                                head_char: clicked_char,
                            });
                            self.active_selection = None;
                            self.all_selected = false;
                            self.session.select(clicked_id);
                            ui.ctx().request_repaint();
                        } else {
                            let anchor_id = self.session.selected;
                            let anchor_char = egui::text_edit::TextEditState::load(
                                ui.ctx(),
                                egui::Id::unique(("paragraph", anchor_id)),
                            )
                            .and_then(|s| s.cursor.char_range())
                            .map(|r| r.primary.index.0)
                            .unwrap_or(0);
                            if anchor_id != clicked_id {
                                self.multi_selection = Some(MultiSelection {
                                    anchor_id,
                                    anchor_char,
                                    head_id: clicked_id,
                                    head_char: clicked_char,
                                });
                                self.active_selection = None;
                                self.all_selected = false;
                                self.session.select(clicked_id);
                                ui.ctx().request_repaint();
                            }
                        }
                    }
                }
                ui.add_space(40.0 * scale + typewriter_bottom_padding);
            });
        if let Some(c) = queued {
            self.command(c);
            self.select(self.session.selected);
            let editor_id = egui::Id::unique(("paragraph", self.session.selected));
            ui.ctx().memory_mut(|memory| {
                memory.request_focus(editor_id);
                memory.move_focus(egui::FocusDirection::None);
            });
        }
    }

    fn alternate_dialogue_controls(
        &mut self,
        ctx: &egui::Context,
        paragraph: &scrupulous_studio_doc::Paragraph,
        rect: Rect,
        paragraph_hovered: bool,
        queued: &mut Option<Command>,
    ) {
        let nav_id = egui::Id::unique(("alternate-dialogue-nav", paragraph.id));
        let actions_id = egui::Id::unique(("alternate-dialogue-actions", paragraph.id));
        let pointer_pos = ctx.input(|input| input.pointer.hover_pos());
        let pointer_over_controls = pointer_pos.is_some_and(|position| {
            ctx.memory(|memory| {
                [nav_id, actions_id].into_iter().any(|id| {
                    memory
                        .area_rect(id)
                        .is_some_and(|controls| controls.contains(position))
                })
            })
        });
        if !paragraph_hovered && !pointer_over_controls {
            return;
        }

        let alternatives = paragraph.alternate_dialogue.clone();
        let selected = alternatives.as_ref().map_or(0, |alts| alts.selected);
        let count = alternatives.as_ref().map_or(1, |alts| alts.variants.len());
        let mut target = None;
        let mut action = None;
        let mut cursor = paragraph.text.chars().count();
        let mut nav_rects = Vec::new();
        let mut action_rects = Vec::new();

        if let Some(alts) = &alternatives {
            let nav_pos = if paragraph.dual {
                rect.left_top() + egui::vec2(0.0, -22.0)
            } else {
                rect.left_top() + egui::vec2(-92.0, 0.0)
            };
            egui::Area::new(nav_id)
                .order(egui::Order::Foreground)
                .fixed_pos(nav_pos)
                .constrain(true)
                .show(ctx, |ui| {
                    ui.horizontal(|ui| {
                        let previous = ui.add_enabled(
                            selected > 0,
                            egui::Button::new("‹")
                                .small()
                                .min_size(egui::vec2(22.0, 20.0)),
                        );
                        nav_rects.push(("previous", previous.rect));
                        if previous.clicked() {
                            target = Some(selected - 1);
                        }

                        ui.menu_button(format!("{} / {}", selected + 1, count), |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(260.0)
                                .show(ui, |ui| {
                                    for (index, variant) in alts.variants.iter().enumerate() {
                                        let snippet: String = variant
                                            .text
                                            .lines()
                                            .next()
                                            .unwrap_or("(empty alternate)")
                                            .chars()
                                            .take(42)
                                            .collect();
                                        let label = format!("{}: {}", index + 1, snippet);
                                        if ui.selectable_label(index == selected, label).clicked() {
                                            target = Some(index);
                                            ui.close();
                                        }
                                    }
                                });
                        });

                        let next = ui.add_enabled(
                            selected + 1 < count,
                            egui::Button::new("›")
                                .small()
                                .min_size(egui::vec2(22.0, 20.0)),
                        );
                        nav_rects.push(("next", next.rect));
                        if next.clicked() {
                            target = Some(selected + 1);
                        }
                    });
                });
        }

        let action_pos = if paragraph.dual {
            rect.right_top() + egui::vec2(-48.0, -22.0)
        } else {
            rect.right_top() + egui::vec2(4.0, 0.0)
        };
        egui::Area::new(actions_id)
            .order(egui::Order::Foreground)
            .fixed_pos(action_pos)
            .constrain(true)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let add = ui.button("+").on_hover_text("Add alternate dialogue");
                    action_rects.push(("add", add.rect));
                    if add.clicked() {
                        action = Some(Command::AddAlternateDialogue { id: paragraph.id });
                        cursor = 0;
                    }
                    if alternatives.is_some() {
                        let delete = ui
                            .button("−")
                            .on_hover_text("Delete this alternate dialogue");
                        action_rects.push(("delete", delete.rect));
                        if delete.clicked() {
                            let next_index = if count == 2 {
                                1 - selected
                            } else {
                                selected.min(count - 2)
                            };
                            cursor = alternatives
                                .as_ref()
                                .and_then(|alts| alts.variants.get(next_index))
                                .map_or(0, |variant| variant.text.chars().count());
                            action = Some(Command::DeleteAlternateDialogue { id: paragraph.id });
                        }
                    }
                });
            });

        if let Some(index) = target {
            cursor = alternatives
                .as_ref()
                .and_then(|alts| alts.variants.get(index))
                .map_or(0, |variant| variant.text.chars().count());
            action = Some(Command::SelectAlternateDialogue {
                id: paragraph.id,
                index,
            });
        }
        for (name, rect) in nav_rects {
            self.control_rects
                .insert(format!("Alt {name} {}", paragraph.id), rect);
        }
        for (name, rect) in action_rects {
            self.control_rects
                .insert(format!("Alt {name} {}", paragraph.id), rect);
        }
        if let Some(command) = action {
            self.pending_cursor = Some((paragraph.id, cursor));
            *queued = Some(command);
        }
    }

    pub(crate) fn pages(&mut self, ui: &mut egui::Ui) {
        let page_count = self.session.layout.pages.len();
        let palette = self.palette();
        let mut paragraph_ends = std::collections::BTreeMap::new();
        let mut source_paragraphs = std::collections::BTreeMap::new();
        if self.show_invisibles {
            for (page, sheet) in self.session.layout.pages.iter().enumerate() {
                for (index, line) in sheet.lines.iter().enumerate().filter(|(_, l)| !l.generated) {
                    paragraph_ends.insert(line.paragraph, (page, index));
                }
            }
        }
        if self.show_invisibles || palette.details.scene.is_some() {
            source_paragraphs.extend(
                self.session
                    .document
                    .paragraphs
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| !p.omitted)
                    .map(|(index, p)| (p.id, index)),
            );
        }
        let (page_width, page_height) = self.session.document.paper.size();
        let foreground = palette.paper_ink;
        let heading_ink = palette.heading_ink();
        let background = palette.paper;
        ui.painter()
            .rect_filled(ui.available_rect_before_wrap(), 0, palette.canvas);
        let scale = self.script_scale(ui.available_width());
        self.margin_ruler(ui, scale, "page-scroll");
        set_document_scroll_style(ui);
        egui::ScrollArea::both()
            .id_salt("page-scroll")
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_min_width(self.session.document.paper.size().0 * scale + 20.0);
                ui.add_space(10.0);
                for page_idx in 0..page_count {
                    ui.horizontal(|ui| {
                        ui.add_space(((ui.available_width() - page_width * scale) / 2.0).max(0.0));
                        let (r, response) = ui.allocate_exact_size(
                            Vec2::new(page_width * scale, page_height * scale),
                            Sense::click(),
                        );
                        self.control_rects
                            .insert(format!("Preview page {}", page_idx + 1), r);
                        let target = self.scroll_to.is_some_and(|id| {
                            self.session.layout.pages[page_idx]
                                .lines
                                .iter()
                                .any(|l| l.paragraph == id)
                        });
                        if !ui.is_rect_visible(r) && !target {
                            return;
                        }
                        self.control_rects
                            .insert(format!("Preview content {}", page_idx + 1), r);
                        let mut clicked_paragraph = None;
                        let mut scroll_cleared = false;
                        let page = &self.session.layout.pages[page_idx];
                        let page_end = page
                            .lines
                            .iter()
                            .rev()
                            .find(|line| !line.generated)
                            .map(|line| line.paragraph);
                        let mut invisible_sources = std::collections::BTreeMap::new();
                        if self.show_invisibles {
                            for line in page.lines.iter().filter(|l| !l.generated) {
                                if let std::collections::btree_map::Entry::Vacant(entry) =
                                    invisible_sources.entry(line.paragraph)
                                    && let Some(index) = source_paragraphs.get(&line.paragraph)
                                    && let Some(p) = self.session.document.paragraphs.get(*index)
                                {
                                    entry.insert(crate::invisibles::PreviewSource {
                                        text: p.text.chars().collect(),
                                        uppercase: self
                                            .session
                                            .document
                                            .element_format_ref(p)
                                            .uppercase,
                                    });
                                }
                            }
                        }
                        let painter = ui.painter_at(r);
                        painter.rect_filled(r, 0, background);
                        if let Some(revision) = page.revision.and_then(|id| {
                            self.session.document.revisions.iter().find(|r| r.id == id)
                        }) {
                            if self.session.document.revision_settings.show_page_colors {
                                let tint = color(revision.color);
                                painter.rect_filled(
                                    Rect::from_min_size(r.min, Vec2::new(9.0 * scale, r.height())),
                                    0,
                                    tint,
                                );
                                painter.rect_filled(
                                    Rect::from_min_size(
                                        egui::pos2(r.right() - 9.0 * scale, r.top()),
                                        Vec2::new(9.0 * scale, r.height()),
                                    ),
                                    0,
                                    tint,
                                );
                            }
                            painter.text(
                                r.min + Vec2::new(54.0 * scale, 36.0 * scale),
                                Align2::LEFT_TOP,
                                revision.label(),
                                document_display_font(
                                    &self.session.document,
                                    FONT_SIZE * scale,
                                    &Default::default(),
                                ),
                                foreground,
                            );
                        }
                        painter.rect_stroke(
                            r,
                            0,
                            Stroke::new(0.7, palette.line),
                            egui::StrokeKind::Inside,
                        );
                        let headers = &self.session.document.header_footer;
                        if headers.show_header && (page.number > 1 || headers.header_first_page) {
                            if self.session.document.kind.is_novel() {
                                paint_novel_header(
                                    &painter,
                                    r.min,
                                    scale,
                                    &self.session.document,
                                    page,
                                    foreground,
                                );
                            } else {
                                painter.text(
                                    r.min + Vec2::new((page.width - 90.0) * scale, 36.0 * scale),
                                    Align2::RIGHT_TOP,
                                    format!("{}.", page.label),
                                    document_display_font(
                                        &self.session.document,
                                        FONT_SIZE * scale,
                                        &scrupulous_studio_doc::TextStyle::default(),
                                    ),
                                    foreground,
                                );
                            }
                        }
                        for (line_index, line) in page.lines.iter().enumerate() {
                            let foreground = if !line.generated
                                && palette.details.scene.is_some()
                                && source_paragraphs
                                    .get(&line.paragraph)
                                    .is_some_and(|&index| {
                                        self.session.document.paragraphs[index].kind
                                            == Element::SceneHeading
                                    }) {
                                heading_ink
                            } else {
                                foreground
                            };
                            let pos = r.min + Vec2::new(line.x * scale, line.y * scale);
                            let hit = Rect::from_min_size(
                                pos,
                                Vec2::new(
                                    (line.text.chars().count() as f32
                                        * character_width(&self.session.document, line.font_size)
                                        * scale)
                                        .max(15.0),
                                    line.font_size * scale,
                                ),
                            );
                            let mut run_x = pos.x;
                            if line.runs.is_empty() {
                                if line.style.highlight {
                                    painter.rect_filled(hit, 0.0, Color32::from_rgb(255, 232, 139));
                                }
                                painter.text(
                                    pos,
                                    Align2::LEFT_TOP,
                                    &line.text,
                                    document_display_font(
                                        &self.session.document,
                                        line.font_size * scale,
                                        &line.style,
                                    ),
                                    foreground,
                                );
                            } else {
                                for run in &line.runs {
                                    let revision = run.revision.and_then(|id| {
                                        self.session.document.revisions.iter().find(|r| r.id == id)
                                    });
                                    let mut style = run.style.unwrap_or(line.style);
                                    if let Some(revision) = revision {
                                        style.bold |= revision.style.bold;
                                        style.italic |= revision.style.italic;
                                        style.underline |= revision.style.underline;
                                        style.strikethrough |= revision.style.strikethrough;
                                    }
                                    let ink = revision
                                        .and_then(|r| r.text_color)
                                        .map_or(foreground, color);
                                    let font = document_display_font(
                                        &self.session.document,
                                        line.font_size * scale,
                                        &style,
                                    );
                                    let run_pos = egui::pos2(run_x, pos.y);
                                    if style.highlight {
                                        let width = painter
                                            .layout_no_wrap(run.text.clone(), font.clone(), ink)
                                            .size()
                                            .x;
                                        painter.rect_filled(
                                            Rect::from_min_size(
                                                run_pos,
                                                Vec2::new(width, line.font_size * scale),
                                            ),
                                            0.0,
                                            Color32::from_rgb(255, 232, 139),
                                        );
                                    }
                                    let run_rect = painter.text(
                                        run_pos,
                                        Align2::LEFT_TOP,
                                        &run.text,
                                        font,
                                        ink,
                                    );
                                    let length = if self.session.document.kind.is_novel() {
                                        run_rect.width()
                                    } else {
                                        run.text.chars().count() as f32
                                            * character_width(
                                                &self.session.document,
                                                line.font_size,
                                            )
                                            * scale
                                    };
                                    if style.underline {
                                        painter.line_segment(
                                            [
                                                egui::pos2(run_x, pos.y + 11.5 * scale),
                                                egui::pos2(run_x + length, pos.y + 11.5 * scale),
                                            ],
                                            Stroke::new(0.5, ink),
                                        );
                                    }
                                    if style.strikethrough {
                                        painter.line_segment(
                                            [
                                                egui::pos2(run_x, pos.y + 5.5 * scale),
                                                egui::pos2(run_x + length, pos.y + 5.5 * scale),
                                            ],
                                            Stroke::new(0.5, ink),
                                        );
                                    }
                                    run_x += length;
                                }
                            }
                            if !line.generated
                                && let Some(source) = invisible_sources.get(&line.paragraph)
                            {
                                crate::invisibles::paint_preview(
                                    &painter,
                                    line,
                                    source,
                                    paragraph_ends.get(&line.paragraph)
                                        == Some(&(page_idx, line_index)),
                                    pos,
                                    scale,
                                    palette.paper_muted,
                                    &self.session.document,
                                );
                            }
                            if line.style.underline && line.runs.is_empty() {
                                painter.line_segment(
                                    [
                                        pos + Vec2::new(
                                            0.0,
                                            11.5 * line.font_size / FONT_SIZE * scale,
                                        ),
                                        pos + Vec2::new(
                                            line.text.chars().count() as f32
                                                * character_width(
                                                    &self.session.document,
                                                    line.font_size,
                                                )
                                                * scale,
                                            11.5 * line.font_size / FONT_SIZE * scale,
                                        ),
                                    ],
                                    Stroke::new(0.5, foreground),
                                );
                            }
                            if line.style.strikethrough && line.runs.is_empty() {
                                painter.line_segment(
                                    [
                                        pos + Vec2::new(
                                            0.0,
                                            5.5 * line.font_size / FONT_SIZE * scale,
                                        ),
                                        pos + Vec2::new(
                                            line.text.chars().count() as f32
                                                * character_width(
                                                    &self.session.document,
                                                    line.font_size,
                                                )
                                                * scale,
                                            5.5 * line.font_size / FONT_SIZE * scale,
                                        ),
                                    ],
                                    Stroke::new(0.5, foreground),
                                );
                            }
                            if line.revision.is_some() {
                                painter.text(
                                    r.min
                                        + Vec2::new(
                                            self.session.document.revision_settings.mark_location
                                                * 72.0
                                                * scale,
                                            line.y * scale,
                                        ),
                                    Align2::LEFT_TOP,
                                    line.revision
                                        .and_then(|id| {
                                            self.session
                                                .document
                                                .revisions
                                                .iter()
                                                .find(|r| r.id == id)
                                        })
                                        .map_or("*", |r| r.mark.as_str()),
                                    document_display_font(
                                        &self.session.document,
                                        line.font_size * scale,
                                        &scrupulous_studio_doc::TextStyle::default(),
                                    ),
                                    foreground,
                                );
                            }
                            if response.clicked()
                                && response
                                    .interact_pointer_pos()
                                    .is_some_and(|p| hit.expand(4.0).contains(p))
                            {
                                clicked_paragraph = Some(line.paragraph);
                            }
                        }
                        if self
                            .scroll_to
                            .is_some_and(|id| page.lines.iter().any(|l| l.paragraph == id))
                        {
                            response.scroll_to_me(Some(egui::Align::Min));
                            scroll_cleared = true;
                        }
                        if let Some(id) = clicked_paragraph {
                            self.select(id);
                            self.show_script_view();
                        }
                        if scroll_cleared {
                            self.scroll_to = None;
                        }
                        egui::Popup::context_menu(&response)
                            .frame(document_context_menu_frame(ui, palette))
                            .show(|ui| self.page_context_menu(ui, page_idx + 1, page_end));
                    });
                    ui.add_space(12.0);
                }
            });
    }

    fn page_context_menu(&mut self, ui: &mut egui::Ui, page_number: usize, page_end: Option<Id>) {
        let palette = self.palette();
        style_document_context_menu(ui, palette);
        ui.label(RichText::new(format!("Page {page_number}")).strong());
        ui.separator();

        let writing_view = ui.button("Switch to Writing View");
        self.control_rects
            .insert("Page Menu Writing View".into(), writing_view.rect);
        if writing_view.clicked() {
            self.view = View::Writing;
            ui.close();
        }

        let page_break = ui.button("Insert Page Break After This Page");
        self.control_rects
            .insert("Page Menu Insert Page Break".into(), page_break.rect);
        if page_break.clicked() {
            if let Some(id) = page_end {
                self.select(id);
                self.active_selection = None;
                self.multi_selection = None;
                self.all_selected = false;
            }
            self.insert_page_break_after_selection();
            ui.close();
        }

        ui.separator();
        let ruler = ui.checkbox(&mut self.show_ruler, "Show Ruler");
        self.control_rects
            .insert("Page Menu Show Ruler".into(), ruler.rect);
        let invisibles = ui.checkbox(&mut self.show_invisibles, "Show Invisibles");
        self.control_rects
            .insert("Page Menu Show Invisibles".into(), invisibles.rect);

        ui.separator();
        let themes = ui.button("Themes…");
        self.control_rects
            .insert("Page Menu Themes".into(), themes.rect);
        if themes.clicked() {
            self.themes_open = true;
            ui.close();
        }
    }

    pub(crate) fn delete_context_selection(&mut self, ctx: &egui::Context) {
        if self.all_selected {
            self.clear_document();
            self.all_selected = false;
            self.active_selection = None;
            self.multi_selection = None;
            ctx.request_repaint();
            return;
        }
        if self.multi_selection.is_some() {
            self.delete_multi_selection();
            ctx.request_repaint();
            return;
        }
        let Some((paragraph_id, start, end)) = self.selected_char_range(ctx) else {
            return;
        };
        if start >= end {
            return;
        }
        let Some(paragraph) = self.session.document.paragraph(paragraph_id) else {
            return;
        };
        let chars: Vec<char> = paragraph.text.chars().collect();
        let start = start.min(chars.len());
        let end = end.min(chars.len());
        let text = chars
            .iter()
            .take(start)
            .chain(chars.iter().skip(end))
            .collect();
        self.command(Command::SetText {
            id: paragraph_id,
            text,
        });
        self.active_selection = None;
        self.session.select(paragraph_id);
        let text_id = egui::Id::unique(("paragraph", paragraph_id));
        if let Some(mut state) = egui::text_edit::TextEditState::load(ctx, text_id) {
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(
                    egui::text::CCursor::new(start),
                )));
            state.store(ctx, text_id);
        }
        ctx.memory_mut(|memory| memory.request_focus(text_id));
        ctx.request_repaint();
    }

    pub(crate) fn script_note_window(&mut self, ctx: &egui::Context) {
        let Some(paragraph_id) = self.script_note_target else {
            return;
        };
        let mut insert = false;
        let mut cancel = false;
        let mut open_emojis = false;
        let modal = egui::Modal::new(egui::Id::unique("script-note-editor")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.heading("Insert ScriptNote");
            ui.label("Add a private note to this screenplay paragraph.");
            let text = ui.add(
                TextEdit::multiline(&mut self.note_input)
                    .id(egui::Id::unique("script-note-input"))
                    .desired_width(400.0)
                    .desired_rows(6),
            );
            self.control_rects
                .insert("ScriptNote Text".into(), text.rect);
            ui.horizontal(|ui| {
                open_emojis = ui.button("Emojis…").clicked();
                let save = ui.add_enabled(
                    !self.note_input.trim().is_empty(),
                    egui::Button::new("Insert"),
                );
                self.control_rects
                    .insert("ScriptNote Insert".into(), save.rect);
                insert = save.clicked();
                let dismiss = ui.button("Cancel");
                self.control_rects
                    .insert("ScriptNote Cancel".into(), dismiss.rect);
                cancel = dismiss.clicked();
            });
        });
        if open_emojis {
            self.open_emoji_picker_for(egui::Id::unique("script-note-input"));
        }
        if cancel || modal.should_close() {
            self.script_note_target = None;
            self.note_input.clear();
        } else if insert {
            let text = std::mem::take(&mut self.note_input);
            self.command(Command::AddNote {
                paragraph: paragraph_id,
                text,
            });
            self.script_note_target = None;
            self.status = "ScriptNote inserted".into();
            ctx.request_repaint();
        }
    }
}

const PROOFREADING_PAUSE_SECONDS: f64 = 1.0;

pub(crate) fn proofreading_marks_visible(
    timer: scrupulous_studio_doc::ProofreadingTimer,
    last_edit: Option<f64>,
    now: f64,
    reviewing: bool,
) -> bool {
    if reviewing {
        return true;
    }
    match timer {
        scrupulous_studio_doc::ProofreadingTimer::Immediately => true,
        scrupulous_studio_doc::ProofreadingTimer::AfterPause => {
            last_edit.is_none_or(|last_edit| now - last_edit >= PROOFREADING_PAUSE_SECONDS)
        }
        scrupulous_studio_doc::ProofreadingTimer::ManualReview => false,
    }
}

pub(crate) fn is_word_char(c: char) -> bool {
    c.is_alphanumeric()
        || matches!(
            c,
            ')' | ']' | '}' | '"' | '\'' | '”' | '’' | '-' | '—' | '…'
        )
}

fn is_prefix_char(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '"' | '\'' | '“' | '‘' | '(' | '[' | '{' | '¿' | '¡' | '*' | '_' | '~'
        )
}

fn is_suffix_char(c: char) -> bool {
    matches!(
        c,
        '"' | '\'' | '”' | '’' | ')' | ']' | '}' | '*' | '_' | '~'
    )
}

pub(crate) const NOVEL_ELEMENT_CYCLE: &[&str] = &[
    "Chapter Title",
    "Chapter Subtitle",
    "Part Heading",
    "First Paragraph",
    "Body Text",
    "Poetry / Verse",
    "Flush Paragraph",
    "Scene Break",
    "Block Quote",
    "Epigraph",
    "Attribution",
    "Dedication",
    "The End",
    "Note",
];

pub(crate) const ACADEMIC_ELEMENT_CYCLE: &[&str] = &[
    "MLA Name",
    "MLA Instructor",
    "MLA Course",
    "MLA Date",
    "Paper Title",
    "First Paragraph",
    "Body Text",
    "Section Heading",
    "Block Quote",
    "Notes Heading",
    "Notes Entry",
    "Works Cited Heading",
    "Works Cited Entry",
];

#[cfg(test)]
pub(crate) fn apply_novel_typographics(input: &str, cursor: usize) -> (String, usize) {
    let (converted, cursor) = apply_punctuation_conversions(
        input,
        cursor,
        scrupulous_studio_doc::DocumentKind::Novel,
        true,
        true,
    );
    (apply_smart_quotes(&converted), cursor)
}

pub(crate) fn apply_punctuation_conversions(
    input: &str,
    cursor: usize,
    kind: scrupulous_studio_doc::DocumentKind,
    convert_dashes: bool,
    convert_ellipses: bool,
) -> (String, usize) {
    let mut out = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let cursor = cursor.min(chars.len());
    let mut new_cursor = cursor;
    let mut output_chars = 0;
    let mut i = 0;
    while i < chars.len() {
        let replacement = match kind {
            kind if kind.is_long_form()
                && convert_ellipses
                && chars[i..].starts_with(&['.', '.', '.']) =>
            {
                Some(("…", 3))
            }
            kind if kind.is_long_form()
                && convert_dashes
                && chars[i..].starts_with(&['-', '-']) =>
            {
                Some(("—", 2))
            }
            scrupulous_studio_doc::DocumentKind::Screenplay
                if convert_ellipses && chars[i] == '…' =>
            {
                Some(("...", 1))
            }
            scrupulous_studio_doc::DocumentKind::Screenplay
                if convert_dashes && chars[i] == '—' =>
            {
                Some(("--", 1))
            }
            _ => None,
        };
        if let Some((replacement, consumed)) = replacement {
            let replacement_len = replacement.chars().count();
            if cursor >= i + consumed {
                new_cursor = new_cursor + replacement_len - consumed;
            } else if cursor > i {
                new_cursor = output_chars + replacement_len;
            }
            out.push_str(replacement);
            output_chars += replacement_len;
            i += consumed;
        } else {
            out.push(chars[i]);
            output_chars += 1;
            i += 1;
        }
    }
    (out, new_cursor)
}

fn apply_smart_quotes(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    for (i, c) in chars.iter().copied().enumerate() {
        if c != '"' && c != '\'' {
            out.push(c);
            continue;
        }
        let previous = i.checked_sub(1).and_then(|idx| chars.get(idx)).copied();
        let is_open = match previous {
            None => true,
            Some(p) if c == '"' => {
                p.is_whitespace() || matches!(p, '(' | '[' | '{' | '—' | '–' | '‘' | '“')
            }
            Some(p) => p.is_whitespace() || matches!(p, '(' | '[' | '{' | '—' | '–' | '“'),
        };
        out.push(match (c, is_open) {
            ('"', true) => '“',
            ('"', false) => '”',
            ('\'', true) => '‘',
            ('\'', false) => '’',
            _ => c,
        });
    }
    out
}

pub(crate) fn apply_builtin_autocorrect(
    input: &str,
    cursor: usize,
    apostrophe_fixes_enabled: bool,
    common_typos_enabled: bool,
    personal_dictionary: &[String],
    allow_word_end: bool,
) -> (String, usize) {
    // Missing apostrophes in auxiliaries require an adjacent, compatible subject.
    // This is a small phrase whitelist, not a sentence parser: do not guess across
    // adverbs, punctuation, multiple spaces, or arbitrary names/noun phrases.
    // `wont` means a habit ("as is her wont"), so only subject phrases such as
    // `I wont`, `She wont`, and `They wont` opt into `won't`; standalone `wont`
    // stays intact. Agreement matters: `He dont` is not silently turned into
    // `He don't`, which could interfere with intentional dialect in dialogue.
    const SUBJECTS: &[&str] = &[
        "i", "you", "he", "she", "it", "we", "they", "this", "that", "these", "those", "there",
    ];
    const SINGULAR_SUBJECTS: &[&str] = &["he", "she", "it", "this", "that", "there"];
    const PLURAL_SUBJECTS: &[&str] = &["you", "we", "they", "these", "those", "there"];
    const FIRST_OR_PLURAL_SUBJECTS: &[&str] = &["i", "you", "we", "they", "these", "those"];
    const PAST_SINGULAR_SUBJECTS: &[&str] = &["i", "he", "she", "it", "this", "that", "there"];
    const SUBJECT_APOSTROPHE_FIXES: &[(&str, &str, &[&str])] = &[
        ("dont", "don't", FIRST_OR_PLURAL_SUBJECTS),
        ("wont", "won't", SUBJECTS),
        ("didnt", "didn't", SUBJECTS),
        ("isnt", "isn't", SINGULAR_SUBJECTS),
        ("arent", "aren't", PLURAL_SUBJECTS),
        ("wasnt", "wasn't", PAST_SINGULAR_SUBJECTS),
        ("werent", "weren't", PLURAL_SUBJECTS),
        ("hasnt", "hasn't", SINGULAR_SUBJECTS),
        (
            "havent",
            "haven't",
            &["i", "you", "we", "they", "these", "those", "there"],
        ),
        ("couldnt", "couldn't", SUBJECTS),
        ("shouldnt", "shouldn't", SUBJECTS),
        ("wouldnt", "wouldn't", SUBJECTS),
        ("doesnt", "doesn't", SINGULAR_SUBJECTS),
        ("hadnt", "hadn't", SUBJECTS),
        ("mustnt", "mustn't", SUBJECTS),
        ("neednt", "needn't", SUBJECTS),
        ("mightnt", "mightn't", SUBJECTS),
        ("couldve", "could've", SUBJECTS),
        ("shouldve", "should've", SUBJECTS),
        ("wouldve", "would've", SUBJECTS),
        ("mustve", "must've", SUBJECTS),
        ("mightve", "might've", SUBJECTS),
    ];
    // These spellings already include their subject (`you`, `they`, `we`,
    // `what`, `that`, `there`, `here`, `where`), so requiring a separate preceding
    // pronoun would reject the intended construction. Match only the whole token.
    // Leave real words `cant` (jargon or a slope), `were`, `well`, `ill`, `hell`,
    // `shell`, `shed`, `wed`, `id`, `its`, and `lets` out even with a nearby pronoun:
    // e.g. `I well up`, `you cant the camera`, and `they shed tears` are valid.
    // Do not add `im`/`ive`: these can be names/initialisms; already apostrophized
    // `i'm`/`i've` are capitalized separately. Keep dialect such as `aint` and
    // `gonna` under the writer's control rather than silently formalizing dialogue.
    const SUBJECT_CONTRACTION_FIXES: &[(&str, &str)] = &[
        ("youre", "you're"),
        ("youve", "you've"),
        ("youll", "you'll"),
        ("theyre", "they're"),
        ("whats", "what's"),
        ("thats", "that's"),
        ("theres", "there's"),
        ("heres", "here's"),
        ("wheres", "where's"),
        ("weve", "we've"),
        ("theyve", "they've"),
        ("theyll", "they'll"),
    ];
    // Keep context-sensitive pairs out: `your`/`you're` (possessive vs. contraction),
    // `its`/`it's` (possessive vs. contraction), `were`/`we're` (past tense vs. contraction),
    // `well`/`we'll` (adverb or noun vs. contraction), `ill`/`I'll` (adjective vs. contraction),
    // `cant`/`can't` (a valid noun vs. contraction), `lets`/`let's` (verb vs. contraction),
    // and `whose`/`who's` (possessive vs. contraction). Replacing these without sentence
    // context can change the intended meaning. Also exclude `form`/`from`, `then`/`than`,
    // `loose`/`lose`, `weather`/`whether`, `accept`/`except`, and `passed`/`past`: each pair
    // contains two valid words with different meanings. `breath`/`breathe` and `advice`/`advise`
    // differ by part of speech, while `principal`/`principle` refer to distinct concepts. Avoid
    // automatic corrections to names, coined terms, and intentional dialect as well. Also keep
    // `discrete`/`discreet` (distinct vs. tactful), `complement`/`compliment` (complete vs. praise),
    // `stationary`/`stationery` (unmoving vs. writing supplies), and `cite`/`site`/`sight` out:
    // both/all forms are valid. Exclude `emigrate`/`immigrate` because the right term depends on
    // direction, `ensure`/`insure` because insurance has a specific financial sense, `allusion`/
    // `illusion` because reference and deception differ, and `elicit`/`illicit` because one is a
    // verb and the other an adjective with an unrelated meaning.
    //
    // Additional exclusions for future additions:
    // - `defiantly` is an adverb, not a safe spelling of `definitely`; `calender`
    //   is a machine, not necessarily `calendar`; `wich` is a saltworks, not
    //   necessarily `which`. Keep real words out even when the typo is common.
    // - `dialog`/`dialogue`, `theater`/`theatre`, `gray`/`grey`, `judgment`/
    //   `judgement`, `acknowledgment`/`acknowledgement`, `traveled`/`travelled`,
    //   and `focused`/`focussed` are spelling/style variants, not errors.
    // - `fiance` and `resume` must not gain accents automatically: accents can
    //   change the word or its meaning. Do not expand slang (`u`, `ur`, `tho`),
    //   acronyms, or screenplay shorthand (`INT`, `EXT`, `V.O.`, `O.S.`, `CONT'D`).
    // - Use exact entries for inflections below; never apply a general `ie`/`ei`,
    //   doubled-consonant, or suffix rule (`weird`, `seize`, `open`, and `hoping`
    //   show why those transformations cannot be inferred from letter patterns).
    // - `Teh`, `Thier`, and `Grammer` can be surnames. The personal dictionary
    //   is the explicit escape hatch for names, invented vocabulary, and dialect;
    //   a capital alone cannot distinguish a name from a sentence-start typo.
    //   Exact tokens also leave possessives and contractions untouched (`teh's`,
    //   `teh’s`, `teh'll`) instead of guessing their internal spelling.
    // - Do not add `definantly`: it could mean `definitely` or `defiantly`.
    //   `throught` could mean `through`, `thought`, or `throughout`; `thn` could
    //   mean `then` or `than`. A nonword alone does not identify its intended word.
    // - Leave `pubic`/`public`, `manger`/`manager`, `asses`/`assess`, `trail`/
    //   `trial`, `untied`/`united`, `casual`/`causal`, and `marital`/`martial`
    //   alone: each shorter or transposed spelling has its own ordinary meaning.
    // - Do not guess word spacing for `allready` or `alltogether`: `all ready`
    //   and `already`, or `all together` and `altogether`, differ in meaning.
    //   Likewise preserve valid `awhile`/`a while`, `anymore`/`any more`, and
    //   `sometime`/`some time`. `alot` is handled by a contextual rule below
    //   because its intended spelling can be either `a lot` or the verb `allot`.
    // - Keep `toward`/`towards`, `backward`/`backwards`, `anyway`/`anyways`, and
    //   `all right`/`alright` under the writer's control. Do not use an automatic
    //   suffix rule for `usefull`: `usefully` and `usefulness` correctly retain ll.
    // - `immediatly`, `langauge`, and `lenth` occur in the bundled vocabulary.
    //   This expansion leaves them out; dictionary membership is a reason to
    //   investigate a candidate, not evidence that it is an unambiguous typo.
    const COMMON_TYPOS: &[(&str, &str)] = &[
        ("teh", "the"),
        ("adn", "and"),
        ("taht", "that"),
        ("recieve", "receive"),
        ("definately", "definitely"),
        ("seperate", "separate"),
        ("becuase", "because"),
        ("thier", "their"),
        ("adress", "address"),
        ("occured", "occurred"),
        ("untill", "until"),
        ("begining", "beginning"),
        ("embarass", "embarrass"),
        ("wierd", "weird"),
        ("accomodate", "accommodate"),
        ("reccomend", "recommend"),
        ("enviroment", "environment"),
        ("goverment", "government"),
        ("maintenence", "maintenance"),
        ("tommorow", "tomorrow"),
        ("acheive", "achieve"),
        ("beleive", "believe"),
        ("freind", "friend"),
        ("grammer", "grammar"),
        ("happend", "happened"),
        ("knowlege", "knowledge"),
        ("posession", "possession"),
        ("suprise", "surprise"),
        ("truely", "truly"),
        ("accross", "across"),
        ("commitee", "committee"),
        ("concious", "conscious"),
        ("existance", "existence"),
        ("foriegn", "foreign"),
        ("ocurrance", "occurrence"),
        ("tendancy", "tendency"),
        ("writting", "writing"),
        ("accidently", "accidentally"),
        ("calandar", "calendar"),
        ("comming", "coming"),
        ("fourty", "forty"),
        ("indispensible", "indispensable"),
        ("occurence", "occurrence"),
        ("persistant", "persistent"),
        ("refered", "referred"),
        ("succesfully", "successfully"),
        ("twelth", "twelfth"),
        ("vaccum", "vacuum"),
        ("hte", "the"),
        ("waht", "what"),
        ("thsi", "this"),
        ("thta", "that"),
        ("whcih", "which"),
        ("woudl", "would"),
        ("shoudl", "should"),
        ("coudl", "could"),
        ("peice", "piece"),
        ("becasue", "because"),
        // Explicit inflections of familiar misspellings. Correcting only the
        // stem would miss these; replacing arbitrary substrings would damage
        // names, longer words, and intentional coinages.
        ("recieved", "received"),
        ("recieving", "receiving"),
        ("acheived", "achieved"),
        ("acheiving", "achieving"),
        ("beleived", "believed"),
        ("beleiving", "believing"),
        ("accomodation", "accommodation"),
        ("accomodations", "accommodations"),
        ("accomodated", "accommodated"),
        ("accomodating", "accommodating"),
        ("commited", "committed"),
        ("commiting", "committing"),
        ("embarassed", "embarrassed"),
        ("embarassing", "embarrassing"),
        ("embarassment", "embarrassment"),
        ("occuring", "occurring"),
        ("occurences", "occurrences"),
        ("refering", "referring"),
        ("posessions", "possessions"),
        // Common omissions, extra letters, and transpositions with a clear target.
        ("definatly", "definitely"),
        ("definitley", "definitely"),
        ("definetely", "definitely"),
        ("neccessary", "necessary"),
        ("necesary", "necessary"),
        ("neccessarily", "necessarily"),
        ("arguement", "argument"),
        ("apparant", "apparent"),
        ("apparantly", "apparently"),
        ("dilemna", "dilemma"),
        ("excercise", "exercise"),
        ("independant", "independent"),
        ("liason", "liaison"),
        ("mispelled", "misspelled"),
        ("ocassion", "occasion"),
        ("occassion", "occasion"),
        ("pronounciation", "pronunciation"),
        ("relevent", "relevant"),
        ("restaraunt", "restaurant"),
        ("rythm", "rhythm"),
        ("tounge", "tongue"),
        ("dissapear", "disappear"),
        ("dissapeared", "disappeared"),
        ("dissapoint", "disappoint"),
        ("dissapointed", "disappointed"),
        ("dissapointment", "disappointment"),
        // Useful in screenplay prose, without rewriting valid `dialog`, `cue`,
        // `queue`, `shot`, `shoot`, or `cast` based on presumed production context.
        ("charcter", "character"),
        ("charcters", "characters"),
        ("dialouge", "dialogue"),
        ("diologue", "dialogue"),
        ("monolouge", "monologue"),
        ("naration", "narration"),
        ("narator", "narrator"),
        ("paralell", "parallel"),
        ("interupt", "interrupt"),
        ("interupted", "interrupted"),
        ("interupting", "interrupting"),
        // Further exact-token transpositions and omissions. Do not generalize
        // these into edit-distance or phonetic rules: those would also rewrite
        // the valid words and ambiguous misspellings documented above.
        ("agian", "again"),
        ("agianst", "against"),
        ("anohter", "another"),
        ("anotehr", "another"),
        ("beacuse", "because"),
        ("becomeing", "becoming"),
        ("communciation", "communication"),
        ("discription", "description"),
        ("discribe", "describe"),
        ("equiptment", "equipment"),
        ("exmaple", "example"),
        ("familar", "familiar"),
        ("fianlly", "finally"),
        ("finaly", "finally"),
        ("immediatley", "immediately"),
        ("intresting", "interesting"),
        ("intrested", "interested"),
        ("liek", "like"),
        ("lookign", "looking"),
        ("makign", "making"),
        ("mkae", "make"),
        ("nothign", "nothing"),
        ("onyl", "only"),
        ("oppertunity", "opportunity"),
        ("orginal", "original"),
        ("paritcular", "particular"),
        ("poeple", "people"),
        ("probaly", "probably"),
        ("probabaly", "probably"),
        ("probelm", "problem"),
        ("remeber", "remember"),
        ("rememeber", "remember"),
        ("responsability", "responsibility"),
        ("similiar", "similar"),
        ("suddently", "suddenly"),
        ("togehter", "together"),
        ("togther", "together"),
        ("unfortunatly", "unfortunately"),
        ("usally", "usually"),
        ("usualy", "usually"),
        ("usefull", "useful"),
        ("wihch", "which"),
        ("wiht", "with"),
        ("withotu", "without"),
        ("definate", "definite"),
        ("definatley", "definitely"),
        ("seperatly", "separately"),
        ("seperatley", "separately"),
        // Screenplay directions and manuscript terminology. Correct the actual
        // misspellings, not production vocabulary: `beat`, `cue`, `queue`,
        // `angel`, `angle`, `pan`, `dolly`, `slug`, `super`, and `insert` all have
        // valid meanings. Do not expand `MOS`, `POV`, `OTS`, `CU`, `ECU`, `SFX`,
        // `VFX`, `V.O.`, `O.S.`, or `O.C.` into prose, or infer `INT.` vs. `EXT.`.
        // Likewise leave `CONT'D`/`CONTINUED` and transition punctuation to the
        // element/formatting rules, which have the necessary structural context.
        // Never globally join or split `offscreen`/`off-screen`/`off screen`,
        // `onscreen`/`on-screen`, `voiceover`/`voice-over`, `closeup`/`close-up`/
        // `close up`, `flashback`/`flash back`, or `blackout`/`black out`: the
        // intended spelling can depend on house style and grammatical function.
        ("screenpaly", "screenplay"),
        ("screenpalys", "screenplays"),
        ("screenwritting", "screenwriting"),
        ("screenwritter", "screenwriter"),
        ("dialgoue", "dialogue"),
        ("monolgoue", "monologue"),
        ("parenthetcial", "parenthetical"),
        ("parentheical", "parenthetical"),
        ("transistion", "transition"),
        ("tranistion", "transition"),
        ("montgae", "montage"),
        ("monatge", "montage"),
        ("dissovle", "dissolve"),
        ("continous", "continuous"),
        ("continously", "continuously"),
        ("contiuous", "continuous"),
        ("establising", "establishing"),
        ("establshing", "establishing"),
        ("sequnce", "sequence"),
        ("seqeunce", "sequence"),
        // Story structure and narrative vocabulary. Preserve valid `prolog`,
        // `epilog`, and `monolog` alongside their -logue spellings. Do not turn
        // `climatic` into `climactic` (weather vs. climax), or `forward` into
        // `foreword` (direction vs. a book's introduction). `canon`/`cannon`,
        // `moral`/`morale`, and `allude`/`elude` also require sentence meaning.
        // Fictional names, languages, and deliberately unusual spellings can
        // coincide with any listed typo; the personal dictionary must still win.
        ("protaganist", "protagonist"),
        ("protaganists", "protagonists"),
        ("antaganist", "antagonist"),
        ("antaganists", "antagonists"),
        ("prolouge", "prologue"),
        ("epilouge", "epilogue"),
        ("narative", "narrative"),
        ("naratives", "narratives"),
        ("synposis", "synopsis"),
        ("syonpsis", "synopsis"),
        ("omnicient", "omniscient"),
        ("foreshadwoing", "foreshadowing"),
        ("expostion", "exposition"),
        ("cliamx", "climax"),
        // Action, gesture, emotion, and setting. `stares`/`stairs`, `stared`/
        // `starred`, `breath`/`breathe`, `breaths`/`breathes`, `quiet`/`quite`,
        // `peek`/`peak`/`pique`, and `lighting`/`lightning`/`lightening` are real
        // words, even when one looks more likely in a scene. Do not choose for
        // the writer. Preserve regional/voice choices such as `dreamt`/`dreamed`,
        // `leapt`/`leaped`, `learnt`/`learned`, `whisky`/`whiskey`, `blond`/
        // `blonde`, and `nite`; do not silently standardize them in dialogue.
        // `flourescent` is deferred because it already occurs in the bundled
        // vocabulary; do not infer a blanket letter-swap rule from these entries.
        // Exact whole-token matching also leaves sound effects, stutters, slang,
        // and emphasis (`shhh`, `pfft`, `mmm`, `b-b-but`, `loooook`, `whaddya`)
        // alone unless the author explicitly defines a custom replacement.
        ("hestitates", "hesitates"),
        ("hestitated", "hesitated"),
        ("hesitiation", "hesitation"),
        ("whsipers", "whispers"),
        ("whsipering", "whispering"),
        ("glanecs", "glances"),
        ("sudenly", "suddenly"),
        ("breifly", "briefly"),
        ("desparate", "desperate"),
        ("desparately", "desperately"),
        ("trembeling", "trembling"),
        ("silouette", "silhouette"),
        ("sillhouette", "silhouette"),
        ("backgound", "background"),
        ("backgorund", "background"),
        ("foregound", "foreground"),
        ("forground", "foreground"),
        ("curiousity", "curiosity"),
        ("unconcious", "unconscious"),
        ("unconciously", "unconsciously"),
        ("dissapears", "disappears"),
        ("dissapearing", "disappearing"),
        ("anxeity", "anxiety"),
    ];

    let chars: Vec<char> = input.chars().collect();
    let cursor = cursor.min(chars.len());
    let mut corrected = String::with_capacity(input.len());
    let mut index = 0;
    let mut cursor_delta = 0isize;

    while index < chars.len() {
        if !is_autocorrect_token_character(chars[index]) {
            corrected.push(chars[index]);
            index += 1;
            continue;
        }

        let start = index;
        while index < chars.len() && is_autocorrect_token_character(chars[index]) {
            index += 1;
        }
        let end = index;
        let found: String = chars[start..end].iter().collect();
        let lower = found.to_lowercase();
        // Exact-token corrections respect document-specific exceptions in the personal dictionary.
        let is_exception = personal_dictionary
            .iter()
            .any(|word| word.to_lowercase() == lower);
        let replacement = (!is_exception)
            .then(|| {
                let apostrophe_fix = apostrophe_fixes_enabled
                    .then(|| {
                        SUBJECT_CONTRACTION_FIXES
                            .iter()
                            .find_map(|(shortcut, replacement)| {
                                (*shortcut == lower).then_some(*replacement)
                            })
                            .or_else(|| {
                                let (_, replacement, subjects) = SUBJECT_APOSTROPHE_FIXES
                                    .iter()
                                    .find(|(shortcut, _, _)| *shortcut == lower)?;
                                let subject = preceding_autocorrect_subject(&chars, start)?;
                                subjects.contains(&subject.as_str()).then_some(*replacement)
                            })
                    })
                    .flatten();
                apostrophe_fix.or_else(|| {
                    common_typos_enabled
                        .then(|| {
                            COMMON_TYPOS
                                .iter()
                                .find_map(|(shortcut, replacement)| {
                                    (*shortcut == lower).then_some(*replacement)
                                })
                                .or_else(|| {
                                    // `alot` alone may be a typo for the verb `allot`
                                    // ("They alot resources"). Expand it only in the
                                    // phrase `alot of`, after `of` is completed before
                                    // the caret. Never borrow context from unfinished
                                    // `offers`, an identifier, or text after the caret.
                                    (lower == "alot"
                                        && following_completed_autocorrect_word(
                                            &chars,
                                            end,
                                            cursor,
                                            allow_word_end,
                                        )
                                        .as_deref()
                                            == Some("of"))
                                    .then_some("a lot")
                                })
                        })
                        .flatten()
                })
            })
            .flatten();
        let has_trailing_boundary = end < chars.len();
        let completed_before_cursor = end < cursor && has_trailing_boundary;
        let completed_at_cursor = allow_word_end && end == cursor;

        if let Some(replacement) = replacement
            && (completed_before_cursor || completed_at_cursor)
            && builtin_autocorrect_case_is_plain(&found)
            && !is_literal_autocorrect_span(&chars, start, end)
        {
            let replacement = replacement_text_for_case(&found, replacement);
            corrected.push_str(&replacement);
            cursor_delta += replacement.chars().count() as isize - (end - start) as isize;
        } else {
            corrected.push_str(&found);
        }
    }

    let adjusted_cursor = (cursor as isize + cursor_delta).max(0) as usize;
    (corrected, adjusted_cursor)
}

fn preceding_autocorrect_subject(chars: &[char], word_start: usize) -> Option<String> {
    let end = word_start.checked_sub(1)?;
    if chars[end] != ' ' {
        return None;
    }
    let start = chars[..end]
        .iter()
        .rposition(|character| !is_autocorrect_token_character(*character))
        .map_or(0, |index| index + 1);
    // A subject-looking component of `obj.I` or `person@she` must not license
    // an apostrophe fix in the following prose word.
    if is_literal_autocorrect_span(chars, start, end) {
        return None;
    }
    let subject: String = chars[start..end].iter().collect();
    builtin_autocorrect_case_is_plain(&subject).then(|| subject.to_ascii_lowercase())
}

fn following_completed_autocorrect_word(
    chars: &[char],
    word_end: usize,
    cursor: usize,
    allow_word_end: bool,
) -> Option<String> {
    // Match one adjacent word separated by exactly one space, just as subject
    // context does. Completion must include this lookahead word, not only the
    // typo being replaced; otherwise typing `alot offers` would expand too early.
    if chars.get(word_end) != Some(&' ') {
        return None;
    }
    let start = word_end + 1;
    let end = chars[start..]
        .iter()
        .position(|character| !is_autocorrect_token_character(*character))
        .map_or(chars.len(), |offset| start + offset);
    let completed = end < cursor || allow_word_end && end == cursor;
    if !completed || is_literal_autocorrect_span(chars, start, end) {
        return None;
    }
    let word: String = chars[start..end].iter().collect();
    builtin_autocorrect_case_is_plain(&word).then(|| word.to_ascii_lowercase())
}

fn builtin_autocorrect_case_is_plain(word: &str) -> bool {
    // Lowercase, Title Case, and ALL CAPS can be ordinary prose. Preserve other
    // casing (`teH`, `recIeved`) because it may identify a brand, handle, or code.
    // Custom replacements remain explicit opt-ins and do not use this guard.
    word.chars().all(char::is_lowercase)
        || word.chars().all(char::is_uppercase)
        || word.chars().next().is_some_and(char::is_uppercase)
            && word.chars().skip(1).all(char::is_lowercase)
}

fn is_literal_autocorrect_span(chars: &[char], start: usize, end: usize) -> bool {
    // A word boundary inside an address/path is not a prose boundary: changing
    // `teh` in `teh@example.com`, `https://host/teh`, or `./teh.txt` breaks a
    // literal identifier. Inspect the surrounding whitespace-delimited span so
    // every component is protected, including the last component. Dotted names
    // (`teh.com`, `obj.teh`) are protected too; a final period or ellipsis still
    // completes ordinary prose (`teh.`, `teh...`). Slash-separated words are
    // conservatively left alone, since they can also be relative file paths.
    let span_start = chars[..start]
        .iter()
        .rposition(|character| character.is_whitespace())
        .map_or(0, |index| index + 1);
    let span_end = chars[end..]
        .iter()
        .position(|character| character.is_whitespace())
        .map_or(chars.len(), |index| end + index);
    let span = &chars[span_start..span_end];
    span.iter()
        .any(|character| matches!(character, '@' | '/' | '\\'))
        || span
            .windows(2)
            .any(|pair| pair[0] == '.' && is_autocorrect_word_character(pair[1]))
}

fn is_autocorrect_token_character(character: char) -> bool {
    is_autocorrect_word_character(character) || matches!(character, '\'' | '’')
}

fn autocorrect_text(input: &str) -> String {
    let mut chars: Vec<char> = input.chars().collect();
    for index in 0..chars.len() {
        if chars[index] != 'i' {
            continue;
        }
        let suffix_length = match chars.get(index + 2) {
            Some('m' | 'd') => Some(3),
            Some('l') if chars.get(index + 3) == Some(&'l') => Some(4),
            Some('v') if chars.get(index + 3) == Some(&'e') => Some(4),
            _ => None,
        };
        let i_contraction = (index == 0 || !is_autocorrect_word_character(chars[index - 1]))
            && chars
                .get(index + 1)
                .is_some_and(|character| matches!(character, '\'' | '’'))
            && suffix_length.is_some_and(|length| {
                chars
                    .get(index + length)
                    .is_none_or(|character| !is_autocorrect_word_character(*character))
            });
        if i_contraction
            || (index > 0
                && index + 1 < chars.len()
                && chars[index - 1] == ' '
                && chars[index + 1] == ' ')
        {
            chars[index] = 'I';
        }
    }
    chars.into_iter().collect()
}

fn apply_custom_autocorrect(
    input: &str,
    cursor: usize,
    replacements: &[scrupulous_studio_doc::AutocorrectReplacement],
    allow_word_end: bool,
) -> (String, usize) {
    let chars: Vec<char> = input.chars().collect();
    let cursor = cursor.min(chars.len());
    if cursor == 0 {
        return (input.to_owned(), cursor);
    }

    let has_trailing_boundary = !is_autocorrect_word_character(chars[cursor - 1]);
    let end = if has_trailing_boundary {
        cursor - 1
    } else if allow_word_end {
        cursor
    } else {
        return (input.to_owned(), cursor);
    };
    if end == 0 {
        return (input.to_owned(), cursor);
    }

    let mut matched: Option<(usize, usize)> = None;
    for (replacement_index, replacement) in replacements.iter().enumerate() {
        let shortcut = replacement.shortcut.trim();
        let shortcut_chars: Vec<char> = shortcut.chars().collect();
        if shortcut_chars.is_empty()
            || shortcut != replacement.shortcut
            || replacement.replacement.is_empty()
        {
            continue;
        }
        let Some(start) = end.checked_sub(shortcut_chars.len()) else {
            continue;
        };
        if start > 0 && is_autocorrect_word_character(chars[start - 1]) {
            continue;
        }
        let found: String = chars[start..end].iter().collect();
        if found.to_lowercase() == shortcut.to_lowercase()
            && matched
                .as_ref()
                .is_none_or(|(best_start, _)| start < *best_start)
        {
            matched = Some((start, replacement_index));
        }
    }
    let Some((start, replacement_index)) = matched else {
        return (input.to_owned(), cursor);
    };
    let found: String = chars[start..end].iter().collect();
    let replacement =
        replacement_text_for_case(&found, &replacements[replacement_index].replacement);
    let replacement_chars: Vec<char> = replacement.chars().collect();
    let mut corrected = chars;
    corrected.splice(start..end, replacement_chars.iter().copied());
    let new_cursor = start + replacement_chars.len() + usize::from(has_trailing_boundary);
    (corrected.into_iter().collect(), new_cursor)
}

fn is_autocorrect_word_character(character: char) -> bool {
    character.is_alphanumeric() || character == '_'
}

fn replacement_text_for_case(matched: &str, replacement: &str) -> String {
    let letters: Vec<char> = matched
        .chars()
        .filter(|character| character.is_alphabetic())
        .collect();
    if !letters.is_empty() && letters.iter().all(|character| character.is_uppercase()) {
        replacement.to_uppercase()
    } else if letters
        .first()
        .is_some_and(|character| character.is_uppercase())
        && letters
            .iter()
            .skip(1)
            .all(|character| character.is_lowercase())
    {
        let mut replacement_chars = replacement.chars();
        replacement_chars.next().map_or_else(String::new, |first| {
            first.to_uppercase().chain(replacement_chars).collect()
        })
    } else {
        replacement.to_owned()
    }
}

fn autocorrect_double_capitals(input: &str) -> String {
    let mut chars: Vec<char> = input.chars().collect();
    let mut index = 0;
    while index + 2 < chars.len() {
        let at_word_start = index == 0 || !chars[index - 1].is_alphanumeric();
        if at_word_start
            && chars[index].is_ascii_uppercase()
            && chars[index + 1].is_ascii_uppercase()
            && chars[index + 2].is_ascii_lowercase()
        {
            chars[index + 1] = chars[index + 1].to_ascii_lowercase();
        }
        index += 1;
    }
    chars.into_iter().collect()
}

fn opening_pair_closer(
    typed: char,
    chars: &[char],
    position: usize,
    is_parenthetical: bool,
) -> Option<char> {
    match typed {
        '(' if !is_parenthetical => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        '"' if quote_is_opening(chars, position, '"') => Some('"'),
        '\'' if quote_is_opening(chars, position, '\'') => Some('\''),
        _ => None,
    }
}

fn quote_is_opening(chars: &[char], position: usize, quote: char) -> bool {
    let previous = position
        .checked_sub(1)
        .and_then(|idx| chars.get(idx))
        .copied();
    match previous {
        None => true,
        Some(c) if quote == '"' => {
            c.is_whitespace() || matches!(c, '(' | '[' | '{' | '—' | '–' | '‘' | '“')
        }
        Some(c) => c.is_whitespace() || matches!(c, '(' | '[' | '{' | '—' | '–' | '“'),
    }
}

fn is_pair_closer(typed: char, next: Option<char>, smart_quotes: bool) -> bool {
    match typed {
        ')' | ']' | '}' => next == Some(typed),
        '"' => next == Some('"') || smart_quotes && next == Some('”'),
        '\'' => next == Some('\'') || smart_quotes && next == Some('’'),
        _ => false,
    }
}

fn is_scene_heading_prefix(document: &scrupulous_studio_doc::Document, text: &str) -> bool {
    let upper = text.trim_start().to_uppercase();
    scrupulous_studio_engine::smart_types::rebuild_list(
        document,
        &document.smart_types,
        scrupulous_studio_doc::SmartCategory::SceneIntros,
    )
    .iter()
    .any(|intro| upper.starts_with(&format!("{}.", intro.to_uppercase())))
}

fn is_transition(document: &scrupulous_studio_doc::Document, text: &str) -> bool {
    scrupulous_studio_engine::smart_types::rebuild_list(
        document,
        &document.smart_types,
        scrupulous_studio_doc::SmartCategory::Transitions,
    )
    .iter()
    .any(|transition| transition.eq_ignore_ascii_case(text.trim()))
}

fn is_shot_heading(text: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "ANGLE ON",
        "CAMERA ON",
        "CLOSE ON",
        "CLOSE-UP",
        "CU",
        "ECU",
        "ESTABLISHING SHOT",
        "EXTREME CLOSE-UP",
        "INSERT",
        "OTS",
        "OVER THE SHOULDER",
        "POV",
        "SERIES OF SHOTS",
        "TRACKING SHOT",
        "TWO SHOT",
        "VARIOUS SHOTS",
        "WIDE ON",
        "WIDE SHOT",
    ];
    let upper = text.trim_start().to_uppercase();
    PREFIXES.iter().any(|prefix| {
        upper
            .strip_prefix(prefix)
            .and_then(|remainder| remainder.chars().next())
            .is_some_and(|character| !character.is_alphanumeric())
    })
}

fn is_known_character_cue(document: &scrupulous_studio_doc::Document, text: &str) -> bool {
    let cue = text.trim();
    let name = cue
        .split_once(" (")
        .filter(|(_, extension)| extension.ends_with(')'))
        .map_or(cue, |(name, _)| name.trim());
    !name.is_empty()
        && document
            .characters()
            .keys()
            .any(|character| character.eq_ignore_ascii_case(name))
}

pub(crate) fn auto_capitalize_text(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    for line in input.split_inclusive('\n') {
        if line.trim_start().starts_with('/') {
            result.push_str(line);
        } else {
            result.push_str(&auto_capitalize_line(line));
        }
    }
    result
}

fn auto_capitalize_line(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let chars: Vec<char> = input.chars().collect();
    let mut expect_capital = true;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if expect_capital {
            if c.is_alphabetic() {
                for upper in c.to_uppercase() {
                    result.push(upper);
                }
                expect_capital = false;
                i += 1;
                continue;
            } else if is_prefix_char(c) {
                result.push(c);
                i += 1;
                continue;
            } else if c.is_numeric() {
                result.push(c);
                expect_capital = false;
                i += 1;
                continue;
            } else {
                result.push(c);
                i += 1;
                continue;
            }
        }

        result.push(c);

        if c == '.' || c == '!' || c == '?' || c == '\n' {
            let mut j = i + 1;
            while j < chars.len() && is_suffix_char(chars[j]) {
                j += 1;
            }
            if c == '\n' || (j < chars.len() && (chars[j].is_whitespace() || chars[j] == '\n')) {
                expect_capital = true;
            }
        }

        i += 1;
    }
    result
}

#[cfg(test)]
pub(crate) fn format_completion_text(kind: Element, value: &str) -> String {
    format_completion_text_with_preferences(
        kind,
        value,
        &scrupulous_studio_doc::WriterPreferences::default(),
    )
}

pub(crate) fn format_completion_text_with_preferences(
    kind: Element,
    value: &str,
    preferences: &scrupulous_studio_doc::WriterPreferences,
) -> String {
    format_completion_text_with_preferences_at_cursor(
        kind,
        value,
        preferences,
        value.chars().count(),
    )
    .0
}

pub(crate) fn format_completion_text_with_preferences_at_cursor(
    kind: Element,
    value: &str,
    preferences: &scrupulous_studio_doc::WriterPreferences,
    cursor: usize,
) -> (String, usize) {
    let mut corrected = value.to_string();
    let mut adjusted_cursor = cursor.min(corrected.chars().count());
    if preferences.autocorrect {
        let (text, custom_cursor) = apply_custom_autocorrect(
            &corrected,
            adjusted_cursor,
            &preferences.autocorrect_replacements,
            false,
        );
        let (text, new_cursor) = apply_builtin_autocorrect(
            &text,
            custom_cursor,
            preferences.autocorrect_apostrophe_fixes,
            preferences.autocorrect_common_typos,
            &preferences.personal_dictionary,
            false,
        );
        adjusted_cursor = new_cursor;
        corrected = autocorrect_text(&text);
    }
    let mut formatted = if preferences.smart_quotes {
        apply_smart_quotes(&corrected)
    } else {
        corrected
    };
    if preferences.autocorrect_double_capitals {
        formatted = autocorrect_double_capitals(&formatted);
    }
    let formatted = if kind == Element::Parenthetical {
        let converted = scrupulous_studio_engine::format_parenthetical_text(&formatted);
        if !formatted.trim_start().starts_with('(') && converted.starts_with('(') {
            adjusted_cursor += 1;
        }
        converted
    } else if preferences.autocapitalize_first_word {
        auto_capitalize_text(&formatted)
    } else {
        formatted
    };
    (formatted, adjusted_cursor)
}

#[cfg(test)]
pub(crate) use scrupulous_studio_doc::emphasis::selection_has_style as has_inline_marker;
pub(crate) use scrupulous_studio_doc::emphasis::toggle as toggle_inline_marker;

pub(crate) fn toggle_selection_case(text: &str, a: usize, b: usize) -> (String, usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    if a >= b || b > chars.len() {
        return (text.to_owned(), a, b);
    }
    let selected_chars = &chars[a..b];
    let is_upper = selected_chars.iter().any(|c| c.is_alphabetic())
        && selected_chars
            .iter()
            .filter(|c| c.is_alphabetic())
            .all(|c| c.is_uppercase());
    let transformed: String = if is_upper {
        selected_chars.iter().collect::<String>().to_lowercase()
    } else {
        selected_chars.iter().collect::<String>().to_uppercase()
    };
    let before: String = chars[..a].iter().collect();
    let after: String = chars[b..].iter().collect();
    let new_len = transformed.chars().count();
    let new_text = format!("{before}{transformed}{after}");
    (new_text, a, a + new_len)
}

fn sentence_ending_before_space(chars: &[char], space: usize) -> bool {
    let mut at = space;
    while at > 0 && matches!(chars[at - 1], '\'' | '"' | '’' | '”' | ')' | ']') {
        at -= 1;
    }
    at > 0 && matches!(chars[at - 1], '.' | '?' | '!')
}

fn sentence_range_at(text: &str, byte_index: usize) -> std::ops::Range<usize> {
    let byte_index = byte_index.min(text.len());
    let is_boundary = |ch| matches!(ch, '.' | '?' | '!' | '。' | '？' | '！' | '…' | '\n');
    let start = text[..byte_index]
        .char_indices()
        .rev()
        .find(|(_, ch)| is_boundary(*ch))
        .map_or(0, |(index, ch)| index + ch.len_utf8());
    let end = text[byte_index..]
        .char_indices()
        .find(|(_, ch)| is_boundary(*ch))
        .map_or(text.len(), |(index, ch)| byte_index + index + ch.len_utf8());
    start..end
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct SpanStyle {
    is_marker: bool,
    marker_visible: bool,
    bold: bool,
    italic: bool,
    underline: bool,
    strikethrough: bool,
    highlight: bool,
    is_tag: bool,
    is_placeholder: bool,
    is_link: bool,
    is_quick_query: bool,
}

fn span_format(
    span_style: SpanStyle,
    font_size: f32,
    base_style: &scrupulous_studio_doc::TextStyle,
    line_height: Option<f32>,
    foreground: Color32,
    scale: f32,
    document: &Document,
) -> egui::TextFormat {
    let font_func = |size, style| document_display_font(document, size, style);
    if span_style.is_marker {
        egui::TextFormat {
            font_id: font_func(
                if span_style.marker_visible {
                    font_size
                } else {
                    // Keep the marker in the galley for cursor offsets. Epaint needs
                    // a positive glyph scale, so use a size with negligible advance.
                    f32::EPSILON
                },
                base_style,
            ),
            color: if span_style.marker_visible {
                foreground.gamma_multiply(0.28)
            } else {
                Color32::TRANSPARENT
            },
            line_height,
            ..Default::default()
        }
    } else if span_style.is_placeholder {
        egui::TextFormat {
            font_id: font_func(
                font_size,
                &scrupulous_studio_doc::TextStyle {
                    bold: true,
                    ..*base_style
                },
            ),
            color: Color32::from_rgb(175, 45, 36),
            background: Color32::from_rgb(246, 227, 184),
            line_height,
            ..Default::default()
        }
    } else if span_style.is_tag {
        egui::TextFormat {
            font_id: font_func(font_size, base_style),
            color: INK,
            background: Color32::from_rgb(209, 224, 142),
            line_height,
            ..Default::default()
        }
    } else {
        let eff_style = scrupulous_studio_doc::TextStyle {
            bold: base_style.bold || span_style.bold,
            italic: base_style.italic || span_style.italic,
            underline: base_style.underline || span_style.underline,
            strikethrough: base_style.strikethrough || span_style.strikethrough,
            highlight: base_style.highlight || span_style.highlight,
        };
        egui::TextFormat {
            font_id: font_func(font_size, &eff_style),
            color: foreground,
            line_height,
            background: if eff_style.highlight {
                Color32::from_rgba_unmultiplied(244, 192, 52, 95)
            } else {
                Color32::TRANSPARENT
            },
            underline: if eff_style.underline {
                Stroke::new(0.6 * scale, foreground)
            } else {
                Stroke::NONE
            },
            strikethrough: if eff_style.strikethrough {
                Stroke::new(0.6 * scale, foreground)
            } else {
                Stroke::NONE
            },
            ..Default::default()
        }
    }
}

fn draw_squiggle(painter: &egui::Painter, x_start: f32, x_end: f32, y: f32, color: Color32) {
    let (min_x, max_x) = if x_start <= x_end {
        (x_start, x_end)
    } else {
        (x_end, x_start)
    };
    if max_x - min_x < 1.0 {
        return;
    }
    let step = 3.5;
    let amp = 1.3;
    let mut x = min_x;
    let mut up = true;
    let mut points = Vec::new();
    points.push(Pos2::new(x, y));
    while x < max_x {
        let nx = (x + step).min(max_x);
        let mid_x = (x + nx) / 2.0;
        let mid_y = if up { y - amp } else { y + amp };
        points.push(Pos2::new(mid_x, mid_y));
        points.push(Pos2::new(nx, y));
        x = nx;
        up = !up;
    }
    if points.len() >= 2 {
        painter.add(egui::epaint::PathShape::line(
            points,
            Stroke::new(1.2, color),
        ));
    }
}

/// Draw the three running-head zones at the novel's text margins.
fn paint_novel_header(
    painter: &egui::Painter,
    origin: egui::Pos2,
    scale: f32,
    document: &scrupulous_studio_doc::Document,
    page: &scrupulous_studio_layout::Page,
    color: egui::Color32,
) {
    let parts: Vec<_> = document.running_header_template().split('\t').collect();
    let (left, center, right) = match parts.as_slice() {
        [single] if single.contains("{{Page") => ("", "", *single),
        [single] => (*single, "", ""),
        [first, second] if second.contains("{{Page") => (*first, "", *second),
        [first, second] => (*first, *second, ""),
        [left, center, right] => (*left, *center, *right),
        [left, rest @ ..] => (
            *left,
            rest[rest.len() / 2],
            rest.last().copied().unwrap_or(""),
        ),
        [] => ("", "", ""),
    };
    for (template, x, align) in [
        (left, 108.0, egui::Align2::LEFT_TOP),
        (center, page.width * 0.5, egui::Align2::CENTER_TOP),
        (right, page.width - 108.0, egui::Align2::RIGHT_TOP),
    ] {
        if !template.trim().is_empty() {
            let text = crate::snapshot::expand_page_tokens(template, document, page, None);
            painter.text(
                origin + egui::vec2(x * scale, 36.0 * scale),
                align,
                text,
                document_display_font(document, FONT_SIZE * scale, &Default::default()),
                color,
            );
        }
    }
}
