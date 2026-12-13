use crate::*;
use scrupulous_studio_doc::{Document, Paragraph};
use scrupulous_switcher::fountain;

pub(crate) struct PasteTarget {
    document: Id,
    generation: u64,
    paragraph: Id,
    start: usize,
    end: usize,
    replace_all: bool,
    multi_selection: Option<MultiSelection>,
    source: scrupulous_switcher::clipboard::PasteSource,
    requested_at: f64,
}

impl ScriptApp {
    pub(crate) fn normalize_pasted_text(&self, ctx: &egui::Context) {
        if self.writer_preferences.smart_quotes {
            ctx.input_mut(|input| {
                for event in &mut input.events {
                    if let egui::Event::Paste(text) = event
                        && text.contains('\'')
                        && scrupulous_switcher::clipboard::detect(text, None, None).source
                            != scrupulous_switcher::clipboard::PasteSource::Link
                    {
                        *text = scrupulous_switcher::typography::smart_apostrophes(text, true)
                            .into_owned();
                    }
                }
            });
        }
    }

    pub(crate) fn normalize_copied_text(&self, ctx: &egui::Context) {
        if self.writer_preferences.smart_quotes {
            ctx.output_mut(|output| {
                for command in &mut output.commands {
                    if let egui::OutputCommand::CopyText(text) = command
                        && text.contains('\'')
                        && scrupulous_switcher::clipboard::detect(text, None, None).source
                            != scrupulous_switcher::clipboard::PasteSource::Link
                    {
                        *text = scrupulous_switcher::typography::smart_apostrophes(text, true)
                            .into_owned();
                    }
                }
            });
        }
    }

    fn selected_clipboard_document(&self, ctx: &egui::Context) -> Option<Document> {
        let mut paragraphs = if self.all_selected {
            self.session.document.paragraphs.clone()
        } else if let Some(ms) = self.multi_selection {
            if let Some((start_id, start_c, end_id, end_c)) = ms.ordered(&self.session.document) {
                let all_paras = &self.session.document.paragraphs;
                let i_start = all_paras.iter().position(|p| p.id == start_id).unwrap_or(0);
                let i_end = all_paras.iter().position(|p| p.id == end_id).unwrap_or(0);
                let mut res = Vec::new();
                for (offset, p) in all_paras[i_start..=i_end].iter().enumerate() {
                    let mut p_copy = p.clone();
                    let count = p.text.chars().count();
                    let (a, b) = if i_start == i_end {
                        (start_c, end_c)
                    } else if offset == 0 {
                        (start_c, count)
                    } else if offset == i_end - i_start {
                        (0, end_c)
                    } else {
                        (0, count)
                    };
                    p_copy.text = fountain::selected_text(&p.text, a, b);
                    if a != 0 || b != count {
                        p_copy.scene_number = None;
                        p_copy.dual = false;
                    }
                    res.push(p_copy);
                }
                res
            } else {
                return None;
            }
        } else if let Some((id, start, end)) = self.selected_char_range(ctx)
            && let Some(original) = self.session.document.paragraph(id)
        {
            let mut p = original.clone();
            p.text = fountain::selected_text(&original.text, start, end);
            if start != 0 || end != original.text.chars().count() {
                p.scene_number = None;
                p.dual = false;
            }
            vec![p]
        } else {
            return None;
        };
        for paragraph in &mut paragraphs {
            paragraph.text = scrupulous_switcher::clipboard::clean_formatted_text(&paragraph.text);
        }
        let nonempty = |paragraph: &Paragraph| {
            !paragraph.text.is_empty() || paragraph.kind == Element::PageBreak
        };
        if let (Some(first), Some(last)) = (
            paragraphs.iter().position(nonempty),
            paragraphs.iter().rposition(nonempty),
        ) {
            paragraphs = paragraphs[first..=last].to_vec();
        }
        Some(Document {
            paragraphs,
            element_definitions: self.session.document.element_definitions.clone(),
            ..Document::default()
        })
    }

    pub(crate) fn copy_screenplay_text(&self, ctx: &egui::Context, plain: bool) {
        let Some(fragment) = self.selected_clipboard_document(ctx) else {
            return;
        };
        let text = if plain {
            plain_paragraphs(&fragment.paragraphs)
        } else {
            fountain::write_fragment(&fragment)
        };
        ctx.copy_text(text);
    }

