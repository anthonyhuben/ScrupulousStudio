use super::*;
use crate::chrome::{MAIN_TOOLBAR_FORMAT_ICON_SIZE, draw_formatting_icon, workspace_toolbar_btn};
use crate::icons::{FormattingIcon, Icon};
use scrupulous_studio_doc::TextStyle;
use std::{cell::RefCell, ops::Range};

pub(super) const BUTTONS: [(FormatAction, FormattingIcon, &str); 5] = [
    (FormatAction::Bold, FormattingIcon::Bold, "Bold"),
    (FormatAction::Italic, FormattingIcon::Italic, "Italic"),
    (
        FormatAction::Underline,
        FormattingIcon::Underline,
        "Underline",
    ),
    (
        FormatAction::ChangeCase,
        FormattingIcon::Uppercase,
        "Change Case",
    ),
    (
        FormatAction::Strikethrough,
        FormattingIcon::Strikethrough,
        "Strikethrough",
    ),
];

const BULLET_STYLES: [(&str, &str); 5] = [
    ("•  Solid round", "• "),
    ("▪  Square", "▪ "),
    ("–  Dash", "– "),
    ("→  Arrow", "→ "),
    ("✓  Checkmark", "✓ "),
];

pub(super) struct TextSelection {
    pub slide: Id,
    pub field: PitchDeckTextField,
    pub widget: egui::Id,
    pub range: Range<usize>,
}

impl TextSelection {
    pub fn restore(&self, ctx: &egui::Context) {
        use egui::text::{CCursor, CCursorRange};
        if let Some(mut state) = egui::TextEdit::load_state(ctx, self.widget) {
            state.cursor.set_char_range(Some(CCursorRange::two(
                CCursor::new(self.range.start),
                CCursor::new(self.range.end),
            )));
            state.store(ctx, self.widget);
            ctx.memory_mut(|m| m.request_focus(self.widget));
        }
    }
}

// TextEdit reports each insert/delete to its buffer. Rebasing here keeps styles
// attached to the right characters even when edits involve repeated text or IME.
pub(super) struct CanvasText<'a> {
    pub text: String,
    pub styles: &'a RefCell<Vec<PitchDeckTextRun>>,
    replacement_style: Option<(usize, TextStyle)>,
}

impl<'a> CanvasText<'a> {
    pub fn new(text: String, styles: &'a RefCell<Vec<PitchDeckTextRun>>) -> Self {
        Self {
            text,
            styles,
            replacement_style: None,
        }
    }
}

impl egui::TextBuffer for CanvasText<'_> {
    fn is_mutable(&self) -> bool {
        true
    }

    fn as_str(&self) -> &str {
        &self.text
    }

    fn insert_text(&mut self, text: &str, at: egui::text::CharIndex) -> usize {
        let inserted = self.text.insert_text(text, at);
        let mut runs = self.styles.borrow_mut();
        let style = self
            .replacement_style
            .take()
            .filter(|(start, _)| *start == at.0)
            .map_or_else(
                || PitchDeckTextRun::style_at(&runs, at.0.saturating_sub(1)),
                |(_, style)| style,
            );
        PitchDeckTextRun::replace(&mut runs, at.0..at.0, inserted, style);
        inserted
    }

    fn delete_char_range(&mut self, range: Range<egui::text::CharIndex>) {
        let mut runs = self.styles.borrow_mut();
        if range.start < range.end {
            let style = PitchDeckTextRun::style_at(&runs, range.start.0);
            self.replacement_style = Some((range.start.0, style));
            PitchDeckTextRun::replace(&mut runs, range.start.0..range.end.0, 0, style);
        }
        self.text.delete_char_range(range);
    }

    fn type_id(&self) -> std::any::TypeId {
        std::any::TypeId::of::<CanvasText<'static>>()
    }
}

impl ScriptApp {
    fn deck_format_target(&self) -> Option<(&TextSelection, &PitchDeckSlide)> {
        if self.pitch_deck_state.sorter
            || self.pitch_deck_state.presenting
            || matches!(self.view, View::Home | View::Projects)
        {
            return None;
        }
        let selection = self.pitch_deck_state.text_selection.as_ref()?;
        let deck = self.session.document.pitch_deck.as_ref()?;
        let slide = &deck.slides[self.pitch_deck_state.selected_index(&deck.slides)?];
        let (text, _) = slide.styled_text(selection.field)?;
        (slide.id == selection.slide
            && selection.range.start < selection.range.end
            && selection.range.end <= text.chars().count())
        .then_some((selection, slide))
    }

