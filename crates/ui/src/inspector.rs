//! Context-aware Inspector side panel adapting to Document, Index Cards, Beat Board, and Scene Mapping modes.
use crate::icons::Icon;
use crate::*;
use egui::{
    Align2, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Vec2,
};
use scrupulous_studio_doc::{Color, Element, Gender, Scene, SceneMapping, SceneProduction};
use scrupulous_studio_engine::diff::compare_version_with_document;

const INSPECTOR_COLORS: [(&str, Color); 14] = [
    ("None", Color(255, 255, 255)),
    ("Pink", Color(221, 156, 221)),
    ("Red", Color(231, 92, 119)),
    ("Orange", Color(244, 171, 96)),
    ("Yellow", Color(233, 207, 109)),
    ("Olive", Color(143, 150, 26)),
    ("Green", Color(148, 193, 107)),
    ("Turquoise", Color(136, 200, 184)),
    ("Blue", Color(101, 167, 231)),
    ("Slate", Color(158, 175, 216)),
    ("Purple", Color(175, 151, 228)),
    ("Brown", Color(177, 140, 129)),
    ("Gray", Color(192, 192, 192)),
    ("Black", Color(45, 45, 45)),
];

#[derive(Clone, Copy)]
enum NovelPreset {
    Reading,
    Manuscript,
    Compact,
}

fn apply_novel_preset(
    definitions: &mut [scrupulous_studio_doc::ElementDefinition],
    preset: NovelPreset,
) {
    let (size, spacing, indent, left, right, alignment, chapter_size, chapter_space) = match preset
    {
        NovelPreset::Reading => (
            12.5,
            1.25,
            0.3,
            1.0,
            7.5,
            scrupulous_studio_doc::TitleAlignment::Justify,
            18.0,
            3.0,
        ),
        NovelPreset::Manuscript => (
            12.0,
            2.0,
            0.5,
            1.0,
            7.5,
            scrupulous_studio_doc::TitleAlignment::Left,
            14.0,
            3.0,
        ),
        NovelPreset::Compact => (
            11.0,
            1.1,
            0.3,
            0.75,
            7.75,
            scrupulous_studio_doc::TitleAlignment::Justify,
            16.0,
            2.0,
        ),
    };

    for definition in definitions {
        match definition.name.as_str() {
            "Body Text" => {
                definition.font_size = size;
                definition.spacing = spacing;
                definition.first_line_indent = indent;
                definition.left = left;
                definition.right = right;
                definition.alignment = alignment;
            }
            "First Paragraph" => {
                definition.font_size = size;
                definition.spacing = spacing;
                definition.first_line_indent = 0.0;
                definition.left = left;
                definition.right = right;
                definition.alignment = alignment;
            }
            "Chapter Title" => {
                definition.font_size = chapter_size;
                definition.space_before = chapter_space;
                definition.alignment = scrupulous_studio_doc::TitleAlignment::Center;
                definition.start_new_page = true;
            }
            "Part Heading" => {
                definition.font_size = chapter_size + 4.0;
                definition.space_before = chapter_space + 1.0;
                definition.alignment = scrupulous_studio_doc::TitleAlignment::Center;
                definition.start_new_page = true;
            }
            _ => {}
        }
    }
}

fn roman_numeral(value: usize) -> String {
    let mut remaining = value;
    let mut output = String::new();
    for (number, numeral) in [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ] {
        while remaining >= number {
            output.push_str(numeral);
            remaining -= number;
        }
    }
    output
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InspectorMode {
    Document,
    IndexCards,
    BeatBoard,
    SceneMapping,
    TranscriptionLibrary,
}

impl InspectorMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Document => "DOCUMENT",
            Self::IndexCards => "INDEX CARDS",
            Self::BeatBoard => "BEAT BOARD",
            Self::SceneMapping => "SCENE MAPPING",
            Self::TranscriptionLibrary => "TRANSCRIPTION LIBRARY",
        }
    }

    pub(crate) fn tabs(self) -> Vec<(Icon, &'static str)> {
        match self {
            Self::Document => [
                (Icon::OutlineList, "Navigator"),
                (Icon::Cards, "Revision History"),
                (Icon::Open, "Scene & Production"),
                (Icon::Documents, "Cast & Dialogue"),
                (Icon::ProjectFile, "Storage Bins"),
            ]
            .into(),
            Self::IndexCards => [
                (Icon::Cards, "Selected Card"),
                (Icon::OutlineList, "Deck Navigator"),
                (Icon::Stats, "Deck Stats"),
                (Icon::Open, "Card Production"),
                (Icon::Documents, "Deck Layout"),
            ]
            .into(),
            Self::BeatBoard => [
                (Icon::Board, "Selected Beat"),
                (Icon::OutlineList, "Beat List"),
                (Icon::Stats, "Board Stats"),
                (Icon::Documents, "Board Layout"),
            ]
            .into(),
            Self::TranscriptionLibrary => Vec::new(),
            Self::SceneMapping => [
                (Icon::Stats, "Mapping Stats"),
                (Icon::Open, "Scene Characters"),
                (Icon::Documents, "Map Layout"),
            ]
            .into(),
        }
    }
}

// =============================================================================
// REUSABLE UNIFIED INSPECTOR DESIGN SYSTEM HELPERS
// =============================================================================

// The Themes preview uses these painters without mounting interactive Inspector controls.
pub(crate) fn paint_inspector_tab(
    painter: &egui::Painter,
    rect: Rect,
    icon: Icon,
    palette: theme::Palette,
    selected: bool,
    hovered: bool,
) {
    let scale = rect.height() / 38.0;
    let ink = if selected {
        palette.accent
    } else if hovered {
        painter.rect_filled(rect.shrink(4.0), 0, palette.ink.gamma_multiply(0.05));
        palette.ink
    } else {
        palette.muted
    };
    icons::draw(
        painter,
        Rect::from_center_size(
            rect.center() - Vec2::new(0.0, 2.5 * scale),
            Vec2::splat(16.0 * scale),
        ),
        icon,
        ink,
        palette.chrome,
    );
    if selected {
        painter.circle_filled(
            rect.center_bottom() - Vec2::new(0.0, 5.5 * scale),
            2.4 * scale,
            palette.accent,
        );
    }
}

pub(crate) fn paint_inspector_banner(
    painter: &egui::Painter,
    rect: Rect,
    palette: theme::Palette,
    dark: bool,
    mode: &str,
    tab: &str,
) {
    let inset = Vec2::new(12.0 * rect.height() / 26.0, 0.0);
    painter.rect_filled(
        rect,
        0,
        palette.lane.gamma_multiply(if dark { 0.55 } else { 0.7 }),
    );
    painter.text(
        rect.left_center() + inset,
        Align2::LEFT_CENTER,
        mode,
        FontId::proportional(9.0),
        palette.accent,
    );
    painter.text(
        rect.right_center() - inset,
        Align2::RIGHT_CENTER,
        tab,
        FontId::proportional(10.0),
        palette.muted,
    );
    painter.hline(
        rect.x_range(),
        rect.bottom(),
        Stroke::new(1.0, palette.line),
    );
}

pub(crate) fn navigator_row_frame(
    palette: theme::Palette,
    dark: bool,
    current: bool,
) -> egui::Frame {
    if current {
        egui::Frame::NONE
            .fill(
                palette
                    .accent
                    .gamma_multiply(if dark { 0.22 } else { 0.14 }),
            )
            .stroke(Stroke::new(1.2, palette.accent))
    } else {
        egui::Frame::NONE
            .fill(palette.lane.gamma_multiply(0.5))
            .stroke(Stroke::new(0.6, palette.line))
    }
}

pub(crate) fn paint_progress_ring(
    painter: &egui::Painter,
    center: Pos2,
    radius: f32,
    thickness: f32,
    progress: f32,
    track_color: Color32,
    fill_color: Color32,
) {
    let clamped = progress.clamp(0.0, 1.0);
    if clamped == 1.0 {
        painter.circle_stroke(center, radius, Stroke::new(thickness, fill_color));
        return;
    }
    painter.circle_stroke(center, radius, Stroke::new(thickness, track_color));
    if clamped <= 0.001 {
        return;
    }
    // Circle strokes extend outwards, while open paths are centered on their points.
    let arc_radius = radius + thickness / 2.0;
    let segments = ((clamped * 64.0).ceil() as usize).max(4);
    let start_angle = -std::f32::consts::FRAC_PI_2;
    let sweep = std::f32::consts::TAU * clamped;
    let pts: Vec<Pos2> = (0..=segments)
        .map(|i| {
            let a = start_angle + sweep * (i as f32 / segments as f32);
            Pos2::new(
                center.x + arc_radius * a.cos(),
                center.y + arc_radius * a.sin(),
            )
        })
        .collect();
    painter.add(Shape::line(pts, Stroke::new(thickness, fill_color)));
}

/// Section header with consistent typography, optional counter pill, and full-width hairline divider.
pub(crate) fn section_header(
    ui: &mut egui::Ui,
    title: &str,
    badge: Option<&str>,
    palette: theme::Palette,
    accent: Color32,
) {
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title.to_uppercase())
                .size(10.5)
                .strong()
                .color(palette.ink),
        );
        if let Some(b) = badge {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                egui::Frame::NONE
                    .fill(accent.gamma_multiply(0.16))
                    .corner_radius(0)
                    .inner_margin(egui::Margin::symmetric(5, 2))
                    .show(ui, |ui| {
                        ui.label(RichText::new(b).size(9.0).strong().color(accent));
                    });
            });
        }
    });
    ui.add_space(3.0);
    let line_rect = Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), 1.0));
    ui.painter().line_segment(
        [line_rect.left_top(), line_rect.right_top()],
        Stroke::new(1.0, palette.line),
    );
    ui.add_space(6.0);
}

/// Symmetrical 2-column stat card row where each card has identical width, height, and typography.
pub(crate) fn stat_grid_row(
    ui: &mut egui::Ui,
    left_label: &str,
    left_value: &str,
    right_label: &str,
    right_value: &str,
    palette: theme::Palette,
    accent: Color32,
) {
    let avail = ui.available_width();
    let col_w = ((avail - 8.0) * 0.5).floor().max(40.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for (label, value) in [(left_label, left_value), (right_label, right_value)] {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(col_w, 48.0), Sense::hover());
            ui.painter()
                .rect_filled(rect, CornerRadius::ZERO, palette.lane.gamma_multiply(0.55));
            ui.painter().rect_stroke(
                rect,
                CornerRadius::ZERO,
                Stroke::new(1.0, palette.line),
                StrokeKind::Inside,
            );
            // Label
            ui.painter().text(
                Pos2::new(rect.left() + 10.0, rect.top() + 14.0),
                Align2::LEFT_CENTER,
                label.to_uppercase(),
                FontId::proportional(9.0),
                palette.muted,
            );
            // Value
            ui.painter().text(
                Pos2::new(rect.left() + 10.0, rect.bottom() - 15.0),
                Align2::LEFT_CENTER,
                value,
                FontId::proportional(15.5),
                accent,
            );
        }
    });
    ui.add_space(6.0);
}

/// Symmetrical form row for single-line text edits. Aligns label at 76px and input fills remainder.
fn form_row_text(
    ui: &mut egui::Ui,
    label: &str,
    text: &mut String,
    hint: &str,
    palette: theme::Palette,
) -> egui::Response {
    let avail = ui.available_width();
    let label_w = 76.0;
    let input_w = (avail - label_w - 6.0).max(60.0);
    let resp = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.allocate_ui_with_layout(
                Vec2::new(label_w, 24.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(RichText::new(label).size(10.5).color(palette.muted));
                },
            );
            ui.add(
                egui::TextEdit::singleline(text)
                    .hint_text(hint)
                    .font(FontId::proportional(11.0))
                    .desired_width(input_w),
            )
        })
        .inner;
    ui.add_space(4.0);
    resp
}

/// Full-width segmented pill control with even column distribution.
#[allow(clippy::too_many_arguments)]
fn segmented_selector<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    options: &[(&str, T)],
    selected: &mut T,
    palette: theme::Palette,
    accent: Color32,
    id_salt: &str,
    control_rects: &mut crate::ControlRects,
    key_prefix: Option<&str>,
) -> bool {
    let mut changed = false;
    let avail = ui.available_width();
    let n = options.len();
    if n == 0 {
        return false;
    }
    let seg_w = (avail / n as f32).floor();
    let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(avail, 26.0), Sense::hover());
    ui.painter().rect_filled(
        bar_rect,
        CornerRadius::ZERO,
        palette.lane.gamma_multiply(0.65),
    );
    ui.painter().rect_stroke(
        bar_rect,
        CornerRadius::ZERO,
        Stroke::new(1.0, palette.line),
        StrokeKind::Inside,
    );

    for (idx, (label, val)) in options.iter().enumerate() {
        let is_selected = *selected == *val;
        let left = bar_rect.left() + idx as f32 * seg_w;
        let right = if idx + 1 == n {
            bar_rect.right()
        } else {
            left + seg_w
        };
        let seg_rect = Rect::from_min_max(
            Pos2::new(left, bar_rect.top()),
            Pos2::new(right, bar_rect.bottom()),
        );
        let resp = ui.interact(
            seg_rect,
            egui::Id::unique(("inspector-seg", id_salt, idx)),
            Sense::click(),
        );
        if let Some(prefix) = key_prefix {
            control_rects.insert(format!("{prefix} {label}"), seg_rect);
        }
        if is_selected {
            ui.painter()
                .rect_filled(seg_rect.shrink(1.0), CornerRadius::ZERO, accent);
        } else if resp.hovered() {
            ui.painter().rect_filled(
                seg_rect.shrink(1.0),
                CornerRadius::ZERO,
                palette.ink.gamma_multiply(0.08),
            );
        }
        let text_color = if is_selected {
            palette.on_accent(accent)
        } else if resp.hovered() {
            palette.ink
        } else {
            palette.muted
        };
        ui.painter().text(
            seg_rect.center(),
            Align2::CENTER_CENTER,
            *label,
            FontId::proportional(10.0),
            text_color,
        );
        if resp.clicked() && !is_selected {
            *selected = *val;
            changed = true;
        }
    }
    ui.add_space(4.0);
    changed
}