    pub(crate) fn copy_formatted_text(&mut self, ctx: &egui::Context) -> bool {
        let partial = !self.all_selected
            && if let Some(selection) = self.multi_selection {
                selection.ordered(&self.session.document).is_some_and(
                    |(first, start, last, end)| {
                        first == last
                            && self
                                .session
                                .document
                                .paragraph(first)
                                .is_some_and(|p| start != 0 || end != p.text.chars().count())
                    },
                )
            } else {
                self.selected_char_range(ctx)
                    .is_some_and(|(id, start, end)| {
                        self.session
                            .document
                            .paragraph(id)
                            .is_some_and(|p| start != 0 || end != p.text.chars().count())
                    })
            };
        let Some(mut fragment) = self.selected_clipboard_document(ctx) else {
            return false;
        };
        if self.writer_preferences.smart_quotes {
            for paragraph in &mut fragment.paragraphs {
                if paragraph.text.contains('\'')
                    && scrupulous_switcher::clipboard::detect(
                        &fountain::plain_text(&paragraph.text),
                        None,
                        None,
                    )
                    .source
                        != scrupulous_switcher::clipboard::PasteSource::Link
                {
                    paragraph.text =
                        scrupulous_switcher::typography::smart_apostrophes(&paragraph.text, true)
                            .into_owned();
                }
            }
        }
        let output = if partial {
            scrupulous_switcher::clipboard::write_inline(&fragment)
        } else {
            scrupulous_switcher::clipboard::write(&fragment)
        };
        ctx.copy_text(output.text.clone());
        self.clipboard_output = Some(output);
        true
    }

    pub fn take_formatted_clipboard(
        &mut self,
    ) -> Option<scrupulous_switcher::clipboard::ClipboardText> {
        self.clipboard_output.take()
    }

    pub fn accepts_formatted_paste(&self, ctx: &egui::Context) -> bool {
        self.session.document.kind.is_screenplay()
            && self.fountain_paste.is_none()
            && self
                .menu_action_state(MenuAction::PasteFountain, ctx)
                .enabled
    }

    pub fn queue_formatted_paste(&mut self, source: String) {
        self.queue_detected_paste(scrupulous_switcher::clipboard::DetectedPaste {
            source: scrupulous_switcher::clipboard::PasteSource::RichText,
            text: String::new(),
            fountain: Some(source),
        });
    }

    pub fn queue_detected_paste(&mut self, source: scrupulous_switcher::clipboard::DetectedPaste) {
        self.formatted_paste = Some(source);
    }

    pub(crate) fn handle_formatted_paste(&mut self, ctx: &egui::Context) {
        if !self.accepts_formatted_paste(ctx) {
            self.formatted_paste = None;
            return;
        }
        let Some(detected) = self.formatted_paste.take().or_else(|| {
            ctx.input(|input| {
                input.events.iter().find_map(|event| match event {
                    egui::Event::Paste(text) => {
                        Some(scrupulous_switcher::clipboard::detect(text, None, None))
                    }
                    _ => None,
                })
            })
        }) else {
            return;
        };
        self.paste_source = detected.source;
        let Some(source) = detected.fountain else {
            if matches!(
                detected.source,
                scrupulous_switcher::clipboard::PasteSource::WrappedText
                    | scrupulous_switcher::clipboard::PasteSource::Link
            ) {
                ctx.input_mut(|input| {
                    if let Some(egui::Event::Paste(text)) = input
                        .events
                        .iter_mut()
                        .find(|event| matches!(event, egui::Event::Paste(_)))
                    {
                        *text = detected.text;
                    }
                });
            }
            return;
        };
        let Ok(fragment) = fountain::read(&source) else {
            return;
        };
        let replacing_paragraph = self
            .selected_char_range(ctx)
            .is_some_and(|(id, start, end)| {
                start == 0
                    && self
                        .session
                        .document
                        .paragraph(id)
                        .is_some_and(|p| end >= p.text.chars().count())
            });
        let preserve_element = matches!(
            detected.source,
            scrupulous_switcher::clipboard::PasteSource::ScrupulousStudio
                | scrupulous_switcher::clipboard::PasteSource::Screenplay
        ) && (replacing_paragraph
            || self
                .session
                .document
                .paragraph(self.session.selected)
                .is_some_and(|p| p.text.trim().is_empty()))
            && fragment
                .paragraphs
                .first()
                .is_some_and(|p| p.kind != Element::Action);
        let inline = fragment.paragraphs.len() == 1
            && !preserve_element
            && !self.all_selected
            && self.multi_selection.is_none();
        let text = if inline {
            fragment.paragraphs[0].text.clone()
        } else {
            source
        };
        let replaced = ctx.input_mut(|input| {
            let Some(egui::Event::Paste(value)) = input
                .events
                .iter_mut()
                .find(|event| matches!(event, egui::Event::Paste(_)))
            else {
                return false;
            };
            *value = if inline {
                let leading = &value[..value.len() - value.trim_start().len()];
                let trailing = &value[value.trim_end().len()..];
                format!("{leading}{text}{trailing}")
            } else {
                text
            };
            true
        });
        if replaced && !inline {
            self.fountain_paste = self.fountain_paste_target(ctx);
        }
    }