    fn deck_bullet_target(&self) -> Option<DeckBulletTarget<'_>> {
        if self.pitch_deck_state.sorter
            || self.pitch_deck_state.presenting
            || matches!(self.view, View::Home | View::Projects)
        {
            return None;
        }
        let deck = self.session.document.pitch_deck.as_ref()?;
        let slide = &deck.slides[self.pitch_deck_state.selected_index(&deck.slides)?];
        if let Some(selection) = self.pitch_deck_state.text_selection.as_ref() {
            let (text, styles) = slide.styled_text(selection.field)?;
            if slide.id == selection.slide
                && selection.range.start <= selection.range.end
                && selection.range.end <= text.chars().count()
            {
                return Some(DeckBulletTarget {
                    slide,
                    field: selection.field,
                    range: selection.range.clone(),
                    text,
                    styles,
                    selected_object: None,
                });
            }
        }

        let object_id = self.pitch_deck_state.active_object?;
        let object = slide.object(object_id)?;
        (object.kind == PitchDeckObjectKind::TextBox).then_some(DeckBulletTarget {
            slide,
            field: PitchDeckTextField::Object(object_id),
            range: 0..object.text.chars().count(),
            text: &object.text,
            styles: &object.styles,
            selected_object: Some(object_id),
        })
    }

    pub(crate) fn can_format_deck_text(&self) -> bool {
        self.deck_format_target().is_some()
    }

    pub(super) fn pitch_deck_format_toolbar(&mut self, ui: &mut egui::Ui, group: Rect, step: f32) {
        let palette = self.palette();
        self.pitch_deck_state.format_toolbar = Some(group);
        for (i, (format, icon, label)) in BUTTONS.into_iter().enumerate() {
            let rect = Rect::from_min_size(
                group.min + vec2(i as f32 * step, 0.0),
                vec2(32.0, group.height()),
            );
            let target = self.deck_format_target();
            let enabled = target.is_some();
            let active = target.is_some_and(|(selection, slide)| {
                slide
                    .styled_text(selection.field)
                    .is_some_and(|(_, runs)| fully_marked(runs, &selection.range, format))
            });
            let response = ui
                .add_enabled_ui(enabled, |ui| {
                    workspace_toolbar_btn(ui, rect, label, palette, active)
                })
                .inner;
            self.control_rects
                .insert(format!("Pitch Deck {label}"), rect);
            draw_formatting_icon(
                ui,
                &response,
                Rect::from_center_size(rect.center(), Vec2::splat(MAIN_TOOLBAR_FORMAT_ICON_SIZE)),
                icon,
                self.toolbar_icon_tint(
                    Palette {
                        ink: if active { palette.accent } else { palette.ink },
                        ..palette
                    },
                    enabled && ui.is_enabled(),
                ),
                active,
            );
            if response.clicked() {
                self.format_deck_selection(ui.ctx(), format);
            }
            response
                .on_hover_text(label)
                .on_disabled_hover_text(format!("{label} · Select slide text"));
        }

        let rect = Rect::from_min_size(
            group.min + vec2(BUTTONS.len() as f32 * step, 0.0),
            vec2(32.0, group.height()),
        );
        let target = self.deck_bullet_target();
        let enabled = target.is_some();
        let active = target
            .as_ref()
            .is_some_and(|target| selection_has_bullets(target.text, &target.range));
        let selected_marker = target
            .as_ref()
            .and_then(|target| selected_bullet_style(target.text, &target.range));
        let bullets =
            self.workspace_toolbar_button(ui, rect, "Bullets", Icon::OutlineList, enabled, active);
        self.control_rects.insert("Pitch Deck Bullets".into(), rect);
        let popup = egui::Popup::menu(&bullets).show(|ui| {
            ui.strong("Bullet style");
            for (label, marker) in BULLET_STYLES {
                if ui
                    .selectable_label(selected_marker == Some(marker), label)
                    .clicked()
                {
                    self.format_deck_bullets(ui.ctx(), Some(marker));
                    ui.close();
                }
            }
            ui.separator();
            if ui
                .selectable_label(selected_marker.is_none(), "No bullets")
                .clicked()
            {
                self.format_deck_bullets(ui.ctx(), None);
                ui.close();
            }
        });
        self.pitch_deck_state.format_popup = popup.map(|popup| popup.response.rect);
        bullets
            .on_hover_text("Bullets")
            .on_disabled_hover_text("Bullets · Select slide text");
    }

    pub(crate) fn format_deck_selection(&mut self, ctx: &egui::Context, format: FormatAction) {
        let Some((selection, slide)) = self.deck_format_target() else {
            return;
        };
        let Some((text, styles)) = slide.styled_text(selection.field) else {
            return;
        };
        let mut range = selection.range.clone();
        let (text, styles) = if format == FormatAction::ChangeCase {
            change_case(text, styles, &mut range)
        } else {
            (text.to_owned(), toggle_style(text, styles, &range, format))
        };
        let edit = PitchDeckEdit::SetStyledText {
            slide: slide.id,
            field: selection.field,
            text,
            styles,
        };
        let generation = self.session.generation;
        self.session.end_typing_group();
        self.deck_edit(edit);
        self.session.end_typing_group();
        if let Some(selection) = &mut self.pitch_deck_state.text_selection {
            if generation != self.session.generation {
                selection.range = range;
            }
            // The canvas must finish processing the outside click before it can regain focus.
            self.pitch_deck_state.restore_text_selection = true;
            ctx.request_repaint();
        }
    }

    fn format_deck_bullets(&mut self, ctx: &egui::Context, requested: Option<&'static str>) {
        let Some(target) = self.deck_bullet_target() else {
            return;
        };

        let slide_id = target.slide.id;
        let field = target.field;
        let original_range = target.range.clone();
        let text = target.text.to_owned();
        let styles = target.styles.to_vec();
        let selected_object = target.selected_object;
        let old_text: Vec<char> = text.chars().collect();
        let lines = selected_lines(&text, &original_range);
        if lines.is_empty() {
            return;
        }
        let all_match = requested.is_some_and(|marker| {
            lines
                .iter()
                .all(|&(start, end)| line_marker(&old_text, start, end) == Some(marker))
        });
        let replacement = if requested.is_none() || all_match {
            None
        } else {
            requested
        };

        let mut edits = Vec::new();
        for (start, end) in lines {
            let old_marker = line_marker(&old_text, start, end);
            if old_marker == replacement {
                continue;
            }
            let old_len = old_marker.map_or(0, |marker| marker.chars().count());
            edits.push(BulletPrefixEdit {
                start,
                end: start + old_len,
                replacement: replacement.unwrap_or("").chars().collect(),
            });
        }
        if edits.is_empty() {
            return;
        }

        let mut new_text = old_text;
        let mut char_styles = vec![TextStyle::default(); text.chars().count()];
        for run in &styles {
            char_styles[run.start..run.end].fill(run.style);
        }
        for edit in edits.iter().rev() {
            new_text.splice(edit.start..edit.end, edit.replacement.iter().copied());
            char_styles.splice(
                edit.start..edit.end,
                std::iter::repeat(TextStyle::default()).take(edit.replacement.len()),
            );
        }

        let mut new_styles = Vec::new();
        let mut start = 0;
        for group in char_styles.chunk_by(|a, b| a == b) {
            let end = start + group.len();
            PitchDeckTextRun::push(&mut new_styles, start, end, group[0]);
            start = end;
        }
        let new_text: String = new_text.into_iter().collect();
        let mut range = original_range;
        range.start = map_bullet_index(range.start, &edits);
        range.end = map_bullet_index(range.end, &edits);

        let edit = PitchDeckEdit::SetStyledText {
            slide: slide_id,
            field,
            text: new_text,
            styles: new_styles,
        };
        let generation = self.session.generation;
        self.session.end_typing_group();
        self.deck_edit(edit);
        self.session.end_typing_group();
        if let Some(object) = selected_object {
            self.pitch_deck_state.edit_object_text(object);
            ctx.request_repaint();
        } else if let Some(selection) = &mut self.pitch_deck_state.text_selection {
            if generation != self.session.generation {
                selection.range = range;
            }
            self.pitch_deck_state.restore_text_selection = true;
            ctx.request_repaint();
        }
    }
}