/// Symmetrical 2-column split action buttons.
fn dual_action_buttons(
    ui: &mut egui::Ui,
    left_label: &str,
    right_label: &str,
    palette: theme::Palette,
) -> (egui::Response, egui::Response) {
    let avail = ui.available_width();
    let col_w = ((avail - 8.0) * 0.5).floor().max(40.0);
    let (left, right) = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let left = ui.add_sized(
                Vec2::new(col_w, 28.0),
                egui::Button::new(RichText::new(left_label).size(11.0).color(palette.ink))
                    .corner_radius(0),
            );
            let right = ui.add_sized(
                Vec2::new(col_w, 28.0),
                egui::Button::new(RichText::new(right_label).size(11.0).color(palette.ink))
                    .corner_radius(0),
            );
            (left, right)
        })
        .inner;
    ui.add_space(4.0);
    (left, right)
}

/// Primary full-width action button.
fn primary_action_button(
    ui: &mut egui::Ui,
    label: &str,
    accent: Color32,
    palette: theme::Palette,
) -> egui::Response {
    let r = ui.add_sized(
        Vec2::new(ui.available_width(), 28.0),
        egui::Button::new(
            RichText::new(label)
                .size(11.5)
                .strong()
                .color(palette.on_accent(accent)),
        )
        .fill(accent)
        .corner_radius(0),
    );
    ui.add_space(4.0);
    r
}

/// Empty state presentation card.
fn empty_state(ui: &mut egui::Ui, title: &str, subtitle: &str, palette: theme::Palette) {
    egui::Frame::NONE
        .fill(palette.lane.gamma_multiply(0.45))
        .corner_radius(0)
        .inner_margin(12)
        .stroke(Stroke::new(1.0, palette.line))
        .show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(4.0);
                ui.label(RichText::new(title).size(11.5).strong().color(palette.ink));
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(RichText::new(subtitle).size(10.5).color(palette.muted))
                        .wrap_mode(egui::TextWrapMode::Wrap),
                );
                ui.add_space(4.0);
            });
        });
}

#[allow(dead_code)]
fn format_reading_time(pages: usize) -> String {
    let mins = pages.max(1);
    if mins >= 60 {
        let h = mins / 60;
        let m = mins % 60;
        if m == 0 {
            format!("{h}h")
        } else {
            format!("{h}h {m}m")
        }
    } else {
        format!("{mins}m")
    }
}

pub(crate) fn format_count(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out.chars().rev().collect()
}

fn middle_ellipsize(ui: &egui::Ui, text: &str, max_width: f32) -> String {
    crate::chrome::middle_ellipsize(ui, text, max_width, 11.0)
}

fn detect_scene_setting(heading: &str) -> Option<&'static str> {
    let upper = heading.trim().to_uppercase();
    if upper.starts_with("INT./EXT.") || upper.starts_with("INT/EXT.") || upper.starts_with("I/E.")
    {
        Some("INT/EXT")
    } else if upper.starts_with("INT.") || upper.starts_with("INT ") {
        Some("INT")
    } else if upper.starts_with("EXT.") || upper.starts_with("EXT ") {
        Some("EXT")
    } else {
        None
    }
}

fn detect_scene_time(heading: &str) -> Option<&'static str> {
    let upper = heading.trim().to_uppercase();
    for t in [
        "DAY",
        "NIGHT",
        "DUSK",
        "DAWN",
        "EVENING",
        "MORNING",
        "AFTERNOON",
        "CONTINUOUS",
        "LATER",
        "MOMENTS LATER",
        "SAME TIME",
    ] {
        if upper.ends_with(t)
            || upper.contains(&format!(" - {t}"))
            || upper.contains(&format!(" – {t}"))
        {
            return Some(t);
        }
    }
    None
}

/// Evenly distributed 14-color swatches spanning 100% of available width.
fn color_swatch_picker(
    ui: &mut egui::Ui,
    current: Color,
    id_salt: &str,
    control_rects: &mut crate::ControlRects,
) -> Option<Color> {
    let mut chosen = None;
    let avail = ui.available_width();
    let cols = 7;
    let slot_w = avail / cols as f32;
    let swatch_size = 20.0;
    for (row_idx, row) in INSPECTOR_COLORS.chunks(cols).enumerate() {
        let (row_rect, _) = ui.allocate_exact_size(Vec2::new(avail, 26.0), Sense::hover());
        for (col_idx, (name, c)) in row.iter().enumerate() {
            let center = Pos2::new(
                row_rect.left() + col_idx as f32 * slot_w + slot_w * 0.5,
                row_rect.center().y,
            );
            let r = Rect::from_center_size(center, Vec2::splat(swatch_size));
            let response = ui.interact(
                r,
                egui::Id::unique(("inspector-color", id_salt, row_idx, *name)),
                Sense::click(),
            );
            control_rects.insert(format!("Inspector Color {name}"), r);
            let fill = color(*c);
            ui.painter().circle_filled(center, 7.5, fill);
            ui.painter()
                .circle_stroke(center, 7.5, Stroke::new(0.8, Color32::from_gray(140)));
            if current == *c || (*name == "None" && current == Color::default()) {
                ui.painter()
                    .circle_stroke(center, 9.5, Stroke::new(1.6, TEAL));
            }
            if response.clicked() {
                chosen = Some(*c);
            }
            response.on_hover_text(*name);
        }
        ui.add_space(2.0);
    }
    chosen
}

#[derive(Clone)]
pub struct InspectorCache {
    pub(crate) generation: u64,
    pub(crate) doc_id: Id,
    pub(crate) document_kind: scrupulous_studio_doc::DocumentKind,
    pub(crate) scenes: std::sync::Arc<Vec<Scene>>,
    pub(crate) chapters: std::sync::Arc<Vec<Scene>>,
    pub(crate) characters:
        std::sync::Arc<std::collections::BTreeMap<String, scrupulous_studio_doc::CharacterStats>>,
    #[allow(dead_code)]
    pub(crate) word_count: usize,
    pub(crate) total_pages: usize,
    pub(crate) paragraph_pages: std::sync::Arc<std::collections::BTreeMap<Id, usize>>,
}

// =============================================================================
// SCRIPTAPP INSPECTOR IMPLEMENTATION
// =============================================================================

impl ScriptApp {
    pub(crate) fn inspector_accent(&self) -> Color32 {
        self.palette().accent
    }

    pub(crate) fn inspector_data(&mut self) -> InspectorCache {
        let is_valid = self.inspector_cache.as_ref().is_some_and(|c| {
            c.generation == self.session.generation
                && c.doc_id == self.active_document
                && c.document_kind == self.session.document.kind
                && c.total_pages == self.session.layout.pages.len()
        });
        if is_valid && let Some(c) = &self.inspector_cache {
            return c.clone();
        }
        self.rebuild_inspector_cache()
    }

    fn rebuild_inspector_cache(&mut self) -> InspectorCache {
        let scenes = std::sync::Arc::new(self.session.document.scenes());
        let chapters = if self.session.document.kind.is_novel() {
            std::sync::Arc::new(self.session.document.index_cards())
        } else {
            std::sync::Arc::default()
        };
        let characters = std::sync::Arc::new(self.session.document.characters());
        let word_count = self.session.document.word_count();
        let total_pages = self.session.layout.pages.len().max(1);
        let mut paragraph_pages = std::collections::BTreeMap::new();
        for page in &self.session.layout.pages {
            for line in &page.lines {
                paragraph_pages.entry(line.paragraph).or_insert(page.number);
            }
        }
        let cache = InspectorCache {
            generation: self.session.generation,
            doc_id: self.active_document,
            document_kind: self.session.document.kind,
            scenes,
            chapters,
            characters,
            word_count,
            total_pages,
            paragraph_pages: std::sync::Arc::new(paragraph_pages),
        };
        self.inspector_cache = Some(cache.clone());
        cache
    }

    pub fn inspector_mode(&self) -> Option<InspectorMode> {
        if self.view == View::TranscriptionLibrary {
            return Some(InspectorMode::TranscriptionLibrary);
        }
        if !self.has_document() || self.hide_writing_panels() {
            return None;
        }
        match self.view {
            View::Writing | View::Pages => Some(InspectorMode::Document),
            View::Cards => Some(InspectorMode::IndexCards),
            View::Board => Some(InspectorMode::BeatBoard),
            View::SceneMapping => Some(InspectorMode::SceneMapping),
            _ => None,
        }
    }

    pub(crate) fn inspector_visible(&self) -> bool {
        self.inspector_is_shown() && self.inspector_mode().is_some()
    }

    #[allow(dead_code)]
    fn selected_text_counts(&self, ctx: &egui::Context) -> (usize, usize) {
        if self.all_selected {
            let words = self.session.document.word_count();
            let chars = self
                .session
                .document
                .paragraphs
                .iter()
                .filter(|p| p.kind.is_printed() && !p.omitted)
                .map(|p| p.text.chars().count())
                .sum();
            return (words, chars);
        }
        if let Some((id, a, b)) = self.selected_char_range(ctx)
            && let Some(p) = self.session.document.paragraph(id)
        {
            let chars_vec: Vec<char> = p.text.chars().collect();
            let start = a.min(chars_vec.len());
            let end = b.min(chars_vec.len());
            if start < end {
                let slice: String = chars_vec[start..end].iter().collect();
                let words = slice.split_whitespace().count();
                let chars = end - start;
                return (words, chars);
            }
        }
        (0, 0)
    }

    pub(crate) fn inspector_is_shown(&self) -> bool {
        if self.view == View::TranscriptionLibrary {
            !self.transcription_library.hide_inspector
        } else {
            self.show_inspector
        }
    }