    pub(crate) fn handle_clipboard_events(&mut self, ctx: &egui::Context) {
        if !self.session.document.kind.is_screenplay() || !self.script_text_focus(ctx) {
            return;
        }
        for action in [MenuAction::Copy, MenuAction::Cut] {
            if !self.menu_action_state(action, ctx).enabled {
                continue;
            }
            let cut = action == MenuAction::Cut;
            let found = ctx.input_mut(|input| {
                let before = input.events.len();
                input.events.retain(|event| {
                    !matches!(
                        (cut, event),
                        (false, egui::Event::Copy) | (true, egui::Event::Cut)
                    )
                });
                input.events.len() != before
            });
            if found {
                self.run_menu_action(action, ctx);
            }
        }
    }

    pub(crate) fn handle_smart_paste(&mut self, ctx: &egui::Context) {
        if self.fountain_paste.is_some()
            || !self
                .menu_action_state(MenuAction::PasteFountain, ctx)
                .enabled
        {
            return;
        }
        let Some(source) = ctx.input_mut(|input| {
            let at = input
                .events
                .iter()
                .position(|event| matches!(event, egui::Event::Paste(_)))?;
            match input.events.remove(at) {
                egui::Event::Paste(text) => Some(text),
                _ => None,
            }
        }) else {
            return;
        };
        if scrupulous_switcher::clipboard::clean_formatted_text(&source).is_empty() {
            return;
        }
        let Some(target) = self.fountain_paste_target(ctx) else {
            return;
        };
        let mut commands = Vec::new();
        let (mut paragraph, mut start, mut end) = (target.paragraph, target.start, target.end);
        let mut text = self
            .session
            .document
            .paragraph(paragraph)
            .map(|p| p.text.clone())
            .unwrap_or_default();
        if target.replace_all {
            let first = &self.session.document.paragraphs[0];
            paragraph = first.id;
            commands.extend(
                self.session
                    .document
                    .paragraphs
                    .iter()
                    .skip(1)
                    .rev()
                    .map(|p| Command::Delete { id: p.id }),
            );
            text.clear();
            start = 0;
            end = 0;
        } else if let Some(selection) = target.multi_selection {
            let Some((first, a, last, b)) = selection.ordered(&self.session.document) else {
                return;
            };
            paragraph = first;
            start = a;
            end = b;
            let document = &self.session.document;
            let (Some(first_index), Some(last_index)) =
                (document.index(first), document.index(last))
            else {
                return;
            };
            text = document.paragraphs[first_index].text.clone();
            if first != last {
                text = text
                    .chars()
                    .take(a)
                    .chain(document.paragraphs[last_index].text.chars().skip(b))
                    .collect();
                commands.extend(
                    document.paragraphs[first_index + 1..=last_index]
                        .iter()
                        .rev()
                        .map(|p| Command::Delete { id: p.id }),
                );
                end = start;
            }
        }
        let Some(kind) = self.session.document.paragraph(paragraph).map(|p| p.kind) else {
            return;
        };
        let mut preferences = self.session.document.writer_preferences.clone();
        if self.paste_source == scrupulous_switcher::clipboard::PasteSource::Link {
            preferences.autocorrect = false;
            preferences.autocorrect_double_capitals = false;
            preferences.autocapitalize_first_word = false;
            preferences.smart_quotes = false;
            preferences.convert_dashes = false;
            preferences.convert_ellipses = false;
        }
        let capitalize = kind != Element::Parenthetical && preferences.autocapitalize_first_word;
        preferences.autocapitalize_first_word = false;
        let (source, _) = crate::writing::format_completion_text_with_preferences_at_cursor(
            Element::Action,
            &source,
            &preferences,
            source.chars().count(),
        );
        let Some(insertion) =
            scrupulous_switcher::clipboard::insert_text(&text, start, end, &source, capitalize)
        else {
            return;
        };
        let (text, cursor) = crate::writing::apply_punctuation_conversions(
            &insertion.text,
            insertion.cursor,
            self.session.document.kind,
            preferences.convert_dashes,
            preferences.convert_ellipses,
        );
        preferences.autocorrect = false;
        preferences.autocorrect_double_capitals = false;
        let (text, cursor) = crate::writing::format_completion_text_with_preferences_at_cursor(
            kind,
            &text,
            &preferences,
            cursor,
        );
        commands.push(Command::SetText {
            id: paragraph,
            text,
        });
        match self.session.execute_batch(commands) {
            Ok(()) => {
                self.session.select(paragraph);
                self.all_selected = false;
                self.multi_selection = None;
                self.active_selection = None;
                self.completion_active = None;
                self.last_space_press = None;
                let text_id = egui::Id::unique(("paragraph", paragraph));
                let mut state =
                    egui::text_edit::TextEditState::load(ctx, text_id).unwrap_or_default();
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::one(
                        egui::text::CCursor::new(cursor),
                    )));
                state.clear_undoer();
                state.store(ctx, text_id);
                ctx.memory_mut(|memory| memory.request_focus(text_id));
                self.scroll_to = Some(paragraph);
                self.status = format!("Pasted {}", self.paste_source.label());
                ctx.request_repaint();
            }
            Err(error) => self.error = Some(format!("Could not paste text: {error}")),
        }
    }

    pub(crate) fn request_fountain_paste(&mut self, ctx: &egui::Context) {
        self.paste_source = scrupulous_switcher::clipboard::PasteSource::Screenplay;
        self.fountain_paste = self.fountain_paste_target(ctx);
        if self.fountain_paste.is_some() {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
    }

    fn fountain_paste_target(&self, ctx: &egui::Context) -> Option<PasteTarget> {
        let p = self.session.document.paragraph(self.session.selected)?;
        let len = p.text.chars().count();
        let (start, end) = self
            .selected_char_range(ctx)
            .map(|(_, start, end)| (start, end))
            .or_else(|| {
                egui::text_edit::TextEditState::load(ctx, egui::Id::unique(("paragraph", p.id)))
                    .and_then(|state| state.cursor.char_range())
                    .map(|range| {
                        (
                            range.primary.index.0.min(range.secondary.index.0),
                            range.primary.index.0.max(range.secondary.index.0),
                        )
                    })
            })
            .unwrap_or((len, len));
        Some(PasteTarget {
            document: self.active_document,
            generation: self.session.generation,
            paragraph: p.id,
            start: start.min(len),
            end: end.min(len),
            replace_all: self.all_selected,
            multi_selection: self.multi_selection,
            source: self.paste_source,
            requested_at: ctx.input(|input| input.time),
        })
    }

    pub(crate) fn handle_fountain_paste(&mut self, ctx: &egui::Context) {
        let Some(target) = self.fountain_paste.take() else {
            return;
        };
        self.paste_source = target.source;
        if target.document != self.active_document
            || target.generation != self.session.generation
            || target.paragraph != self.session.selected
            || target.replace_all != self.all_selected
            || target.multi_selection != self.multi_selection
            || !self
                .menu_action_state(MenuAction::PasteFountain, ctx)
                .enabled
            || ctx.input(|input| input.time - target.requested_at > 3.0)
        {
            return;
        }
        let source = ctx.input_mut(|input| {
            let at = input
                .events
                .iter()
                .position(|event| matches!(event, egui::Event::Paste(_)))?;
            match input.events.remove(at) {
                egui::Event::Paste(text) => Some(text),
                _ => None,
            }
        });
        let Some(source) = source else {
            // Cancel if the user starts typing before the clipboard response arrives.
            if !ctx.input(|input| {
                input.events.iter().any(|event| {
                    matches!(
                        event,
                        egui::Event::Text(_)
                            | egui::Event::Ime(_)
                            | egui::Event::Key { pressed: true, .. }
                    )
                })
            }) {
                self.fountain_paste = Some(target);
            }
            return;
        };
        let mut commands = Vec::new();
        let (mut paragraph, mut start, mut end) = (target.paragraph, target.start, target.end);
        let mut suffix_paragraph = paragraph;
        let mut suffix_start = end;
        if !target.replace_all
            && let Some(selection) = target.multi_selection
        {
            let Some((first, a, last, b)) = selection.ordered(&self.session.document) else {
                return;
            };
            paragraph = first;
            start = a;
            end = b;
            suffix_paragraph = last;
            suffix_start = b;
            if first != last {
                let document = &self.session.document;
                let (Some(first_index), Some(last_index)) =
                    (document.index(first), document.index(last))
                else {
                    return;
                };
                let text = document.paragraphs[first_index]
                    .text
                    .chars()
                    .take(a)
                    .chain(document.paragraphs[last_index].text.chars().skip(b))
                    .collect();
                commands.push(Command::SetText { id: first, text });
                commands.extend(
                    document.paragraphs[first_index + 1..=last_index]
                        .iter()
                        .map(|p| Command::Delete { id: p.id }),
                );
                end = start;
            }
        }
        let original_kind = self.session.document.paragraph(paragraph).map(|p| p.kind);
        let suffix = if target.replace_all {
            String::new()
        } else {
            let multiple_paragraphs =
                fountain::read(&source).is_ok_and(|fragment| fragment.paragraphs.len() > 1);
            self.session
                .document
                .paragraph(suffix_paragraph)
                .map(|p| {
                    if multiple_paragraphs {
                        return scrupulous_switcher::clipboard::prepare_suffix(
                            &p.text,
                            suffix_start,
                        )
                        .map(|suffix| suffix.text)
                        .unwrap_or_default();
                    }
                    p.text
                        .chars()
                        .skip(suffix_start)
                        .collect::<String>()
                        .trim_start_matches(|ch: char| {
                            ch.is_whitespace() && ch != '\n' && ch != '\r'
                        })
                        .to_owned()
                })
                .unwrap_or_default()
        };
        let generation = self.session.generation;
        commands.push(
            if matches!(
                target.source,
                scrupulous_switcher::clipboard::PasteSource::ScrupulousStudio
                    | scrupulous_switcher::clipboard::PasteSource::Screenplay
            ) {
                Command::PasteFountain {
                    id: paragraph,
                    start,
                    end,
                    replace_all: target.replace_all,
                    source,
                }
            } else {
                Command::PasteProse {
                    id: paragraph,
                    start,
                    end,
                    replace_all: target.replace_all,
                    source,
                }
            },
        );
        match self.session.execute_batch(commands) {
            Ok(()) if self.session.generation != generation => {
                self.all_selected = false;
                self.active_selection = None;
                self.multi_selection = None;
                self.completion_active = None;
                let id = self.session.selected;
                if let Some(p) = self.session.document.paragraph(id) {
                    let suffix_len = if Some(p.kind) == original_kind && p.text.ends_with(&suffix) {
                        suffix.chars().count()
                    } else {
                        0
                    };
                    let cursor = p.text.chars().count().saturating_sub(suffix_len);
                    let text_id = egui::Id::unique(("paragraph", id));
                    let mut state =
                        egui::text_edit::TextEditState::load(ctx, text_id).unwrap_or_default();
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::one(
                            egui::text::CCursor::new(cursor),
                        )));
                    // Keep the widget's local undo history from replaying pre-paste edits.
                    state.clear_undoer();
                    state.store(ctx, text_id);
                    ctx.memory_mut(|memory| memory.request_focus(text_id));
                }
                self.scroll_to = Some(id);
                self.status = format!("Pasted {}", self.paste_source.label());
                ctx.request_repaint();
            }
            Ok(()) => {}
            Err(error) => self.error = Some(format!("Could not paste Fountain text: {error}")),
        }
    }
}

fn plain_paragraphs(paragraphs: &[Paragraph]) -> String {
    let mut out = String::new();
    for (i, p) in paragraphs.iter().enumerate() {
        if i > 0 {
            let previous = paragraphs[i - 1].kind;
            if matches!(p.kind, Element::Dialogue | Element::Parenthetical)
                && matches!(
                    previous,
                    Element::Character | Element::Dialogue | Element::Parenthetical
                )
            {
                out.push('\n');
            } else {
                out.push_str("\n\n");
            }
        }
        let text = if p.kind == Element::Section {
            p.text.trim_start_matches('#').trim_start()
        } else {
            &p.text
        };
        out.push_str(&fountain::plain_text(text));
    }
    scrupulous_switcher::clipboard::clean_text(&out)
}