struct DeckBulletTarget<'a> {
    slide: &'a PitchDeckSlide,
    field: PitchDeckTextField,
    range: Range<usize>,
    text: &'a str,
    styles: &'a [PitchDeckTextRun],
    selected_object: Option<Id>,
}

struct BulletPrefixEdit {
    start: usize,
    end: usize,
    replacement: Vec<char>,
}

fn selected_lines(text: &str, range: &Range<usize>) -> Vec<(usize, usize)> {
    let chars: Vec<char> = text.chars().collect();
    let mut lines = Vec::new();
    let mut start = 0;
    for index in 0..=chars.len() {
        if index == chars.len() || chars[index] == '\n' {
            let paragraph_end = if index < chars.len() {
                index + 1
            } else {
                index
            };
            let contains_caret = range.is_empty()
                && start <= range.start
                && (range.start < paragraph_end
                    || (index == chars.len() && range.start == paragraph_end));
            if contains_caret || (start < range.end && paragraph_end > range.start) {
                lines.push((start, index));
            }
            start = index + 1;
        }
    }
    lines
}

fn line_marker(chars: &[char], start: usize, end: usize) -> Option<&'static str> {
    BULLET_STYLES
        .iter()
        .map(|(_, marker)| *marker)
        .chain(["- ", "* "])
        .find(|marker| {
            let marker: Vec<char> = marker.chars().collect();
            start + marker.len() <= end && chars[start..start + marker.len()] == marker[..]
        })
}