    pub(crate) fn inspector_panel(&mut self, ui: &mut egui::Ui) {
        let Some(mode) = self.inspector_mode() else {
            return;
        };
        if mode == InspectorMode::TranscriptionLibrary {
            self.transcription_inspector(ui);
            return;
        }
        let palette = self.palette().sidebar();
        palette.apply_sidebar(ui.visuals_mut());
        let accent = palette.accent;
        let novel_document =
            mode == InspectorMode::Document && self.session.document.kind.is_novel();
        let academic_document =
            mode == InspectorMode::Document && self.session.document.kind.is_academic_writing();
        let tabs: Vec<_> = if novel_document {
            [
                (Icon::OutlineList, "Chapters"),
                (Icon::Cards, "Draft History"),
                (Icon::Documents, "Chapter Notes"),
                (Icon::PageView, "Book Format"),
                (Icon::ProjectFile, "Storage Bins"),
            ]
            .into()
        } else if academic_document {
            [
                (Icon::OutlineList, "Sections"),
                (Icon::Cards, "Draft History"),
                (Icon::PageView, "MLA Format"),
                (Icon::ProjectFile, "Storage Bins"),
            ]
            .into()
        } else {
            mode.tabs()
        };
        let panel_label = if novel_document {
            "NOVEL"
        } else if academic_document {
            "ACADEMIC WRITING"
        } else {
            mode.label()
        };
        let active_tab = self.inspector_tab.min(tabs.len().saturating_sub(1));
        self.inspector_tab = active_tab;

        let panel_rect = ui.max_rect();
        self.control_rects
            .insert("Inspector Panel".into(), panel_rect);
        ui.painter().rect_filled(panel_rect, 0, palette.chrome);
        ui.painter().line_segment(
            [panel_rect.left_top(), panel_rect.left_bottom()],
            Stroke::new(1.0, palette.line),
        );

        // 1. Top Icon Tab Bar (5 icons with active glowing dot indicator)
        let tab_bar_h = 38.0;
        let (tab_bar_rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), tab_bar_h), Sense::hover());
        let tab_w = tab_bar_rect.width() / tabs.len() as f32;
        for (idx, (icon, label)) in tabs.iter().enumerate() {
            let item_rect = Rect::from_min_size(
                Pos2::new(tab_bar_rect.left() + idx as f32 * tab_w, tab_bar_rect.top()),
                Vec2::new(tab_w, tab_bar_h),
            );
            let resp = ui.interact(
                item_rect,
                egui::Id::unique(("inspector-tab", idx)),
                Sense::click(),
            );
            self.control_rects
                .insert(format!("Inspector Tab {}", idx + 1), item_rect);
            self.control_rects
                .insert(format!("Inspector {label}"), item_rect);
            paint_inspector_tab(
                ui.painter(),
                item_rect,
                *icon,
                palette,
                idx == active_tab,
                resp.hovered(),
            );
            if resp.clicked() {
                self.inspector_tab = idx;
            }
            resp.on_hover_text(format!("{} · {}", panel_label, label));
        }
        ui.painter().line_segment(
            [tab_bar_rect.left_bottom(), tab_bar_rect.right_bottom()],
            Stroke::new(1.0, palette.line),
        );

        // 2. Mode & Active Tab Context Banner
        let (banner_rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
        paint_inspector_banner(
            ui.painter(),
            banner_rect,
            palette,
            self.dark,
            panel_label,
            tabs[active_tab].1,
        );

        if mode == InspectorMode::Document && active_tab + 1 == tabs.len() {
            self.storage_bins_panel(ui, palette);
            return;
        }

        // Reserve space for the bottom Filter / Action bar (36px)
        let bottom_bar_h = 36.0;
        let body_h = (ui.available_height() - bottom_bar_h).max(60.0);
        let (body_rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), body_h), Sense::hover());
        ui.scope_builder(egui::UiBuilder::new().max_rect(body_rect), |ui| {
            egui::ScrollArea::vertical()
                .id_salt(("inspector-scroll", mode as u8, active_tab))
                .max_height(body_rect.height())
                .auto_shrink([false, false])
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                .show(ui, |ui| {
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::symmetric(12, 10))
                        .show(ui, |ui| match mode {
                            InspectorMode::TranscriptionLibrary => {}
                            InspectorMode::Document => {
                                self.inspector_document_mode(ui, active_tab, palette, accent)
                            }
                            InspectorMode::IndexCards => {
                                self.inspector_cards_mode(ui, active_tab, palette, accent)
                            }
                            InspectorMode::BeatBoard => {
                                self.inspector_board_mode(ui, active_tab, palette, accent)
                            }
                            InspectorMode::SceneMapping => {
                                self.inspector_scene_mapping_mode(ui, active_tab, palette, accent)
                            }
                        });
                });
        });

        self.inspector_bottom_bar(ui, mode, active_tab, palette, accent);
    }

    fn inspector_bottom_bar(
        &mut self,
        ui: &mut egui::Ui,
        mode: InspectorMode,
        active_tab: usize,
        palette: theme::Palette,
        accent: Color32,
    ) {
        let novel = self.session.document.kind.is_novel();
        let academic = self.session.document.kind.is_academic_writing();
        let (bar_rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::hover());
        ui.painter().rect_filled(bar_rect, 0, palette.chrome);
        ui.painter().line_segment(
            [bar_rect.left_top(), bar_rect.right_top()],
            Stroke::new(1.0, palette.line),
        );

        // Right-side action icons (+ button, Eye button, Pop-out button)
        let btn_size = Vec2::splat(24.0);
        let right_btn_rect = Rect::from_center_size(
            Pos2::new(bar_rect.right() - 18.0, bar_rect.center().y),
            btn_size,
        );
        let mid_btn_rect = Rect::from_center_size(
            Pos2::new(bar_rect.right() - 44.0, bar_rect.center().y),
            btn_size,
        );

        // Filter box on the left
        let filter_right = mid_btn_rect.left() - 6.0;
        let filter_rect = Rect::from_min_max(
            Pos2::new(bar_rect.left() + 8.0, bar_rect.center().y - 12.0),
            Pos2::new(
                filter_right.max(bar_rect.left() + 60.0),
                bar_rect.center().y + 12.0,
            ),
        );
        ui.painter().rect_filled(
            filter_rect,
            CornerRadius::ZERO,
            palette
                .lane
                .gamma_multiply(if self.dark { 0.85 } else { 0.75 }),
        );
        ui.painter().rect_stroke(
            filter_rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, palette.line),
            StrokeKind::Inside,
        );

        let edit_rect = filter_rect.shrink2(Vec2::new(8.0, 2.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(edit_rect), |ui| {
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.inspector_filter)
                    .id(egui::Id::unique("inspector-filter-input"))
                    .hint_text("Filter")
                    .font(FontId::proportional(11.5))
                    .frame(egui::Frame::NONE)
                    .desired_width(edit_rect.width() - 18.0),
            );
            self.control_rects
                .insert("Inspector Filter".into(), filter_rect);
            if !self.inspector_filter.is_empty() {
                let clear_rect = Rect::from_center_size(
                    Pos2::new(filter_rect.right() - 11.0, filter_rect.center().y),
                    Vec2::splat(14.0),
                );
                let clear_resp = ui.interact(
                    clear_rect,
                    egui::Id::unique("inspector-filter-clear"),
                    Sense::click(),
                );
                icons::draw(
                    ui.painter(),
                    clear_rect.shrink(2.0),
                    Icon::Close,
                    palette.muted,
                    palette.chrome,
                );
                if clear_resp.clicked() {
                    self.inspector_filter.clear();
                }
                clear_resp.on_hover_text("Clear filter");
            }
            let _ = resp;
        });

        // Middle button: context-sensitive (+ Add or Eye visibility toggle)
        let (mid_icon, mid_active, mid_tooltip) = match (mode, active_tab) {
            (InspectorMode::Document, 0) | (InspectorMode::IndexCards, 1) => (
                Icon::Eye,
                self.inspector_show_omitted,
                if novel {
                    "Show / Hide Omitted Chapters"
                } else if academic {
                    "Show / Hide Omitted Sections"
                } else {
                    "Show / Hide Omitted Scenes"
                },
            ),
            (InspectorMode::BeatBoard, _) => (Icon::Plus, false, "New Beat"),
            (InspectorMode::IndexCards, _) => (
                Icon::Plus,
                false,
                if novel {
                    "Insert New Chapter Card"
                } else if academic {
                    "Insert New Section Card"
                } else {
                    "Insert New Scene Card"
                },
            ),
            _ => (
                Icon::Plus,
                false,
                if novel {
                    "Add a Chapter"
                } else if academic {
                    "Add a Section"
                } else {
                    "Insert New Scene"
                },
            ),
        };

        let mid_resp = ui.interact(
            mid_btn_rect,
            egui::Id::unique("inspector-bottom-mid"),
            Sense::click(),
        );
        self.control_rects
            .insert("Inspector Bottom Action".into(), mid_btn_rect);
        if mid_resp.hovered() || mid_active {
            ui.painter().rect_filled(
                mid_btn_rect,
                CornerRadius::ZERO,
                if mid_active {
                    accent.gamma_multiply(0.22)
                } else {
                    palette.ink.gamma_multiply(0.06)
                },
            );
        }
        icons::draw(
            ui.painter(),
            mid_btn_rect.shrink(4.0),
            mid_icon,
            if mid_active { accent } else { palette.ink },
            palette.chrome,
        );
        if mid_resp.clicked() {
            match (mode, active_tab) {
                (InspectorMode::Document, 0) | (InspectorMode::IndexCards, 1) => {
                    self.inspector_show_omitted = !self.inspector_show_omitted;
                }
                (InspectorMode::BeatBoard, _) => {
                    self.new_beat = true;
                }
                (InspectorMode::IndexCards, _) => {
                    self.insert_card_scene();
                }
                _ if novel => self.insert_card_scene(),
                _ if academic => self.insert_element_after_selection("Section Heading"),
                _ => {
                    self.insert_element_after_selection("Scene Heading");
                }
            }
        }
        mid_resp.on_hover_text(mid_tooltip);

        // Right button: Pop-out / Quick Action
        let right_resp = ui.interact(
            right_btn_rect,
            egui::Id::unique("inspector-bottom-right"),
            Sense::click(),
        );
        self.control_rects
            .insert("Inspector PopOut".into(), right_btn_rect);
        if right_resp.hovered() {
            ui.painter().rect_filled(
                right_btn_rect,
                CornerRadius::ZERO,
                palette.ink.gamma_multiply(0.06),
            );
        }
        icons::draw(
            ui.painter(),
            right_btn_rect.shrink(4.0),
            Icon::PopOut,
            palette.ink,
            palette.chrome,
        );
        if right_resp.clicked() {
            match mode {
                InspectorMode::TranscriptionLibrary => {}
                InspectorMode::Document => {
                    if active_tab == 4 {
                        self.open_appearance_map();
                    } else {
                        self.view = View::Reports;
                    }
                }
                InspectorMode::IndexCards => {
                    self.view = View::Pages;
                }
                InspectorMode::BeatBoard => {
                    self.arrange_beats_grid();
                }
                InspectorMode::SceneMapping => {
                    self.command(Command::ArrangeSceneMappings);
                }
            }
        }
        right_resp.on_hover_text(match mode {
            InspectorMode::TranscriptionLibrary => "",
            InspectorMode::Document => {
                if !novel && active_tab == 4 {
                    "Open Character Appearance Map"
                } else if novel {
                    "Open Novel Statistics & Progress"
                } else {
                    "Open Full Writing Stats & Reports"
                }
            }
            InspectorMode::IndexCards => "Open Selected Card in Page View",
            InspectorMode::BeatBoard => "Arrange Beats in Clean Grid",
            InspectorMode::SceneMapping => "Arrange Scene Mappings in Script Order",
        });
    }

    // =========================================================================
    // MODE 1: DOCUMENT MODE (Writing / Page View)
    // =========================================================================
    fn inspector_document_mode(
        &mut self,
        ui: &mut egui::Ui,
        tab: usize,
        palette: theme::Palette,
        accent: Color32,
    ) {
        if self.session.document.kind == scrupulous_studio_doc::DocumentKind::Novel {
            match tab {
                0 => self.doc_navigator_tab(ui, palette, accent),
                1 => self.doc_revision_history_tab(ui, palette, accent),
                2 => self.novel_chapter_notes_tab(ui, palette, accent),
                _ => self.novel_format_tab(ui, palette, accent),
            }
            return;
        }
        if self.session.document.kind.is_academic_writing() {
            match tab {
                0 => self.doc_navigator_tab(ui, palette, accent),
                1 => self.doc_revision_history_tab(ui, palette, accent),
                _ => self.academic_format_tab(ui, palette, accent),
            }
            return;
        }
        match tab {
            0 => self.doc_navigator_tab(ui, palette, accent),
            1 => self.doc_revision_history_tab(ui, palette, accent),
            2 => self.doc_scene_production_tab(ui, palette, accent),
            _ => self.doc_cast_dialogue_tab(ui, palette, accent),
        }
    }

    fn doc_navigator_tab(&mut self, ui: &mut egui::Ui, palette: theme::Palette, accent: Color32) {
        ui.set_min_width(260.0);
        let data = self.inspector_data();
        let novel = self.session.document.kind.is_novel();
        let academic = self.session.document.kind.is_academic_writing();
        let scenes = if novel { data.chapters } else { data.scenes };
        let selected_id = self.session.selected;
        let sel_idx = self.session.document.index(selected_id);
        let current_scene_id = sel_idx.and_then(|idx| {
            scenes
                .iter()
                .find(|s| idx >= s.start && idx < s.end)
                .map(|s| s.id)
        });
        let filter = self.inspector_filter.trim().to_lowercase();
        let mut labels = std::collections::BTreeMap::new();
        let mut chapter_number = 0usize;
        let mut part_number = 0usize;
        if novel {
            for scene in scenes.iter() {
                let is_part = self
                    .session
                    .document
                    .paragraphs
                    .get(scene.start)
                    .is_some_and(|p| self.session.document.element_name(p) == "Part Heading");
                let label = if is_part {
                    part_number += 1;
                    format!("PART {}", roman_numeral(part_number))
                } else {
                    chapter_number += 1;
                    format!("CHAPTER {chapter_number:02}")
                };
                labels.insert(scene.id, (label, is_part));
            }
        }
        let chapter_count = scenes
            .iter()
            .filter(|scene| !labels.get(&scene.id).is_some_and(|(_, is_part)| *is_part))
            .count();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(if novel {
                    format!("{chapter_count} Chapters · {part_number} Parts")
                } else if academic {
                    format!("{} Sections", scenes.len())
                } else {
                    format!("{} Scene Headings", scenes.len())
                })
                .size(10.5)
                .strong()
                .color(palette.ink),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let add_btn = ui.small_button(if novel {
                    "+ Chapter"
                } else if academic {
                    "+ Section"
                } else {
                    "+ Scene"
                });
                self.control_rects
                    .insert("Inspector Add Scene".into(), add_btn.rect);
                if add_btn.clicked() {
                    if novel {
                        self.insert_card_scene();
                    } else if academic {
                        self.insert_element_after_selection("Section Heading");
                    } else {
                        self.insert_element_after_selection("Scene Heading");
                    }
                }
            });
        });
        ui.add_space(6.0);

        let mut rendered = 0usize;
        let mut selected_scene = None;

        for scene in scenes.iter() {
            if scene.omitted && !self.inspector_show_omitted {
                continue;
            }
            if !filter.is_empty() && !scene.heading.to_ascii_lowercase().contains(&filter) {
                continue;
            }

            rendered += 1;
            let row_height = if novel { 54.0 } else { 34.0 };
            let (row_rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), row_height), Sense::hover());
            ui.add_space(5.0);
            if !ui.is_rect_visible(row_rect) {
                continue;
            }
            let is_current = current_scene_id == Some(scene.id);
            ui.scope_builder(egui::UiBuilder::new().max_rect(row_rect), |ui| {
                navigator_row_frame(palette, self.dark, is_current)
                    .inner_margin(egui::Margin::symmetric(10, 7))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let swatch_c = if scene.color != Color::default()
                                && scene.color != Color(255, 255, 255)
                            {
                                color(scene.color)
                            } else {
                                accent
                            };
                            let (swatch_r, _) =
                                ui.allocate_exact_size(Vec2::new(4.0, 16.0), Sense::hover());
                            ui.painter().rect_filled(swatch_r, 0.0, swatch_c);

                            if novel {
                                if let Some((label, _)) = labels.get(&scene.id) {
                                    ui.label(RichText::new(label).size(9.0).strong().color(accent));
                                }
                            } else if !scene.number.is_empty() {
                                ui.label(
                                    RichText::new(format!("#{}", scene.number))
                                        .size(10.0)
                                        .strong()
                                        .color(accent),
                                );
                            }
                            let heading = if scene.heading.trim().is_empty() {
                                if academic {
                                    "UNTITLED SECTION"
                                } else {
                                    "UNTITLED SCENE"
                                }
                            } else {
                                scene.heading.as_str()
                            };
                            let display_heading =
                                middle_ellipsize(ui, heading, ui.available_width().max(1.0));
                            let heading_label = egui::Label::new(
                                RichText::new(display_heading).size(11.0).strong().color(
                                    if scene.omitted {
                                        palette.muted
                                    } else {
                                        palette.ink
                                    },
                                ),
                            )
                            .halign(egui::Align::Min);
                            let heading_resp = ui.add_sized(
                                Vec2::new(ui.available_width().max(1.0), 18.0),
                                heading_label,
                            );
                            heading_resp.on_hover_text(heading);
                        });
                        if novel {
                            ui.add_space(2.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("{} words", scene.word_count))
                                        .size(9.5)
                                        .color(palette.muted),
                                );
                                if let Some(page) = data.paragraph_pages.get(&scene.id) {
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            ui.label(
                                                RichText::new(format!("p. {page}"))
                                                    .size(9.5)
                                                    .color(palette.muted),
                                            );
                                        },
                                    );
                                }
                            });
                        }
                    });
            });

            let click_resp = ui.interact(
                row_rect,
                egui::Id::unique(("inspector-nav-scene", scene.id)),
                Sense::click(),
            );
            self.control_rects
                .insert(format!("Inspector Scene {}", scene.id), row_rect);
            if click_resp.clicked() {
                selected_scene = Some(scene.id);
            }
        }

        if rendered == 0 {
            empty_state(
                ui,
                if novel {
                    "No Matching Chapters"
                } else if academic {
                    "No Matching Sections"
                } else {
                    "No Matching Scenes"
                },
                if novel {
                    "Try another title or add a chapter to begin your outline."
                } else if academic {
                    "Add a Section Heading to build a paper outline."
                } else {
                    "Try adjusting your search filter or add a scene heading."
                },
                palette,
            );
        }

        if let Some(id) = selected_scene {
            self.select(id);
        }
    }

    fn academic_format_tab(&mut self, ui: &mut egui::Ui, palette: theme::Palette, accent: Color32) {
        section_header(ui, "MLA General Format", None, palette, accent);
        ui.label(
            RichText::new(
                "This paper starts with the standard MLA 9 general format. Follow assignment-specific directions when they differ.",
            )
            .size(10.5)
            .color(palette.muted),
        );
        ui.add_space(10.0);
        egui::Grid::new("academic-mla-format-details")
            .num_columns(2)
            .spacing(Vec2::new(12.0, 8.0))
            .show(ui, |ui| {
                for (label, value) in [
                    ("Paper", "Letter · 8.5 × 11 in"),
                    ("Margins", "1 in on each side"),
                    (
                        "Font",
                        self.session
                            .document
                            .writer_preferences
                            .academic_font
                            .family_name(),
                    ),
                    ("Font size", "12 pt"),
                    ("Line spacing", "Double-spaced"),
                    ("Paragraphs", "First line indented 0.5 in"),
                    ("Header", "Last name and page number, upper right"),
                    (
                        "First page",
                        "Name, instructor, course, date, then centered title",
                    ),
                ] {
                    ui.label(RichText::new(label).color(palette.muted));
                    ui.label(RichText::new(value).strong().color(palette.ink));
                    ui.end_row();
                }
            });
        ui.add_space(10.0);
        ui.label(
            RichText::new(
                "Insert adds a Notes page before Works Cited and a Works Cited page at the end. MLA places endnotes before Works Cited.",
            )
            .size(10.5)
            .color(palette.muted),
        );
        ui.add_space(8.0);
        ui.hyperlink_to(
            "Purdue OWL · MLA General Format",
            "https://owl.purdue.edu/owl/research_and_citation/mla_style/mla_formatting_and_style_guide/mla_general_format.html",
        );
        ui.add_space(12.0);
        section_header(ui, "MLA Citations and Sources", None, palette, accent);
        ui.label(
            RichText::new(
                "Use Insert → MLA In-text Citation to add an (Author page) placeholder. Replace it with the source’s matching Works Cited name and page number; omit the page number when the source has none. New Works Cited Page starts a separate page, and entries use a half-inch hanging indent. Alphabetize the list by each entry’s first element.",
            )
            .size(10.5)
            .color(palette.muted),
        );
        ui.add_space(6.0);
        for (label, url) in [
            (
                "Purdue OWL · MLA Formatting and Style Guide",
                "https://owl.purdue.edu/owl/research_and_citation/mla_style/mla_formatting_and_style_guide/mla_formatting_and_style_guide.html",
            ),
            (
                "In-text Citations",
                "https://owl.purdue.edu/owl/research_and_citation/mla_style/mla_formatting_and_style_guide/mla_in_text_citations_the_basics.html",
            ),
            (
                "Lists",
                "https://owl.purdue.edu/owl/research_and_citation/mla_style/mla_formatting_and_style_guide/mla_formatting_lists.html",
            ),
            (
                "Quotations",
                "https://owl.purdue.edu/owl/research_and_citation/mla_style/mla_formatting_and_style_guide/mla_formatting_quotations.html",
            ),
            (
                "Endnotes and Footnotes",
                "https://owl.purdue.edu/owl/research_and_citation/mla_style/mla_formatting_and_style_guide/mla_endnotes_and_footnotes.html",
            ),
        ] {
            ui.hyperlink_to(format!("Purdue OWL · {label}"), url);
        }
    }

    fn novel_chapter_notes_tab(
        &mut self,
        ui: &mut egui::Ui,
        palette: theme::Palette,
        accent: Color32,
    ) {
        let scenes = self.session.document.index_cards();
        let selected_idx = self.session.document.index(self.session.selected);
        let scene = selected_idx
            .and_then(|idx| {
                scenes
                    .iter()
                    .find(|scene| idx >= scene.start && idx < scene.end)
            })
            .cloned();
        let Some(scene) = scene else {
            empty_state(
                ui,
                "No Chapter Selected",
                "Place the cursor in a chapter to add or review its outline note.",
                palette,
            );
            return;
        };

        section_header(ui, "Chapter Notes", None, palette, accent);
        ui.label(
            RichText::new(if scene.heading.trim().is_empty() {
                "Untitled chapter"
            } else {
                scene.heading.as_str()
            })
            .size(17.0)
            .strong()
            .color(palette.ink),
        );
        ui.add_space(3.0);
        ui.label(
            RichText::new(format!(
                "{} words · starts on page {}",
                scene.word_count,
                self.session.layout.page_for(scene.id).unwrap_or(1)
            ))
            .size(10.0)
            .color(palette.muted),
        );
        ui.add_space(10.0);
        ui.label(
            RichText::new(
                "A private outline note for this chapter. It stays with the chapter as you reorder the book.",
            )
            .size(10.5)
            .color(palette.muted),
        );
        ui.add_space(6.0);
        let mut synopsis = scene.synopsis.clone();
        let note_ink = palette.details.notes.map_or(palette.ink, |[r, g, b]| {
            crate::theme::contrasting_color(Color32::from_rgb(r, g, b), palette.lane, 4.5)
        });
        let response = ui.add(
            egui::TextEdit::multiline(&mut synopsis)
                .id(egui::Id::unique(("novel-chapter-note", scene.id)))
                .text_color(note_ink)
                .hint_text("What changes in this chapter?")
                .font(FontId::proportional(12.0))
                .desired_width(ui.available_width())
                .desired_rows(9),
        );
        self.control_rects
            .insert("Novel Chapter Notes".into(), response.rect);
        if response.changed() {
            self.command(Command::SceneMeta {
                id: scene.id,
                synopsis,
                color: scene.color,
                omitted: scene.omitted,
            });
        }
        ui.add_space(10.0);
        let add = ui.button("Add Chapter");
        self.control_rects
            .insert("Novel Add Chapter".into(), add.rect);
        if add.clicked() {
            self.insert_card_scene();
        }
    }

    fn novel_format_tab(&mut self, ui: &mut egui::Ui, palette: theme::Palette, accent: Color32) {
        let mut definitions = self.session.document.element_definitions.clone();
        let mut changed = false;
        let original_paper = self.session.document.paper;
        let mut selected_paper = original_paper;

        section_header(ui, "Book Page Styles", None, palette, accent);
        ui.label(
            RichText::new(
                "Choose a starting point, then tune the prose and chapter openings below.",
            )
            .size(10.5)
            .color(palette.muted),
        );
        ui.add_space(7.0);
        ui.horizontal_wrapped(|ui| {
            for (label, preset) in [
                ("Reading", NovelPreset::Reading),
                ("Manuscript", NovelPreset::Manuscript),
                ("Compact", NovelPreset::Compact),
            ] {
                let response = ui.button(label);
                self.control_rects
                    .insert(format!("Novel Format {label}"), response.rect);
                if response.clicked() {
                    apply_novel_preset(&mut definitions, preset);
                    changed = true;
                }
            }
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Presets adjust the built-in novel styles. Custom styles stay as they are.",
            )
            .size(9.5)
            .color(palette.muted),
        );

        section_header(ui, "Page Setup", None, palette, accent);
        let mut page_size_rect = Rect::NOTHING;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Page size").size(10.5).color(palette.muted));
            let response = egui::ComboBox::from_id_salt("novel-page-size")
                .selected_text(selected_paper.label())
                .show_ui(ui, |ui| {
                    for paper in scrupulous_studio_doc::Paper::ALL {
                        ui.selectable_value(&mut selected_paper, *paper, paper.label());
                    }
                });
            page_size_rect = response.response.rect;
        });
        self.control_rects
            .insert("Novel Page Size".into(), page_size_rect);

        let body_idx = definitions.iter().position(|d| d.name == "Body Text");
        let first_idx = definitions.iter().position(|d| d.name == "First Paragraph");
        let chapter_idx = definitions.iter().position(|d| d.name == "Chapter Title");
        let Some(body_idx) = body_idx else {
            return;
        };
        let first_idx = first_idx.unwrap_or(body_idx);
        let chapter_idx = chapter_idx.unwrap_or(body_idx);

        section_header(ui, "Prose", None, palette, accent);
        let mut body_size = definitions[body_idx].font_size;
        let mut line_spacing = definitions[body_idx].spacing;
        let mut indent = definitions[body_idx].first_line_indent;
        let mut left = definitions[body_idx].left;
        let mut right = definitions[body_idx].right;
        let mut alignment = definitions[body_idx].alignment;
        let mut body_changed = false;

        let response = ui.add(
            egui::Slider::new(&mut body_size, 9.0..=18.0)
                .text("Type size")
                .suffix(" pt")
                .step_by(0.5),
        );
        self.control_rects
            .insert("Novel Type Size".into(), response.rect);
        body_changed |= response.changed();
        let response = ui.add(
            egui::Slider::new(&mut line_spacing, 1.0..=2.2)
                .text("Line spacing")
                .custom_formatter(|value, _| format!("{value:.2}×"))
                .step_by(0.05),
        );
        self.control_rects
            .insert("Novel Line Spacing".into(), response.rect);
        body_changed |= response.changed();
        let response = ui.add(
            egui::Slider::new(&mut indent, 0.0..=1.25)
                .text("First-line indent")
                .suffix(" in")
                .step_by(0.05),
        );
        self.control_rects
            .insert("Novel Paragraph Indent".into(), response.rect);
        body_changed |= response.changed();
        ui.horizontal(|ui| {
            ui.label(RichText::new("Alignment").size(10.5).color(palette.muted));
            for (label, value) in [
                ("Left", scrupulous_studio_doc::TitleAlignment::Left),
                ("Justified", scrupulous_studio_doc::TitleAlignment::Justify),
            ] {
                let response = ui.selectable_label(alignment == value, label);
                self.control_rects
                    .insert(format!("Novel Alignment {label}"), response.rect);
                if response.clicked() && alignment != value {
                    alignment = value;
                    body_changed = true;
                }
            }
        });
        let response = ui.add(
            egui::Slider::new(&mut left, 0.5..=1.75)
                .text("Left text edge")
                .suffix(" in")
                .step_by(0.05),
        );
        self.control_rects
            .insert("Novel Left Margin".into(), response.rect);
        body_changed |= response.changed();
        let response = ui.add(
            egui::Slider::new(&mut right, 6.5..=8.0)
                .text("Right text edge")
                .suffix(" in")
                .step_by(0.05),
        );
        self.control_rects
            .insert("Novel Right Margin".into(), response.rect);
        body_changed |= response.changed();

        if body_changed {
            right = right.max(left + 1.0).min(8.0);
            for index in [body_idx, first_idx] {
                let definition = &mut definitions[index];
                definition.font_size = body_size;
                definition.spacing = line_spacing;
                definition.left = left;
                definition.right = right;
                definition.alignment = alignment;
            }
            definitions[body_idx].first_line_indent = indent;
            definitions[first_idx].first_line_indent = 0.0;
            changed = true;
        }

        section_header(ui, "Chapter Openings", None, palette, accent);
        let mut chapter_size = definitions[chapter_idx].font_size;
        let mut chapter_space = definitions[chapter_idx].space_before;
        let mut chapter_centered =
            definitions[chapter_idx].alignment == scrupulous_studio_doc::TitleAlignment::Center;
        let mut chapter_new_page = definitions[chapter_idx].start_new_page;
        let mut chapter_changed = false;
        let response = ui.add(
            egui::Slider::new(&mut chapter_size, 12.0..=32.0)
                .text("Title size")
                .suffix(" pt")
                .step_by(1.0),
        );
        self.control_rects
            .insert("Novel Chapter Title Size".into(), response.rect);
        chapter_changed |= response.changed();
        let response = ui.add(
            egui::Slider::new(&mut chapter_space, 0.0..=8.0)
                .text("Top spacing")
                .suffix(" lines")
                .step_by(0.25),
        );
        self.control_rects
            .insert("Novel Chapter Top Spacing".into(), response.rect);
        chapter_changed |= response.changed();
        let response = ui.checkbox(&mut chapter_centered, "Center chapter titles");
        self.control_rects
            .insert("Novel Center Chapter Titles".into(), response.rect);
        chapter_changed |= response.changed();
        let response = ui.checkbox(&mut chapter_new_page, "Start each chapter on a new page");
        self.control_rects
            .insert("Novel Chapter New Page".into(), response.rect);
        chapter_changed |= response.changed();
        if chapter_changed {
            let definition = &mut definitions[chapter_idx];
            definition.font_size = chapter_size;
            definition.space_before = chapter_space;
            definition.alignment = if chapter_centered {
                scrupulous_studio_doc::TitleAlignment::Center
            } else {
                scrupulous_studio_doc::TitleAlignment::Left
            };
            definition.start_new_page = chapter_new_page;
            changed = true;
        }

        let preview = egui::Frame::NONE
            .fill(palette.paper)
            .stroke(Stroke::new(1.0, palette.line))
            .inner_margin(egui::Margin::symmetric(12, 10))
            .show(ui, |ui| {
                let alignment = if chapter_centered {
                    egui::Align::Center
                } else {
                    egui::Align::Min
                };
                ui.with_layout(egui::Layout::top_down(alignment), |ui| {
                    ui.label(
                        RichText::new("CHAPTER ONE")
                            .size(9.0)
                            .font(document_display_font(&self.session.document, 9.0, &Default::default()))
                            .strong()
                            .color(palette.muted),
                    );
                    ui.add_space(chapter_space * 2.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new("The First Light")
                                .font(document_display_font(&self.session.document, chapter_size, &Default::default()))
                                .color(palette.paper_ink),
                        )
                        .wrap(),
                    );
                    ui.add_space(line_spacing * 4.0);
                    ui.label(
                        RichText::new(
                            "The first line begins here, with room for the story to breathe. A new paragraph finds its rhythm as the page opens around it.",
                        )
                        .font(document_display_font(&self.session.document, body_size, &Default::default()))
                        .color(palette.paper_ink),
                    );
                });
            });
        self.control_rects
            .insert("Novel Style Preview".into(), preview.response.rect);
        if changed {
            self.command(Command::SetElementDefinitions { definitions });
            self.status = "Novel page style updated".into();
        }
        if selected_paper != original_paper {
            self.command(Command::SetPaper {
                paper: selected_paper,
            });
            self.status = "Novel page size updated".into();
        }
    }

    fn doc_revision_history_tab(
        &mut self,
        ui: &mut egui::Ui,
        palette: theme::Palette,
        accent: Color32,
    ) {
        section_header(ui, "Changelog", None, palette, accent);
        ui.label(
            RichText::new("Saved drafts capture the screenplay as it was at that point in time.")
                .size(10.5)
                .color(palette.muted),
        );
        ui.add_space(8.0);

        let versions = self.session.document.versions.clone();
        let mut compare_id = None;
        let mut restore_id = None;

        if versions.is_empty() {
            empty_state(
                ui,
                "No Saved Revisions",
                "Save a milestone to start a revision history.",
                palette,
            );
        } else {
            for version in versions.iter().rev() {
                let diff =
                    compare_version_with_document(version, &self.session.document, "Current Draft")
                        .ok();
                let change_summary = diff.as_ref().map(|d| {
                    format!(
                        "{} changed · +{} / -{} / ~{}",
                        d.total_changes(),
                        d.added_count,
                        d.deleted_count,
                        d.modified_count
                    )
                });

                egui::Frame::NONE
                    .fill(palette.lane.gamma_multiply(0.55))
                    .corner_radius(0)
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .stroke(Stroke::new(1.0, palette.line))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (dot_r, _) =
                                ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                            ui.painter().circle_filled(dot_r.center(), 3.0, accent);
                            ui.vertical(|ui| {
                                ui.label(
                                    RichText::new(&version.name)
                                        .size(11.0)
                                        .strong()
                                        .color(palette.ink),
                                );
                                if let Some(timestamp) = &version.timestamp {
                                    ui.label(
                                        RichText::new(timestamp).size(9.5).color(palette.muted),
                                    );
                                }
                            });
                        });
                        if let Some(summary) = &change_summary {
                            ui.label(RichText::new(summary).size(9.5).color(palette.muted));
                        }
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            let compare = ui.small_button("Compare");
                            self.control_rects.insert(
                                format!("Inspector Revision Compare {}", version.id),
                                compare.rect,
                            );
                            if compare.clicked() {
                                compare_id = Some(version.id);
                            }
                            let restore = ui.small_button("Restore");
                            self.control_rects.insert(
                                format!("Inspector Revision Restore {}", version.id),
                                restore.rect,
                            );
                            if restore.clicked() {
                                restore_id = Some(version.id);
                            }
                        });
                    });
                ui.add_space(5.0);
            }
        }

        if let Some(id) = compare_id
            && let Some(version) = versions.iter().find(|version| version.id == id)
        {
            match compare_version_with_document(version, &self.session.document, "Current Draft") {
                Ok(diff) => {
                    self.draft_compare = Some(DraftCompareDialog::new(diff, Some(id)));
                }
                Err(error) => self.error = Some(error.to_string()),
            }
        }
        if let Some(id) = restore_id {
            self.command(Command::RestoreVersion { id });
            self.scroll_to = None;
            self.status = "Revision restored".into();
        }
    }

    #[allow(dead_code)]
    fn doc_goals_stats_tab(&mut self, ui: &mut egui::Ui, palette: theme::Palette, accent: Color32) {
        self.control_rects
            .insert("Inspector Goals Stats Content".into(), ui.max_rect());
        let data = self.inspector_data();
        let total_pages = data.total_pages;
        let total_words = data.word_count;
        let goal = self.session.document.page_goal.max(1);
        let progress = (total_pages as f32 / goal as f32).clamp(0.0, 1.0);
        let pct = ((total_pages as f32 / goal as f32) * 100.0).round() as usize;

        // Circular Progress Ring
        ui.vertical_centered(|ui| {
            ui.add_space(4.0);
            let ring_size = 124.0;
            let (ring_rect, ring_resp) =
                ui.allocate_exact_size(Vec2::splat(ring_size), Sense::click());
            self.control_rects
                .insert("Inspector Goal Ring".into(), ring_rect);
            let track_c = palette
                .line
                .gamma_multiply(if self.dark { 0.8 } else { 0.9 });
            paint_progress_ring(
                ui.painter(),
                ring_rect.center(),
                48.0,
                5.5,
                progress,
                track_c,
                accent,
            );
            ui.painter().text(
                ring_rect.center() - Vec2::new(0.0, 9.0),
                Align2::CENTER_CENTER,
                format!("{pct}%"),
                FontId::proportional(20.0),
                palette.ink,
            );
            ui.painter().text(
                ring_rect.center() + Vec2::new(0.0, 11.0),
                Align2::CENTER_CENTER,
                "Set Goal",
                FontId::proportional(11.0),
                accent,
            );
            egui::Popup::menu(&ring_resp).show(|ui| {
                ui.label(RichText::new("Writing Page Goal").strong());
                for preset in [30usize, 60, 100, 105, 110, 115, 120] {
                    if ui
                        .selectable_label(
                            self.session.document.page_goal == preset,
                            format!("{} pages", format_count(preset)),
                        )
                        .clicked()
                    {
                        self.command(Command::SetGoal { pages: preset });
                        ui.close();
                    }
                }
            });
            ring_resp.on_hover_text("Click to choose a page goal preset");

            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Target:").size(10.5).color(palette.muted));
                let mut goal_val = self.session.document.page_goal;
                let drag = ui.add(
                    egui::DragValue::new(&mut goal_val)
                        .speed(1.0)
                        .range(1..=300)
                        .suffix(" pages"),
                );
                self.control_rects
                    .insert("Inspector Goal Drag".into(), drag.rect);
                if drag.changed() {
                    self.command(Command::SetGoal { pages: goal_val });
                }
                if ui.small_button("Sprint").clicked() {
                    self.sprint_open = true;
                }
            });
        });

        ui.add_space(6.0);

        // Goal History & Milestones
        section_header(ui, "Goal History", None, palette, accent);
        let versions = self.session.document.versions.clone();
        if versions.is_empty() {
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(
                        "Earn a milestone checkpoint every time you hit your writing goal.",
                    )
                    .size(10.5)
                    .color(palette.muted),
                );
                ui.add_space(4.0);
            });
        } else {
            for v in versions.iter().rev().take(3) {
                ui.horizontal(|ui| {
                    let (dot_r, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                    ui.painter().circle_filled(dot_r.center(), 3.0, accent);
                    ui.label(
                        RichText::new(&v.name)
                            .size(10.5)
                            .strong()
                            .color(palette.ink),
                    );
                    if let Some(ts) = &v.timestamp {
                        ui.label(RichText::new(ts).size(9.5).color(palette.muted));
                    }
                });
            }
            ui.add_space(4.0);
        }

        ui.horizontal(|ui| {
            let col_w = ((ui.available_width() - 8.0) * 0.5).floor().max(40.0);
            let report_btn = ui.add_sized(
                Vec2::new(col_w, 28.0),
                egui::Button::new(RichText::new("View Report").size(11.0).color(palette.ink))
                    .corner_radius(0),
            );
            self.control_rects
                .insert("Inspector View Report".into(), report_btn.rect);
            if report_btn.clicked() {
                self.view = View::Reports;
            }

            let milestone_btn = ui.add_sized(
                Vec2::new(col_w, 28.0),
                egui::Button::new(RichText::new("+ Milestone").size(11.0).color(palette.ink))
                    .corner_radius(0),
            );
            self.control_rects
                .insert("Inspector Save Milestone".into(), milestone_btn.rect);
            if milestone_btn.clicked() {
                let next_num = self.session.document.versions.len() + 1;
                self.command(Command::SaveVersion {
                    name: format!("Milestone {next_num}"),
                });
            }
        });
        ui.add_space(8.0);

        // Pacing & Composition Breakdown: Action vs Dialogue
        let action_words: usize = self
            .session
            .document
            .paragraphs
            .iter()
            .filter(|p| p.kind == Element::Action && !p.omitted)
            .map(|p| p.text.split_whitespace().count())
            .sum();
        let dialogue_words: usize = self
            .session
            .document
            .paragraphs
            .iter()
            .filter(|p| p.kind == Element::Dialogue && !p.omitted)
            .map(|p| p.text.split_whitespace().count())
            .sum();
        let sum_ad = (action_words + dialogue_words).max(1);
        let action_ratio = action_words as f32 / sum_ad as f32;
        let dialogue_ratio = dialogue_words as f32 / sum_ad as f32;

        section_header(ui, "Pacing & Composition", None, palette, accent);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("Action: {:.0}%", action_ratio * 100.0))
                    .size(9.5)
                    .color(accent),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("Dialogue: {:.0}%", dialogue_ratio * 100.0))
                        .size(9.5)
                        .color(theme::secondary_accent(ui.visuals().dark_mode)),
                );
            });
        });
        ui.add_space(2.0);
        let (bar_rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 6.0), Sense::hover());
        let action_w = bar_rect.width() * action_ratio;
        let action_rect = Rect::from_min_max(
            bar_rect.min,
            Pos2::new(bar_rect.left() + action_w, bar_rect.bottom()),
        );
        let dialogue_rect = Rect::from_min_max(
            Pos2::new(bar_rect.left() + action_w, bar_rect.top()),
            bar_rect.max,
        );
        ui.painter()
            .rect_filled(action_rect, CornerRadius::ZERO, accent);
        ui.painter().rect_filled(
            dialogue_rect,
            CornerRadius::ZERO,
            theme::secondary_accent(ui.visuals().dark_mode),
        );
        ui.add_space(8.0);

        // Document Stats Grid (Symmetrical 2-Column Grid)
        section_header(ui, "Document Stats", None, palette, accent);

        let pages = self.session.layout.pages.len().max(1);
        let reading_time = format_reading_time(pages);
        let total_chars: usize = self
            .session
            .document
            .paragraphs
            .iter()
            .filter(|p| p.kind.is_printed() && !p.omitted)
            .map(|p| p.text.chars().count())
            .sum();
        let (sel_words, sel_chars) = self.selected_text_counts(ui.ctx());
        let scenes_count = self.session.document.scenes().len();
        let cast_count = self.session.document.characters().len();
        let avg_scene_words = total_words.checked_div(scenes_count.max(1)).unwrap_or(0);

        stat_grid_row(
            ui,
            "Pages",
            &format_count(pages),
            "Reading Time",
            &reading_time,
            palette,
            accent,
        );
        stat_grid_row(
            ui,
            "Words",
            &format_count(total_words),
            "Selected",
            &format_count(sel_words),
            palette,
            accent,
        );
        stat_grid_row(
            ui,
            "Characters",
            &format_count(total_chars),
            "Selected",
            &format_count(sel_chars),
            palette,
            accent,
        );
        stat_grid_row(
            ui,
            "Scenes",
            &format_count(scenes_count),
            "Speaking Cast",
            &format_count(cast_count),
            palette,
            accent,
        );
        stat_grid_row(
            ui,
            "Avg Words/Scene",
            &format_count(avg_scene_words),
            "Est. Runtime",
            &reading_time,
            palette,
            accent,
        );
        self.control_rects
            .insert("Inspector Document Stats".into(), ui.min_rect());
    }

    fn doc_scene_production_tab(
        &mut self,
        ui: &mut egui::Ui,
        palette: theme::Palette,
        accent: Color32,
    ) {
        let Some(scene) = self.current_scene() else {
            empty_state(
                ui,
                "No Scene Selected",
                "Place the cursor inside a screenplay scene to inspect metadata and breakdown.",
                palette,
            );
            return;
        };

        self.render_scene_properties_editor(ui, &scene, palette, accent);
        ui.add_space(8.0);
        self.render_scene_production_editor(ui, &scene, palette, accent);
    }

    fn doc_cast_dialogue_tab(
        &mut self,
        ui: &mut egui::Ui,
        palette: theme::Palette,
        accent: Color32,
    ) {
        section_header(ui, "Characters & Dialogue", None, palette, accent);

        // Top Tools: 3 equal columns
        let avail = ui.available_width();
        let col_w = ((avail - 8.0) / 3.0).floor();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if ui
                .add_sized(
                    Vec2::new(col_w, 24.0),
                    egui::Button::new(RichText::new("Rename…").size(10.5)),
                )
                .clicked()
            {
                self.open_rename_character();
            }
            if ui
                .add_sized(
                    Vec2::new(col_w, 24.0),
                    egui::Button::new(RichText::new("Appearances…").size(10.5)),
                )
                .clicked()
            {
                self.open_appearance_map();
            }
            if ui
                .add_sized(
                    Vec2::new(col_w, 24.0),
                    egui::Button::new(RichText::new("Gender…").size(10.5)),
                )
                .clicked()
            {
                self.open_gender_analysis();
            }
        });
        ui.add_space(6.0);

        // Sort selector
        segmented_selector(
            ui,
            &[("By Words", 0usize), ("By Cues", 1usize), ("A-Z", 2usize)],
            &mut self.inspector_cast_sort,
            palette,
            accent,
            "cast-sort",
            &mut self.control_rects,
            None,
        );

        let data = self.inspector_data();
        let stats = data.characters;
        let total_dialogue = stats
            .values()
            .map(|s| s.dialogue_words)
            .sum::<usize>()
            .max(1);
        let filter = self.inspector_filter.trim().to_lowercase();

        if stats.is_empty() {
            empty_state(
                ui,
                "No Character Dialogue",
                "Character cues and speaking lines will appear here automatically.",
                palette,
            );
            return;
        }

        let mut list: Vec<_> = stats.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        match self.inspector_cast_sort {
            1 => list.sort_by_key(|a| std::cmp::Reverse(a.1.cues)),
            2 => list.sort_by(|a, b| a.0.cmp(&b.0)),
            _ => list.sort_by_key(|a| std::cmp::Reverse(a.1.dialogue_words)),
        }

        let mut set_gender = None;
        let mut rendered = 0usize;

        for (name, stat) in list {
            if !filter.is_empty() && !name.to_lowercase().contains(&filter) {
                continue;
            }
            rendered += 1;
            let share = stat.dialogue_words as f32 / total_dialogue as f32;
            let current_gender = self
                .session
                .document
                .character_genders
                .get(&name)
                .copied()
                .unwrap_or(Gender::Unspecified);

            egui::Frame::NONE
                .fill(palette.lane.gamma_multiply(0.55))
                .corner_radius(0)
                .inner_margin(egui::Margin::symmetric(10, 8))
                .stroke(Stroke::new(1.0, palette.line))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&name).size(11.0).strong().color(palette.ink));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} cues · {}w ({:.0}%)",
                                    stat.cues,
                                    stat.dialogue_words,
                                    share * 100.0
                                ))
                                .size(9.5)
                                .color(accent),
                            );
                        });
                    });
                    ui.add_space(3.0);
                    ui.add(
                        egui::ProgressBar::new(share)
                            .desired_width(ui.available_width())
                            .desired_height(4.5)
                            .fill(accent),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("In {} scenes", stat.scenes))
                                .size(9.5)
                                .color(palette.muted),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            for (g_label, g_val) in [
                                ("—", Gender::Unspecified),
                                ("M", Gender::Men),
                                ("W", Gender::Women),
                            ] {
                                if ui
                                    .selectable_label(
                                        current_gender == g_val,
                                        RichText::new(g_label).size(9.0),
                                    )
                                    .clicked()
                                {
                                    set_gender = Some((name.clone(), g_val));
                                }
                            }
                        });
                    });
                });
            ui.add_space(4.0);
        }

        if rendered == 0 {
            empty_state(
                ui,
                "No Matching Characters",
                "Try searching for another character name.",
                palette,
            );
        }

        if let Some((name, gender)) = set_gender {
            self.command(Command::SetCharacterGender { name, gender });
        }
    }

    // =========================================================================
    // MODE 2: INDEX CARDS MODE (`View::Cards`)
    // =========================================================================
    fn inspector_cards_mode(
        &mut self,
        ui: &mut egui::Ui,
        tab: usize,
        palette: theme::Palette,
        accent: Color32,
    ) {
        match tab {
            0 => self.cards_selected_tab(ui, palette, accent),
            1 => self.doc_navigator_tab(ui, palette, accent),
            2 => self.cards_stats_tab(ui, palette, accent),
            3 => {
                if let Some(scene) = self.current_scene() {
                    self.render_scene_production_editor(ui, &scene, palette, accent);
                } else {
                    empty_state(
                        ui,
                        "No Card Selected",
                        "Select an index card to view and edit production breakdown.",
                        palette,
                    );
                }
            }
            _ => self.cards_layout_tab(ui, palette, accent),
        }
    }

    fn cards_selected_tab(&mut self, ui: &mut egui::Ui, palette: theme::Palette, accent: Color32) {
        let data = self.inspector_data();
        let scenes = data.scenes;
        let selected_id = self.session.selected;
        let sel_idx = self.session.document.index(selected_id);
        let scene = sel_idx
            .and_then(|idx| {
                scenes
                    .iter()
                    .find(|s| idx >= s.start && idx < s.end)
                    .cloned()
            })
            .or_else(|| scenes.first().cloned());
        let Some(scene) = scene else {
            empty_state(
                ui,
                "No Index Cards",
                "Add a scene heading in your script to generate index cards.",
                palette,
            );
            return;
        };

        self.render_scene_properties_editor(ui, &scene, palette, accent);

        ui.add_space(8.0);
        section_header(ui, "Card Reordering & Navigation", None, palette, accent);
        let pos_idx = scenes.iter().position(|s| s.id == scene.id).unwrap_or(0);

        let (prev_btn, next_btn) = dual_action_buttons(ui, "Move Earlier", "Move Later", palette);
        if prev_btn.clicked()
            && pos_idx > 0
            && let Some(prev) = scenes.get(pos_idx.saturating_sub(1))
        {
            self.command(Command::MoveScene {
                id: scene.id,
                before: Some(prev.id),
            });
        }
        if next_btn.clicked() && pos_idx + 1 < scenes.len() {
            let before = scenes.get(pos_idx + 2).map(|s| s.id);
            self.command(Command::MoveScene {
                id: scene.id,
                before,
            });
        }

        ui.add_space(4.0);
        let (open_btn, add_btn) =
            dual_action_buttons(ui, "Open in Page View", "+ Insert Card", palette);
        self.control_rects
            .insert("Inspector Open Card Script".into(), open_btn.rect);
        if open_btn.clicked() {
            self.select(scene.id);
            self.view = View::Pages;
        }
        if add_btn.clicked() {
            self.insert_card_scene();
        }
    }

    fn cards_stats_tab(&mut self, ui: &mut egui::Ui, palette: theme::Palette, accent: Color32) {
        let scenes = self.session.document.index_cards();
        let total = scenes.len();
        let summarized = scenes
            .iter()
            .filter(|s| !s.synopsis.trim().is_empty())
            .count();
        let colored = scenes
            .iter()
            .filter(|s| s.color != Color::default() && s.color != Color(255, 255, 255))
            .count();
        let omitted = self
            .session
            .document
            .scenes()
            .iter()
            .filter(|s| s.omitted)
            .count();
        let avg_words = scenes
            .iter()
            .map(|s| s.word_count)
            .sum::<usize>()
            .checked_div(total.max(1))
            .unwrap_or(0);
        let progress = if total > 0 {
            summarized as f32 / total as f32
        } else {
            0.0
        };

        ui.vertical_centered(|ui| {
            ui.add_space(6.0);
            let (ring_rect, _) = ui.allocate_exact_size(Vec2::splat(124.0), Sense::hover());
            paint_progress_ring(
                ui.painter(),
                ring_rect.center(),
                48.0,
                5.5,
                progress,
                palette.line,
                accent,
            );
            ui.painter().text(
                ring_rect.center() - Vec2::new(0.0, 8.0),
                Align2::CENTER_CENTER,
                format!("{summarized}/{total}"),
                FontId::proportional(19.0),
                palette.ink,
            );
            ui.painter().text(
                ring_rect.center() + Vec2::new(0.0, 11.0),
                Align2::CENTER_CENTER,
                "Summarized",
                FontId::proportional(10.5),
                accent,
            );
        });

        ui.add_space(8.0);
        section_header(ui, "Index Deck Stats", None, palette, accent);
        stat_grid_row(
            ui,
            "Total Cards",
            &format_count(total),
            "Summarized",
            &format_count(summarized),
            palette,
            accent,
        );
        stat_grid_row(
            ui,
            "Avg Words/Card",
            &format_count(avg_words),
            "Color Coded",
            &format_count(colored),
            palette,
            accent,
        );
        stat_grid_row(
            ui,
            "Cards Across",
            &self.cards_across.to_string(),
            "Omitted Scenes",
            &format_count(omitted),
            palette,
            accent,
        );
    }

    fn cards_layout_tab(&mut self, ui: &mut egui::Ui, palette: theme::Palette, accent: Color32) {
        section_header(ui, "Card Face Display Mode", None, palette, accent);

        segmented_selector(
            ui,
            &[
                ("Script Preview", IndexCardMode::Script),
                ("Synopsis Summary", IndexCardMode::Summary),
            ],
            &mut self.card_mode,
            palette,
            accent,
            "card-mode",
            &mut self.control_rects,
            Some("Inspector Card Mode"),
        );

        ui.add_space(8.0);
        section_header(ui, "Columns Across Grid", None, palette, accent);

        segmented_selector(
            ui,
            &[
                ("1", 1usize),
                ("2", 2usize),
                ("3", 3usize),
                ("4", 4usize),
                ("5", 5usize),
                ("6", 6usize),
            ],
            &mut self.cards_across,
            palette,
            accent,
            "cards-across",
            &mut self.control_rects,
            Some("Inspector Cards Across"),
        );

        ui.add_space(8.0);
        section_header(ui, "Scene Numbering & Locking", None, palette, accent);
        let (num_btn, lock_btn) = dual_action_buttons(ui, "Number Scenes", "Lock Numbers", palette);
        if num_btn.clicked() {
            self.command(Command::NumberScenes { locked: false });
        }
        if lock_btn.clicked() {
            self.command(Command::NumberScenes { locked: true });
        }
    }

    // =========================================================================
    // MODE 3: BEAT BOARD MODE (`View::Board`)
    // =========================================================================
    fn inspector_board_mode(
        &mut self,
        ui: &mut egui::Ui,
        tab: usize,
        palette: theme::Palette,
        accent: Color32,
    ) {
        match tab {
            0 => self.board_selected_beat_tab(ui, palette, accent),
            1 => self.board_beat_list_tab(ui, palette, accent),
            2 => self.board_stats_tab(ui, palette, accent),
            _ => self.board_layout_tab(ui, palette, accent),
        }
    }

    fn board_selected_beat_tab(
        &mut self,
        ui: &mut egui::Ui,
        palette: theme::Palette,
        accent: Color32,
    ) {
        let selected_beat = self
            .beat_selected
            .and_then(|id| {
                self.session
                    .document
                    .beats
                    .iter()
                    .find(|b| b.id == id)
                    .cloned()
            })
            .or_else(|| self.session.document.beats.first().cloned());

        let Some(mut beat) = selected_beat else {
            section_header(ui, "No Beat Selected", None, palette, accent);
            empty_state(
                ui,
                "No Beat Selected",
                "Double-click on the canvas or click below to create a story beat.",
                palette,
            );
            ui.add_space(6.0);
            let btn = primary_action_button(ui, "+ Create New Beat", accent, palette);
            self.control_rects
                .insert("Inspector New Beat".into(), btn.rect);
            if btn.clicked() {
                self.new_beat = true;
            }
            return;
        };

        self.beat_selected = Some(beat.id);
        let original = beat.clone();

        section_header(ui, "Beat Title & Body", None, palette, accent);
        let title_resp = ui.add(
            egui::TextEdit::singleline(&mut beat.title)
                .id(egui::Id::unique(("inspector-beat-title", beat.id)))
                .hint_text("Beat Title")
                .desired_width(ui.available_width()),
        );
        self.control_rects
            .insert("Inspector Beat Title".into(), title_resp.rect);

        ui.add_space(6.0);
        let body_resp = ui.add(
            egui::TextEdit::multiline(&mut beat.body)
                .id(egui::Id::unique(("inspector-beat-body", beat.id)))
                .hint_text("Describe the beat, turning point, or dramatic conflict…")
                .desired_rows(4)
                .desired_width(ui.available_width()),
        );
        self.control_rects
            .insert("Inspector Beat Body".into(), body_resp.rect);

        ui.add_space(8.0);
        section_header(ui, "Beat Color", None, palette, accent);
        if let Some(new_c) =
            color_swatch_picker(ui, beat.color, "beat-color", &mut self.control_rects)
        {
            beat.color = new_c;
        }

        ui.add_space(8.0);
        section_header(ui, "Linked Screenplay Scene", None, palette, accent);
        let scenes = self.session.document.scenes();
        let current_scene_label = beat
            .scene
            .and_then(|sid| scenes.iter().find(|s| s.id == sid))
            .map_or_else(
                || "Unlinked".to_string(),
                |s| format!("{} {}", s.number, s.heading),
            );

        egui::ComboBox::from_id_salt(("inspector-beat-scene-link", beat.id))
            .selected_text(current_scene_label)
            .width(ui.available_width())
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(beat.scene.is_none(), "Unlinked")
                    .clicked()
                {
                    beat.scene = None;
                }
                for s in &scenes {
                    let lbl = if s.heading.trim().is_empty() {
                        format!("Scene {}", s.number)
                    } else {
                        format!("{} · {}", s.number, s.heading)
                    };
                    if ui.selectable_label(beat.scene == Some(s.id), lbl).clicked() {
                        beat.scene = Some(s.id);
                    }
                }
            });

        ui.add_space(8.0);
        section_header(ui, "Script Page", None, palette, accent);
        let page_count = self.session.layout.pages.len().max(1);
        let mut page = beat
            .page
            .or_else(|| beat.scene.and_then(|id| self.session.layout.page_for(id)))
            .unwrap_or(1);
        let page_resp = ui.add(
            egui::DragValue::new(&mut page)
                .range(1..=page_count)
                .suffix(format!(" of {page_count}")),
        );
        self.control_rects
            .insert("Inspector Beat Page".into(), page_resp.rect);
        if page_resp.changed() {
            beat.page = Some(page);
        }

        ui.add_space(8.0);
        section_header(ui, "Board Coordinates", None, palette, accent);
        let avail = ui.available_width();
        let col_w = ((avail - 8.0) * 0.5).floor();
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.allocate_ui_with_layout(
                Vec2::new(col_w, 24.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(RichText::new("X:").size(10.5).color(palette.muted));
                    ui.add(
                        egui::DragValue::new(&mut beat.x)
                            .speed(4.0)
                            .range(0.0..=99_000.0),
                    );
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(col_w, 24.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(RichText::new("Y:").size(10.5).color(palette.muted));
                    ui.add(
                        egui::DragValue::new(&mut beat.y)
                            .speed(4.0)
                            .range(0.0..=99_000.0),
                    );
                },
            );
        });

        if beat != original {
            self.command(Command::UpdateBeat { beat: beat.clone() });
        }

        ui.add_space(10.0);
        if let Some(scene_id) = beat.scene {
            let go_btn = primary_action_button(ui, "Go to Scene", accent, palette);
            if go_btn.clicked() {
                self.select(scene_id);
                self.view = View::Pages;
            }
        } else {
            let convert_btn = primary_action_button(ui, "Send Beat to Script", accent, palette);
            self.control_rects
                .insert("Inspector Send Beat to Script".into(), convert_btn.rect);
            if convert_btn.clicked() {
                self.convert_beat_to_scene(beat.id);
            }
        }

        let del_btn = dual_action_buttons(ui, "Delete Beat", "Duplicate", palette).0;
        self.control_rects
            .insert("Inspector Delete Beat".into(), del_btn.rect);
        if del_btn.clicked() {
            self.command(Command::DeleteBeat { id: beat.id });
            self.beat_selected = self.session.document.beats.first().map(|b| b.id);
        }
    }

    fn board_beat_list_tab(&mut self, ui: &mut egui::Ui, palette: theme::Palette, accent: Color32) {
        let beats = self.session.document.beats.clone();
        let filter = self.inspector_filter.trim().to_lowercase();

        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{} Beats", beats.len()))
                    .size(11.0)
                    .strong()
                    .color(palette.ink),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let btn = ui.small_button("+ New Beat");
                self.control_rects
                    .insert("Inspector Add Beat".into(), btn.rect);
                if btn.clicked() {
                    self.new_beat = true;
                }
            });
        });
        ui.add_space(6.0);

        let mut rendered = 0usize;
        for beat in &beats {
            if !filter.is_empty()
                && !beat.title.to_lowercase().contains(&filter)
                && !beat.body.to_lowercase().contains(&filter)
            {
                continue;
            }
            rendered += 1;
            let is_selected = self.beat_selected == Some(beat.id);
            let row_bg = if is_selected {
                accent.gamma_multiply(if self.dark { 0.22 } else { 0.14 })
            } else {
                palette.lane.gamma_multiply(0.5)
            };
            let frame_resp = egui::Frame::NONE
                .fill(row_bg)
                .corner_radius(0)
                .inner_margin(egui::Margin::symmetric(10, 8))
                .stroke(Stroke::new(
                    if is_selected { 1.2 } else { 0.6 },
                    if is_selected { accent } else { palette.line },
                ))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let c = if beat.color != Color::default()
                            && beat.color != Color(255, 255, 255)
                        {
                            color(beat.color)
                        } else {
                            accent
                        };
                        let (dot, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 3.5, c);
                        let title = if beat.title.trim().is_empty() {
                            "Untitled Beat"
                        } else {
                            beat.title.as_str()
                        };
                        ui.label(RichText::new(title).size(11.0).strong().color(palette.ink));
                        if beat.scene.is_some() {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(RichText::new("Linked").size(9.0).color(accent));
                                },
                            );
                        }
                    });
                    if !beat.body.trim().is_empty() {
                        ui.add_space(2.0);
                        let snippet: String = beat.body.chars().take(80).collect();
                        ui.label(RichText::new(snippet).size(10.0).color(palette.muted));
                    }
                });
            let click = ui.interact(
                frame_resp.response.rect,
                egui::Id::unique(("inspector-beat-item", beat.id)),
                Sense::click(),
            );
            self.control_rects.insert(
                format!("Inspector Beat {}", beat.id),
                frame_resp.response.rect,
            );
            if click.clicked() {
                self.beat_selected = Some(beat.id);
                self.inspector_tab = 0;
            }
            ui.add_space(4.0);
        }

        if rendered == 0 {
            empty_state(
                ui,
                "No Story Beats",
                "Add cards to your beat board to develop sequences and turning points.",
                palette,
            );
        }
    }

    fn board_stats_tab(&mut self, ui: &mut egui::Ui, palette: theme::Palette, accent: Color32) {
        let beats = &self.session.document.beats;
        let total = beats.len();
        let linked = beats.iter().filter(|b| b.scene.is_some()).count();
        let beat_words: usize = beats
            .iter()
            .map(|b| b.title.split_whitespace().count() + b.body.split_whitespace().count())
            .sum();
        let colored = beats
            .iter()
            .filter(|b| b.color != Color::default() && b.color != Color(255, 255, 255))
            .count();
        let progress = if total > 0 {
            linked as f32 / total as f32
        } else {
            0.0
        };

        ui.vertical_centered(|ui| {
            ui.add_space(6.0);
            let (ring_rect, _) = ui.allocate_exact_size(Vec2::splat(124.0), Sense::hover());
            paint_progress_ring(
                ui.painter(),
                ring_rect.center(),
                48.0,
                5.5,
                progress,
                palette.line,
                accent,
            );
            ui.painter().text(
                ring_rect.center() - Vec2::new(0.0, 8.0),
                Align2::CENTER_CENTER,
                format!("{linked}/{total}"),
                FontId::proportional(19.0),
                palette.ink,
            );
            ui.painter().text(
                ring_rect.center() + Vec2::new(0.0, 11.0),
                Align2::CENTER_CENTER,
                "Linked Beats",
                FontId::proportional(10.5),
                accent,
            );
        });

        ui.add_space(8.0);
        section_header(ui, "Beat Board Stats", None, palette, accent);
        stat_grid_row(
            ui,
            "Total Beats",
            &format_count(total),
            "Scene Linked",
            &format_count(linked),
            palette,
            accent,
        );
        stat_grid_row(
            ui,
            "Beat Words",
            &format_count(beat_words),
            "Color Coded",
            &format_count(colored),
            palette,
            accent,
        );
    }

    fn board_layout_tab(&mut self, ui: &mut egui::Ui, palette: theme::Palette, accent: Color32) {
        section_header(ui, "Canvas Arrangement", None, palette, accent);
        let arrange_btn = primary_action_button(ui, "Arrange Beats in Grid", accent, palette);
        self.control_rects
            .insert("Inspector Arrange Beats".into(), arrange_btn.rect);
        if arrange_btn.clicked() {
            self.arrange_beats_grid();
        }
        ui.add_space(4.0);
        ui.checkbox(&mut self.board_snap, "Snap Beats to Grid");

        ui.add_space(8.0);
        section_header(ui, "Board Magnification Zoom", None, palette, accent);

        let mut zoom_pct = (self.board_zoom * 100.0).round() as u32;
        if segmented_selector(
            ui,
            &[
                ("50%", 50u32),
                ("75%", 75u32),
                ("100%", 100u32),
                ("125%", 125u32),
                ("150%", 150u32),
            ],
            &mut zoom_pct,
            palette,
            accent,
            "board-zoom",
            &mut self.control_rects,
            None,
        ) {
            self.board_zoom = zoom_pct as f32 / 100.0;
        }
    }

    pub(crate) fn arrange_beats_grid(&mut self) {
        let beats = self.session.document.beats.clone();
        for (i, mut beat) in beats.into_iter().enumerate() {
            let target_x = 32.0 + (i % 3) as f32 * 320.0;
            let target_y = 32.0 + (i / 3) as f32 * 192.0;
            if (beat.x - target_x).abs() > 0.5 || (beat.y - target_y).abs() > 0.5 {
                beat.x = target_x;
                beat.y = target_y;
                self.command(Command::UpdateBeat { beat });
            }
        }
    }

    fn convert_beat_to_scene(&mut self, beat_id: Id) {
        let Some(beat) = self
            .session
            .document
            .beats
            .iter()
            .find(|b| b.id == beat_id)
            .cloned()
        else {
            return;
        };
        let last_id = self.session.document.paragraphs.last().map(|p| p.id);
        let heading = if beat.title.trim().is_empty() {
            "INT. NEW SCENE - DAY".to_string()
        } else {
            beat.title.trim().to_uppercase()
        };
        self.command(Command::Insert {
            after: last_id,
            kind: Element::SceneHeading,
            text: heading,
        });
        let scene_id = self.session.selected;
        if !beat.body.trim().is_empty() {
            self.command(Command::SceneMeta {
                id: scene_id,
                synopsis: beat.body.clone(),
                color: beat.color,
                omitted: false,
            });
            self.command(Command::Insert {
                after: Some(scene_id),
                kind: Element::Action,
                text: beat.body.clone(),
            });
        }
        let mut updated = beat;
        updated.scene = Some(scene_id);
        self.command(Command::UpdateBeat { beat: updated });
    }

    // =========================================================================
    // MODE 4: SCENE MAPPING MODE (`View::SceneMapping`)
    // =========================================================================
    fn inspector_scene_mapping_mode(
        &mut self,
        ui: &mut egui::Ui,
        tab: usize,
        palette: theme::Palette,
        accent: Color32,
    ) {
        match tab {
            0 => self.mapping_stats_tab(ui, palette, accent),
            1 => self.mapping_characters_tab(ui, palette, accent),
            _ => self.mapping_layout_tab(ui, palette, accent),
        }
    }

    #[allow(dead_code)]
    fn mapping_selected_scene_tab(
        &mut self,
        ui: &mut egui::Ui,
        palette: theme::Palette,
        accent: Color32,
    ) {
        let data = self.inspector_data();
        let scenes = data.scenes;
        let selected_id = self.session.selected;
        let sel_idx = self.session.document.index(selected_id);
        let scene = sel_idx
            .and_then(|idx| {
                scenes
                    .iter()
                    .find(|s| idx >= s.start && idx < s.end)
                    .cloned()
            })
            .or_else(|| scenes.first().cloned());
        let Some(scene) = scene else {
            empty_state(
                ui,
                "No Mapped Scene",
                "Add a Scene Heading to map Intention, Obstacle, and Reaction.",
                palette,
            );
            return;
        };

        section_header(
            ui,
            &format!("Scene {} · {}", scene.number, scene.heading),
            None,
            palette,
            accent,
        );

        let mut mapping: SceneMapping = self
            .session
            .document
            .scene_mappings
            .get(&scene.id)
            .cloned()
            .unwrap_or_default();
        let original = mapping.clone();

        for (label, hint, field_accent, text) in [
            (
                "INTENTION",
                "What drives the character entering this scene?",
                TEAL,
                &mut mapping.intention,
            ),
            (
                "OBSTACLE",
                "What conflict or force blocks that intention?",
                theme::secondary_accent(ui.visuals().dark_mode),
                &mut mapping.obstacle,
            ),
            (
                "REACTION",
                "What choice or turn propels the next scene?",
                Color32::from_rgb(122, 108, 200),
                &mut mapping.reaction,
            ),
        ] {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let (bar, _) = ui.allocate_exact_size(Vec2::new(4.0, 13.0), Sense::hover());
                ui.painter().rect_filled(bar, 0.0, field_accent);
                ui.label(RichText::new(label).size(10.0).strong().color(field_accent));
            });
            let edit = ui.add(
                egui::TextEdit::multiline(text)
                    .id(egui::Id::unique((
                        "inspector-mapping-field",
                        scene.id,
                        label,
                    )))
                    .hint_text(hint)
                    .font(FontId::proportional(11.0))
                    .desired_rows(3)
                    .desired_width(ui.available_width()),
            );
            self.control_rects
                .insert(format!("Inspector Mapping {label}"), edit.rect);
        }

        if mapping != original {
            self.command(Command::SetSceneMapping {
                scene: scene.id,
                mapping,
            });
        }

        ui.add_space(8.0);
        let (open_btn, arrange_btn) =
            dual_action_buttons(ui, "Open Scene in Script", "Arrange All", palette);
        self.control_rects
            .insert("Inspector Open Mapped Scene".into(), open_btn.rect);
        if open_btn.clicked() {
            self.select(scene.id);
            self.view = View::Pages;
        }
        if arrange_btn.clicked() {
            self.command(Command::ArrangeSceneMappings);
        }
    }

    #[allow(dead_code)]
    fn mapping_arc_navigator_tab(
        &mut self,
        ui: &mut egui::Ui,
        palette: theme::Palette,
        accent: Color32,
    ) {
        let scenes = self.session.document.index_cards();
        let current_id = self.current_scene().map(|s| s.id);
        let filter = self.inspector_filter.trim().to_lowercase();

        ui.horizontal(|ui| {
            ui.checkbox(&mut self.inspector_unmapped_only, "Incomplete Only");
        });
        ui.add_space(4.0);

        let mut select_scene = None;
        let mut rendered = 0usize;

        for scene in &scenes {
            let m = self
                .session
                .document
                .scene_mappings
                .get(&scene.id)
                .cloned()
                .unwrap_or_default();
            let has_i = !m.intention.trim().is_empty();
            let has_o = !m.obstacle.trim().is_empty();
            let has_r = !m.reaction.trim().is_empty();
            let count = usize::from(has_i) + usize::from(has_o) + usize::from(has_r);

            if self.inspector_unmapped_only && count == 3 {
                continue;
            }
            if !filter.is_empty()
                && !scene.heading.to_lowercase().contains(&filter)
                && !m.intention.to_lowercase().contains(&filter)
                && !m.obstacle.to_lowercase().contains(&filter)
                && !m.reaction.to_lowercase().contains(&filter)
            {
                continue;
            }

            rendered += 1;
            let is_current = current_id == Some(scene.id);
            let frame_resp = egui::Frame::NONE
                .fill(if is_current {
                    accent.gamma_multiply(0.18)
                } else {
                    palette.lane.gamma_multiply(0.55)
                })
                .corner_radius(0)
                .inner_margin(egui::Margin::symmetric(10, 8))
                .stroke(Stroke::new(
                    if is_current { 1.2 } else { 0.6 },
                    if is_current { accent } else { palette.line },
                ))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{} {}", scene.number, scene.heading))
                                .size(10.5)
                                .strong()
                                .color(palette.ink),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(
                                RichText::new(format!("{count}/3"))
                                    .size(9.5)
                                    .color(if count == 3 { accent } else { palette.muted }),
                            );
                            for (done, c) in [
                                (has_r, Color32::from_rgb(122, 108, 200)),
                                (has_o, theme::secondary_accent(ui.visuals().dark_mode)),
                                (has_i, TEAL),
                            ] {
                                let (dot, _) =
                                    ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                                ui.painter().circle_filled(
                                    dot.center(),
                                    3.0,
                                    if done {
                                        c
                                    } else {
                                        palette.line.gamma_multiply(0.8)
                                    },
                                );
                            }
                        });
                    });
                });
            let click = ui.interact(
                frame_resp.response.rect,
                egui::Id::unique(("inspector-map-nav", scene.id)),
                Sense::click(),
            );
            if click.clicked() {
                select_scene = Some(scene.id);
            }
            ui.add_space(4.0);
        }

        if rendered == 0 {
            empty_state(
                ui,
                "All Scenes Mapped",
                "All screenplay scenes currently satisfy the 3-part dramatic arc.",
                palette,
            );
        }

        if let Some(id) = select_scene {
            self.select(id);
            self.inspector_tab = 0;
        }
    }

    fn mapping_stats_tab(&mut self, ui: &mut egui::Ui, palette: theme::Palette, accent: Color32) {
        let scenes = self.session.document.index_cards();
        let total = scenes.len();
        let mut intentions = 0usize;
        let mut obstacles = 0usize;
        let mut reactions = 0usize;
        let mut complete = 0usize;

        for s in &scenes {
            if let Some(m) = self.session.document.scene_mappings.get(&s.id) {
                let i = !m.intention.trim().is_empty();
                let o = !m.obstacle.trim().is_empty();
                let r = !m.reaction.trim().is_empty();
                if i {
                    intentions += 1;
                }
                if o {
                    obstacles += 1;
                }
                if r {
                    reactions += 1;
                }
                if i && o && r {
                    complete += 1;
                }
            }
        }
        let progress = if total > 0 {
            complete as f32 / total as f32
        } else {
            0.0
        };

        ui.vertical_centered(|ui| {
            ui.add_space(6.0);
            let (ring_rect, _) = ui.allocate_exact_size(Vec2::splat(124.0), Sense::hover());
            paint_progress_ring(
                ui.painter(),
                ring_rect.center(),
                48.0,
                5.5,
                progress,
                palette.line,
                accent,
            );
            ui.painter().text(
                ring_rect.center() - Vec2::new(0.0, 8.0),
                Align2::CENTER_CENTER,
                format!("{complete}/{total}"),
                FontId::proportional(19.0),
                palette.ink,
            );
            ui.painter().text(
                ring_rect.center() + Vec2::new(0.0, 11.0),
                Align2::CENTER_CENTER,
                "Fully Mapped",
                FontId::proportional(10.5),
                accent,
            );
        });

        ui.add_space(8.0);
        section_header(ui, "Dramatic Arc Coverage", None, palette, accent);
        stat_grid_row(
            ui,
            "Scenes",
            &format_count(total),
            "Fully Mapped",
            &format_count(complete),
            palette,
            accent,
        );
        stat_grid_row(
            ui,
            "Intentions",
            &format_count(intentions),
            "Obstacles",
            &format_count(obstacles),
            palette,
            accent,
        );
        stat_grid_row(
            ui,
            "Reactions",
            &format_count(reactions),
            "Unmapped",
            &format_count(total.saturating_sub(complete)),
            palette,
            accent,
        );
    }

    fn mapping_characters_tab(
        &mut self,
        ui: &mut egui::Ui,
        palette: theme::Palette,
        accent: Color32,
    ) {
        let Some(scene) = self
            .current_scene()
            .or_else(|| self.session.document.index_cards().first().cloned())
        else {
            empty_state(
                ui,
                "No Active Scene",
                "Select a scene to view speaking characters.",
                palette,
            );
            return;
        };
        section_header(ui, "Characters in Mapped Scene", None, palette, accent);
        if scene.characters.is_empty() {
            empty_state(
                ui,
                "No Dialogue Cast",
                "No speaking characters appear in this mapped scene.",
                palette,
            );
        } else {
            for c in &scene.characters {
                egui::Frame::NONE
                    .fill(palette.lane.gamma_multiply(0.55))
                    .corner_radius(0)
                    .inner_margin(egui::Margin::symmetric(10, 8))
                    .stroke(Stroke::new(1.0, palette.line))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let (dot, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                            ui.painter().circle_filled(dot.center(), 3.5, accent);
                            ui.label(RichText::new(c).size(11.0).strong().color(palette.ink));
                        });
                    });
                ui.add_space(4.0);
            }
        }
    }

    fn mapping_layout_tab(&mut self, ui: &mut egui::Ui, palette: theme::Palette, accent: Color32) {
        section_header(ui, "Map Board Layout", None, palette, accent);
        let btn = primary_action_button(ui, "Arrange in Script Order", accent, palette);
        self.control_rects
            .insert("Inspector Arrange Scene Mapping".into(), btn.rect);
        if btn.clicked() {
            self.command(Command::ArrangeSceneMappings);
        }
        ui.add_space(4.0);
        ui.checkbox(&mut self.board_snap, "Snap Nodes to Grid");

        ui.add_space(8.0);
        section_header(ui, "Map Magnification Zoom", None, palette, accent);

        let mut zoom_pct = (self.scene_mapping_zoom * 100.0).round() as u32;
        if segmented_selector(
            ui,
            &[
                ("50%", 50u32),
                ("75%", 75u32),
                ("100%", 100u32),
                ("125%", 125u32),
                ("150%", 150u32),
            ],
            &mut zoom_pct,
            palette,
            accent,
            "mapping-zoom",
            &mut self.control_rects,
            None,
        ) {
            self.scene_mapping_zoom = zoom_pct as f32 / 100.0;
        }
    }

    // =========================================================================
    // SHARED SCENE & PRODUCTION EDITORS
    // =========================================================================
    fn render_scene_properties_editor(
        &mut self,
        ui: &mut egui::Ui,
        scene: &Scene,
        palette: theme::Palette,
        accent: Color32,
    ) {
        let setting = detect_scene_setting(&scene.heading);
        let time_str = detect_scene_time(&scene.heading);
        let badge_text = match (setting, time_str) {
            (Some(s), Some(t)) => Some(format!("{s} · {t}")),
            (Some(s), None) => Some(s.to_string()),
            (None, Some(t)) => Some(t.to_string()),
            _ => None,
        };

        section_header(
            ui,
            &format!(
                "Scene {}",
                if scene.number.is_empty() {
                    "Properties".to_string()
                } else {
                    format!("#{}", scene.number)
                }
            ),
            badge_text.as_deref(),
            palette,
            accent,
        );

        let mut heading = scene.heading.clone();
        let h_resp = ui.add(
            egui::TextEdit::singleline(&mut heading)
                .id(egui::Id::unique(("inspector-scene-heading", scene.id)))
                .hint_text("INT. LOCATION - DAY")
                .font(FontId::proportional(11.0))
                .align(egui::Align2::LEFT_TOP)
                .desired_width(ui.available_width()),
        );
        self.control_rects
            .insert("Inspector Scene Heading".into(), h_resp.rect);
        if h_resp.changed() {
            self.command(Command::SetText {
                id: scene.id,
                text: heading,
            });
        }

        ui.add_space(6.0);
        let mut synopsis = scene.synopsis.clone();
        let mut omitted = scene.omitted;
        let mut new_color = scene.color;

        let syn_resp = ui.add(
            egui::TextEdit::multiline(&mut synopsis)
                .id(egui::Id::unique(("inspector-scene-synopsis", scene.id)))
                .hint_text("Scene synopsis / index card summary…")
                .font(FontId::proportional(11.0))
                .desired_rows(3)
                .desired_width(ui.available_width()),
        );
        self.control_rects
            .insert("Inspector Scene Synopsis".into(), syn_resp.rect);

        ui.add_space(6.0);
        ui.checkbox(&mut omitted, "Omit Scene from Script");

        ui.add_space(6.0);
        ui.label(RichText::new("Scene Color").size(10.5).color(palette.muted));
        if let Some(c) =
            color_swatch_picker(ui, scene.color, "scene-color", &mut self.control_rects)
        {
            new_color = c;
        }

        if synopsis != scene.synopsis || omitted != scene.omitted || new_color != scene.color {
            self.command(Command::SceneMeta {
                id: scene.id,
                synopsis,
                color: new_color,
                omitted,
            });
        }
    }

    fn render_scene_production_editor(
        &mut self,
        ui: &mut egui::Ui,
        scene: &Scene,
        palette: theme::Palette,
        accent: Color32,
    ) {
        section_header(ui, "Production & Breakdown", None, palette, accent);
        let mut prod: SceneProduction = self
            .session
            .document
            .production
            .get(&scene.id)
            .cloned()
            .unwrap_or_default();
        let original = prod.clone();

        form_row_text(ui, "Act:", &mut prod.act, "Act I", palette);

        // Story Day
        let avail = ui.available_width();
        let label_w = 76.0;
        let input_w = (avail - label_w - 6.0).max(60.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.allocate_ui_with_layout(
                Vec2::new(label_w, 24.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(RichText::new("Story Day:").size(10.5).color(palette.muted));
                },
            );
            ui.add_sized(
                Vec2::new(input_w, 24.0),
                egui::DragValue::new(&mut prod.story_day).range(0..=3650),
            );
        });
        ui.add_space(4.0);

        form_row_text(ui, "Time:", &mut prod.time_of_day, "DAY / NIGHT", palette);

        // Est. Runtime
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.allocate_ui_with_layout(
                Vec2::new(label_w, 24.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(RichText::new("Est. Secs:").size(10.5).color(palette.muted));
                },
            );
            ui.add_sized(
                Vec2::new(input_w, 24.0),
                egui::DragValue::new(&mut prod.running_seconds)
                    .speed(5.0)
                    .range(0..=36_000)
                    .suffix("s"),
            );
        });
        ui.add_space(4.0);

        // Set Type checkbox
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.allocate_ui_with_layout(
                Vec2::new(label_w, 24.0),
                egui::Layout::left_to_right(egui::Align::Center),
                |ui| {
                    ui.label(RichText::new("Set Type:").size(10.5).color(palette.muted));
                },
            );
            ui.checkbox(&mut prod.studio, "Studio Stage");
        });
        ui.add_space(6.0);

        if prod != original {
            self.command(Command::SetProduction {
                scene: scene.id,
                properties: prod,
            });
        }

        ui.add_space(4.0);
        section_header(ui, "Breakdown Elements", None, palette, accent);

        ui.horizontal(|ui| {
            let cat_w = 88.0;
            let btn_w = 26.0;
            let item_w = (ui.available_width() - cat_w - btn_w - 12.0).max(50.0);

            egui::ComboBox::from_id_salt(("inspector-tag-cat", scene.id))
                .selected_text(&self.tag_category)
                .width(cat_w)
                .show_ui(ui, |ui| {
                    for cat in [
                        "Props",
                        "Cast",
                        "Extras",
                        "Wardrobe",
                        "Makeup",
                        "Vehicles",
                        "SFX",
                        "VFX",
                        "Sound",
                        "Set Dressing",
                        "Stunts",
                        "Animals",
                    ] {
                        ui.selectable_value(&mut self.tag_category, cat.to_string(), cat);
                    }
                });

            let item_edit = ui.add(
                egui::TextEdit::singleline(&mut self.tag_item)
                    .hint_text("Tag item…")
                    .font(FontId::proportional(11.0))
                    .desired_width(item_w),
            );

            let add_tag = ui.add_sized(
                Vec2::new(btn_w, 24.0),
                egui::Button::new(RichText::new("+").color(Color32::TRANSPARENT)),
            );
            icons::draw(
                ui.painter(),
                Rect::from_center_size(add_tag.rect.center(), Vec2::splat(12.0)),
                Icon::Plus,
                ui.style().interact(&add_tag).fg_stroke.color,
                palette.chrome,
            );
            if (add_tag.clicked()
                || (item_edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter))))
                && !self.tag_item.trim().is_empty()
            {
                let item = self.tag_item.trim().to_owned();
                self.tag_item.clear();
                self.command(Command::AddTag {
                    paragraph: scene.id,
                    category: self.tag_category.clone(),
                    item,
                });
            }
        });

        let scene_tags: Vec<_> = self
            .session
            .document
            .tags
            .iter()
            .filter(|t| {
                self.session
                    .document
                    .index(t.paragraph)
                    .is_some_and(|i| i >= scene.start && i < scene.end)
            })
            .cloned()
            .collect();

        let mut delete_tag = None;
        if !scene_tags.is_empty() {
            ui.add_space(4.0);
            for t in scene_tags {
                egui::Frame::NONE
                    .fill(palette.lane.gamma_multiply(0.45))
                    .corner_radius(0)
                    .inner_margin(egui::Margin::symmetric(8, 5))
                    .stroke(Stroke::new(1.0, palette.line))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            egui::Frame::NONE
                                .fill(accent.gamma_multiply(0.18))
                                .corner_radius(0)
                                .inner_margin(egui::Margin::symmetric(5, 1))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(&t.category).size(9.0).strong().color(accent),
                                    );
                                });
                            ui.label(RichText::new(&t.item).size(10.5).color(palette.ink));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let remove = ui.small_button(
                                        RichText::new("×").color(Color32::TRANSPARENT),
                                    );
                                    icons::draw(
                                        ui.painter(),
                                        Rect::from_center_size(
                                            remove.rect.center(),
                                            Vec2::splat(10.0),
                                        ),
                                        Icon::Close,
                                        ui.style().interact(&remove).fg_stroke.color,
                                        palette.chrome,
                                    );
                                    if remove.clicked() {
                                        delete_tag = Some(t.id);
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(3.0);
            }
        }
        if let Some(id) = delete_tag {
            self.command(Command::DeleteTag { id });
        }
    }
}