fn selection_has_bullets(text: &str, range: &Range<usize>) -> bool {
    let chars: Vec<char> = text.chars().collect();
    let lines = selected_lines(text, range);
    !lines.is_empty()
        && lines
            .iter()
            .all(|&(start, end)| line_marker(&chars, start, end).is_some())
}

fn selected_bullet_style(text: &str, range: &Range<usize>) -> Option<&'static str> {
    let chars: Vec<char> = text.chars().collect();
    let lines = selected_lines(text, range);
    let first = lines
        .first()
        .and_then(|&(start, end)| line_marker(&chars, start, end))?;
    lines
        .iter()
        .all(|&(start, end)| line_marker(&chars, start, end) == Some(first))
        .then_some(first)
}

fn map_bullet_index(index: usize, edits: &[BulletPrefixEdit]) -> usize {
    let mut offset = 0isize;
    for edit in edits {
        if index < edit.start {
            break;
        }
        if index <= edit.end {
            return (edit.start as isize + offset + edit.replacement.len() as isize) as usize;
        }
        offset += edit.replacement.len() as isize - (edit.end - edit.start) as isize;
    }
    (index as isize + offset) as usize
}

fn mark(style: &mut TextStyle, format: FormatAction) -> Option<&mut bool> {
    match format {
        FormatAction::Bold => Some(&mut style.bold),
        FormatAction::Italic => Some(&mut style.italic),
        FormatAction::Underline => Some(&mut style.underline),
        FormatAction::Strikethrough => Some(&mut style.strikethrough),
        FormatAction::ChangeCase => None,
    }
}

fn fully_marked(runs: &[PitchDeckTextRun], range: &Range<usize>, format: FormatAction) -> bool {
    let mut covered = range.start;
    for run in runs.iter().skip_while(|run| run.end <= range.start) {
        let mut style = run.style;
        if run.start > covered || !mark(&mut style, format).is_some_and(|flag| *flag) {
            return false;
        }
        covered = run.end;
        if covered >= range.end {
            return true;
        }
    }
    false
}

fn toggle_style(
    text: &str,
    runs: &[PitchDeckTextRun],
    range: &Range<usize>,
    format: FormatAction,
) -> Vec<PitchDeckTextRun> {
    let mut styles = vec![TextStyle::default(); text.chars().count()];
    for run in runs {
        styles[run.start..run.end].fill(run.style);
    }
    let enable = !fully_marked(runs, range, format);
    for style in &mut styles[range.clone()] {
        if let Some(flag) = mark(style, format) {
            *flag = enable;
        }
    }
    let mut result = Vec::new();
    let mut start = 0;
    for group in styles.chunk_by(|a, b| a == b) {
        let end = start + group.len();
        PitchDeckTextRun::push(&mut result, start, end, group[0]);
        start = end;
    }
    result
}

fn change_case(
    text: &str,
    runs: &[PitchDeckTextRun],
    range: &mut Range<usize>,
) -> (String, Vec<PitchDeckTextRun>) {
    let (changed, _, new_end) = crate::writing::toggle_selection_case(text, range.start, range.end);
    if runs.is_empty() || changed == text {
        range.end = new_end;
        return (changed, runs.to_vec());
    }
    // Case conversion can expand a character (ß becomes SS). Map each styled
    // boundary so marks on either side of the conversion stay attached.
    let count = range.len();
    let chars = || text.chars().skip(range.start).take(count);
    let lower = chars().any(char::is_alphabetic)
        && chars()
            .filter(|ch| ch.is_alphabetic())
            .all(char::is_uppercase);
    let mut offsets = Vec::with_capacity(count + 1);
    offsets.push(range.start);
    let mut offset = range.start;
    for ch in chars() {
        offset += if lower {
            ch.to_lowercase().count()
        } else {
            ch.to_uppercase().count()
        };
        offsets.push(offset);
    }
    let rebase = |index: usize| {
        if index < range.start {
            index
        } else if index <= range.end {
            offsets[index - range.start]
        } else {
            new_end + index - range.end
        }
    };
    let mut styles = Vec::with_capacity(runs.len());
    for run in runs {
        PitchDeckTextRun::push(&mut styles, rebase(run.start), rebase(run.end), run.style);
    }
    range.end = new_end;
    (changed, styles)
}
