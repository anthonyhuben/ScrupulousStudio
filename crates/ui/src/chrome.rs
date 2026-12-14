//! Screenplay editor chrome and layout, drawn independently with Scrupulous Screenplay.
use crate::icons::{self, FormattingIcon, Icon, WindowIcon};
use crate::*;
use egui::{pos2, vec2};
use scrupulous_switcher::pdf::RasterPdfMode;

pub(crate) const TITLE_TOOLBAR_ICON_SIZE: f32 = 18.0;
pub(crate) const TITLE_TOOLBAR_FORMAT_ICON_SIZE: f32 = 22.0;
const MAIN_TOOLBAR_ICON_SIZE: f32 = TITLE_TOOLBAR_ICON_SIZE;
pub(crate) const MAIN_TOOLBAR_FORMAT_ICON_SIZE: f32 = TITLE_TOOLBAR_FORMAT_ICON_SIZE;

const TIMELINE_SCENE_COLORS: [Color; 12] = [
    Color(221, 156, 221),
    Color(231, 92, 119),
    Color(244, 171, 96),
    Color(233, 207, 109),
    Color(148, 193, 107),
    Color(136, 200, 184),
    Color(101, 167, 231),
    Color(158, 175, 216),
    Color(175, 151, 228),
    Color(177, 140, 129),
    Color(192, 192, 192),
    Color(143, 150, 26),
];

fn timeline_theme_colors(
    page: theme::Palette,
    track: theme::Palette,
) -> [(Color32, Color32, Color32); 4] {
    let role = |value: Option<[u8; 3]>, fallback| {
        value.map_or(fallback, |[r, g, b]| Color32::from_rgb(r, g, b))
    };
    [
        role(page.details.scene, page.paper_ink),
        role(page.details.secondary, page.paper_selection()),
        role(page.details.notes, page.canvas),
        role(page.details.accent, page.paper_muted),
    ]
    .map(|accent| {
        let border = theme::contrasting_color(accent, track.lane, 3.0);
        let fill = track.lane.lerp_to_gamma(border, 0.32);
        let ink = theme::contrasting_color(track.ink, fill, 4.5);
        (fill, border, ink)
    })
}

fn uses_literal_fdx_text(document: &scrupulous_studio_doc::Document) -> bool {
    document
        .fdx_source
        .as_ref()
        .is_some_and(|source| !source.editable_emphasis)
}

fn editor_emphasis_base(
    document: &scrupulous_studio_doc::Document,
    paragraph: &scrupulous_studio_doc::Paragraph,
) -> scrupulous_studio_doc::TextStyle {
    if uses_literal_fdx_text(document)
        || paragraph.style_override
        || !paragraph.style_ranges.is_empty()
    {
        document.paragraph_style(paragraph)
    } else {
        Default::default()
    }
}

pub(crate) fn middle_ellipsize(ui: &egui::Ui, text: &str, max_width: f32, size: f32) -> String {
    let font = FontId::proportional(size);
    let color = Color32::WHITE;
    if ui
        .painter()
        .layout_no_wrap(text.to_owned(), font.clone(), color)
        .size()
        .x
        <= max_width
    {
        return text.to_owned();
    }
    let boundaries: Vec<_> = text
        .char_indices()
        .map(|(byte, _)| byte)
        .chain(std::iter::once(text.len()))
        .collect();
    let len = boundaries.len() - 1;
    let mut low = 2;
    let mut high = len.saturating_sub(1);
    let mut best = "...".to_owned();
    while low <= high {
        let kept = low + (high - low) / 2;
        let candidate = format!(
            "{}...{}",
            &text[..boundaries[kept.div_ceil(2)]],
            &text[boundaries[len - kept / 2]..]
        );
        let width = ui
            .painter()
            .layout_no_wrap(candidate.clone(), font.clone(), color)
            .size()
            .x;
        if width <= max_width {
            best = candidate;
            low = kept + 1;
        } else {
            high = kept - 1;
        }
    }
    best
}

pub(crate) fn keycap_width(painter: &egui::Painter, label: &str, palette: theme::Palette) -> f32 {
    if matches!(label, "↑" | "↓") {
        return 20.0;
    }
    painter
        .layout_no_wrap(label.to_owned(), FontId::proportional(8.5), palette.ink)
        .size()
        .x
        + 12.0
}

pub(crate) fn paint_keycap(
    painter: &egui::Painter,
    x: f32,
    center_y: f32,
    label: &str,
    palette: theme::Palette,
) -> f32 {
    let arrow = matches!(label, "↑" | "↓");
    let galley = (!arrow)
        .then(|| painter.layout_no_wrap(label.to_owned(), FontId::proportional(8.5), palette.ink));
    let width = galley
        .as_ref()
        .map_or(20.0, |galley| galley.size().x + 12.0);
    let rect = Rect::from_center_size(Pos2::new(x + width * 0.5, center_y), Vec2::new(width, 16.0));
    painter.rect_filled(
        rect.translate(Vec2::new(0.0, 1.0)),
        3.0,
        Color32::BLACK.gamma_multiply(0.18),
    );
    painter.rect_filled(rect, 3.0, palette.lane);
    painter.rect_stroke(
        rect,
        3.0,
        Stroke::new(1.0, palette.line),
        egui::StrokeKind::Inside,
    );
    if arrow {
        let center = rect.center();
        let stroke = Stroke::new(1.2, palette.ink);
        if label == "↑" {
            painter.line_segment(
                [
                    Pos2::new(center.x, center.y + 3.0),
                    Pos2::new(center.x, center.y - 3.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - 3.0, center.y),
                    Pos2::new(center.x, center.y - 3.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x + 3.0, center.y),
                    Pos2::new(center.x, center.y - 3.0),
                ],
                stroke,
            );
        } else {
            painter.line_segment(
                [
                    Pos2::new(center.x, center.y - 3.0),
                    Pos2::new(center.x, center.y + 3.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x - 3.0, center.y),
                    Pos2::new(center.x, center.y + 3.0),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    Pos2::new(center.x + 3.0, center.y),
                    Pos2::new(center.x, center.y + 3.0),
                ],
                stroke,
            );
        }
    } else if let Some(galley) = galley {
        painter.galley(rect.center() - galley.size() * 0.5, galley, palette.ink);
    }
    width
}

fn status_hint_text_width(painter: &egui::Painter, text: &str, palette: theme::Palette) -> f32 {
    painter
        .layout_no_wrap(text.to_owned(), FontId::proportional(9.5), palette.muted)
        .size()
        .x
}

fn paint_status_hint_text(
    painter: &egui::Painter,
    x: f32,
    center_y: f32,
    text: &str,
    palette: theme::Palette,
) -> f32 {
    let galley = painter.layout_no_wrap(text.to_owned(), FontId::proportional(9.5), palette.muted);
    let width = galley.size().x;
    painter.galley(
        Pos2::new(x, center_y - galley.size().y * 0.5),
        galley,
        palette.muted,
    );
    width
}

fn paint_status_key_hint(
    painter: &egui::Painter,
    center: Pos2,
    after_tab: &str,
    after_enter: &str,
    command_key: &str,
    palette: theme::Palette,
    max_width: f32,
) {
    let tab_text = format!("{after_tab},");
    let enter_text = format!("{after_enter},");
    let hints = [
        ("Tab", tab_text.as_str()),
        ("Enter", enter_text.as_str()),
        (command_key, "hold for Elements"),
    ];
    let gap = 4.0;
    let mut total_width = 0.0;
    let mut count = 0;
    for (key, text) in hints {
        let group_width = keycap_width(painter, key, palette)
            + status_hint_text_width(painter, text, palette)
            + gap;
        let width = total_width + group_width + if count > 0 { gap } else { 0.0 };
        if width > max_width {
            break;
        }
        total_width = width;
        count += 1;
    }
    let mut x = center.x - total_width * 0.5;
    for (key, text) in hints.into_iter().take(count) {
        x += paint_keycap(painter, x, center.y, key, palette) + gap;
        x += paint_status_hint_text(painter, x, center.y, text, palette) + gap;
    }
}

use egui::{Align2, CornerRadius, Pos2, Rect, Response, Sense, Stroke};

pub(crate) fn control_with_icon_tint(
    ui: &mut egui::Ui,
    rect: Rect,
    label: &str,
    icon: Icon,
    palette: theme::Palette,
    ink: Color32,
    toolbar: bool,
) -> Response {
    let response = ui.interact(
        rect,
        egui::Id::unique(("fd13-control", label)),
        Sense::click(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    if response.hovered() {
        ui.painter()
            .rect_filled(rect.shrink(2.0), 4, palette.ink.gamma_multiply(0.05));
    }
    let center = if toolbar {
        Pos2::new(rect.center().x, rect.top() + 13.0)
    } else {
        rect.center()
    };
    let icon_rect = Rect::from_center_size(center, Vec2::splat(20.0));
    if icon == Icon::Timer && !toolbar {
        let now = ui.input(|i| i.time);
        let ticking = response.hovered() && ui.style().animation_time > 0.0;
        let elapsed = ui.ctx().data_mut(|data| {
            let started =
                data.get_temp_mut_or_default::<Option<f64>>(response.id.with("timer-hover"));
            if ticking {
                (now - *started.get_or_insert(now)).max(0.0)
            } else {
                *started = None;
                0.0
            }
        });
        let ticks = elapsed / 0.25;
        let tick_progress = (ticks.fract() as f32 / 0.32).min(1.0);
        if ticking {
            if tick_progress < 1.0 {
                ui.ctx().request_repaint();
            } else {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(
                        (1.0 - ticks.fract()) * 0.25,
                    ));
            }
        }
        let turns = (ticks.floor().rem_euclid(144.0) as f32
            + egui::emath::ease_in_ease_out(tick_progress))
            / 12.0;
        icons::draw_timer(ui.painter(), icon_rect, ink, turns);
    } else if icon == Icon::Soundscapes && !toolbar {
        let animations_enabled = ui.style().animation_time > 0.0;
        let dancing = response.hovered() && animations_enabled;
        let blend = ui.ctx().animate_bool_with_time(
            response.id.with("soundscapes-dance"),
            dancing,
            if animations_enabled { 0.16 } else { 0.0 },
        );
        let blend = egui::emath::ease_in_ease_out(blend);
        let now = ui.input(|i| i.time);
        let elapsed = ui.ctx().data_mut(|data| {
            let started =
                data.get_temp_mut_or_default::<Option<f64>>(response.id.with("soundscapes-beat"));
            if dancing || blend > 0.0 {
                (now - *started.get_or_insert(now)).max(0.0)
            } else {
                *started = None;
                0.0
            }
        });
        if blend < 1.0 {
            icons::draw(
                ui.painter(),
                icon_rect,
                icon,
                ink.gamma_multiply(1.0 - blend),
                palette.chrome,
            );
        }
        if blend > 0.0 {
            ui.ctx().request_repaint();
            // A visual 120 BPM rhythm, with a two-beat loop for alternating sway.
            let beats = (elapsed.rem_euclid(1.0) * 2.0) as f32;
            icons::draw_dancing_note(
                ui.painter(),
                icon_rect,
                ink.gamma_multiply(blend),
                beats,
                blend,
            );
        }
    } else if icon == Icon::Focus && !toolbar {
        let progress = ui.ctx().animate_bool_with_time(
            response.id.with("focus-dart"),
            response.hovered(),
            if ui.style().animation_time > 0.0 {
                0.6
            } else {
                0.0
            },
        );
        icons::draw_focus(
            ui.painter(),
            icon_rect,
            ink,
            egui::emath::ease_in_ease_out(progress),
        );
    } else {
        icons::draw(ui.painter(), icon_rect, icon, ink, palette.chrome);
    }
    if toolbar {
        let size = (9.5 * (ui.max_rect().width() / 1410.0).min(1.0)).clamp(8.0, 9.5);
        ui.painter().text(
            Pos2::new(rect.center().x, rect.top() + 35.0),
            Align2::CENTER_CENTER,
            label,
            FontId::proportional(size),
            ink,
        );
    }
    response
}
pub(crate) fn draw_formatting_icon(
    ui: &egui::Ui,
    response: &Response,
    rect: Rect,
    icon: FormattingIcon,
    ink: Color32,
    active: bool,
) {
    let amount = ui.ctx().animate_bool_with_time(
        response.id.with("format-style"),
        active || response.hovered(),
        if ui.style().animation_time > 0.0 && response.enabled() {
            0.28
        } else {
            0.0
        },
    );
    icons::draw_formatting(
        ui.painter(),
        rect,
        ink,
        icon,
        egui::emath::ease_in_ease_out(amount),
    );
}

pub(crate) fn print_hover_progress(ui: &egui::Ui, response: &Response) -> f32 {
    let ejecting = response.hovered() && response.enabled() && ui.style().animation_time > 0.0;
    let now = ui.input(|input| input.time);
    let progress = ui.ctx().data_mut(|data| {
        let started =
            data.get_temp_mut_or_default::<Option<f64>>(response.id.with("page-ejection"));
        if ejecting {
            ((now - *started.get_or_insert(now)) / 0.6).clamp(0.0, 1.0) as f32
        } else {
            *started = None;
            1.0
        }
    });
    if progress < 1.0 {
        ui.ctx().request_repaint();
    }
    egui::emath::ease_in_ease_out(progress)
}

fn history_hover_turns(ui: &egui::Ui, response: &Response) -> f32 {
    const DURATION: f64 = 1.4;
    let animations_enabled = response.enabled() && ui.style().animation_time > 0.0;
    let now = ui.input(|input| input.time);
    let started = ui.ctx().data_mut(|data| {
        let (was_hovered, started) =
            data.get_temp_mut_or_default::<(bool, Option<f64>)>(response.id.with("history-spin"));
        if animations_enabled && response.hovered() && !*was_hovered && started.is_none() {
            *started = Some(now);
        }
        *was_hovered = response.hovered();
        if !animations_enabled || started.is_some_and(|start| now - start >= DURATION) {
            *started = None;
        }
        *started
    });
    if let Some(started) = started {
        // Finish the full turn even when the pointer leaves the button early.
        ui.ctx().request_repaint();
        egui::emath::ease_in_ease_out(((now - started) / DURATION).clamp(0.0, 1.0) as f32)
    } else {
        0.0
    }
}

/// Shared hover animations for controls used in both writing and Storyboard toolbars.
pub(crate) fn draw_toolbar_icon(
    ui: &egui::Ui,
    response: &Response,
    rect: Rect,
    icon: Icon,
    ink: Color32,
    background: Color32,
) {
    let animations_enabled = response.enabled() && ui.style().animation_time > 0.0;
    let hovered = response.hovered() && response.enabled();
    match icon {
        Icon::Views | Icon::Open | Icon::Save => {
            let (key, duration) = match icon {
                Icon::Views => ("windowpane-open", 0.9),
                Icon::Open => ("folder-open", 0.2),
                _ => ("save-insert", 0.48),
            };
            let active = hovered && (icon != Icon::Views || animations_enabled);
            let progress = ui.ctx().animate_bool_with_time(
                response.id.with(key),
                active,
                if animations_enabled { duration } else { 0.0 },
            );
            let progress = egui::emath::ease_in_ease_out(progress);
            match icon {
                Icon::Views => icons::draw_views(ui.painter(), rect, ink, progress),
                Icon::Open => {
                    icons::draw_open_folder(ui.painter(), rect, ink, background, progress)
                }
                _ => icons::draw_save(ui.painter(), rect, ink, background, progress),
            }
        }
        Icon::Undo | Icon::Redo => {
            icons::draw_history(
                ui.painter(),
                rect,
                ink,
                icon == Icon::Redo,
                history_hover_turns(ui, response),
            );
        }
        Icon::WriterPreferences => {
            let now = ui.input(|input| input.time);
            let elapsed = ui.ctx().data_mut(|data| {
                let started = data
                    .get_temp_mut_or_default::<Option<f64>>(response.id.with("cursive-writing"));
                if hovered && animations_enabled {
                    Some((now - *started.get_or_insert(now)).max(0.0) as f32)
                } else {
                    *started = None;
                    None
                }
            });
            if elapsed.is_some_and(|time| time < icons::WRITER_PREFERENCES_ANIMATION_SECONDS) {
                ui.ctx().request_repaint();
            }
            icons::draw_writer_preferences(ui.painter(), rect, ink, elapsed);
        }
        _ => icons::draw(ui.painter(), rect, icon, ink, background),
    }
}

fn chevron(ui: &egui::Ui, x: f32, y: f32, c: Color32) {
    icons::draw_symbol(
        ui.painter(),
        Rect::from_min_max(Pos2::new(x - 2.5, y - 1.5), Pos2::new(x + 2.5, y + 1.0)),
        icons::Symbol::ChevronDown,
        c,
    );
}
pub(crate) fn toolbar_btn(
    ui: &mut egui::Ui,
    rect: Rect,
    label: &str,
    palette: theme::Palette,
    active: bool,
) -> Response {
    let response = ui.interact(rect, egui::Id::unique(("fd13-tb", label)), Sense::click());
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, response.enabled(), label));
    paint_toolbar_button(ui, &response, palette, active);
    response
}

fn paint_toolbar_button(ui: &egui::Ui, response: &Response, palette: theme::Palette, active: bool) {
    let rect = response.rect;
    let is_dark = palette.chrome.r() < 128;
    let bg = if palette.follows_page {
        if active || response.is_pointer_button_down_on() {
            palette.ui_fill(0.18)
        } else if response.hovered() {
            palette.lane
        } else {
            Color32::TRANSPARENT
        }
    } else if active {
        if is_dark {
            Color32::from_white_alpha(28)
        } else {
            Color32::from_black_alpha(12)
        }
    } else if response.is_pointer_button_down_on() {
        if is_dark {
            Color32::from_white_alpha(28)
        } else {
            Color32::from_black_alpha(16)
        }
    } else if response.hovered() {
        if is_dark {
            Color32::from_white_alpha(18)
        } else {
            Color32::from_black_alpha(9)
        }
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, 6.0, bg);
    if active || response.hovered() || response.is_pointer_button_down_on() {
        ui.painter().rect_stroke(
            rect,
            6.0,
            Stroke::new(
                0.8,
                palette
                    .line
                    .gamma_multiply(if active { 0.85 } else { 0.55 }),
            ),
            egui::StrokeKind::Inside,
        );
    }
}

pub(crate) fn workspace_toolbar_btn(
    ui: &mut egui::Ui,
    rect: Rect,
    label: &str,
    palette: theme::Palette,
    active: bool,
) -> Response {
    let response = toolbar_btn(ui, rect, label, palette, active);
    if active && !palette.follows_page {
        ui.painter().rect_filled(
            rect,
            6.0,
            palette.chrome.lerp_to_gamma(palette.accent, 0.18),
        );
    }
    if active || response.hovered() || response.is_pointer_button_down_on() {
        ui.painter().rect_stroke(
            rect,
            6.0,
            Stroke::new(0.8, palette.accent),
            egui::StrokeKind::Inside,
        );
    }
    response
}

fn element_icon(name: &str) -> Icon {
    match name {
        "Scene Heading" => Icon::ElementSceneHeading,
        "Action" => Icon::ElementAction,
        "Character" => Icon::ElementCharacter,
        "Dialogue" => Icon::ElementDialogue,
        "Parenthetical" => Icon::ElementParenthetical,
        "Transition" => Icon::ElementTransition,
        "Shot" => Icon::ElementShot,
        "General" => Icon::ElementGeneral,
        "Centered" => Icon::ElementCentered,
        "Lyrics" => Icon::ElementLyrics,
        "Chapter Title" => Icon::Title,
        "Chapter Subtitle" => Icon::ElementShot,
        "Part Heading" => Icon::Board,
        "First Paragraph" => Icon::ElementAction,
        "Body Text" => Icon::ElementGeneral,
        "Poetry / Verse" => Icon::ElementLyrics,
        "Flush Paragraph" => Icon::ElementAction,
        "Scene Break" | "Section Separator" => Icon::ElementCentered,
        "Block Quote" => Icon::ElementDialogue,
        "Epigraph" => Icon::ElementParenthetical,
        "Attribution" => Icon::ElementTransition,
        "Dedication" => Icon::ElementCentered,
        "The End" => Icon::ElementCentered,
        "Note" => Icon::Feedback,
        _ => Icon::ElementAction,
    }
}

fn icon_menu_item(
    ui: &mut egui::Ui,
    label: &str,
    icon: Icon,
    palette: theme::Palette,
    selected: bool,
    id_salt: &'static str,
) -> Response {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(220.0, ui.spacing().interact_size.y),
        Sense::click(),
    );
    let response = ui.interact(rect, egui::Id::unique((id_salt, label)), Sense::click());
    if selected || response.hovered() {
        let fill = if palette.chrome.r() < 128 {
            Color32::from_white_alpha(if selected { 28 } else { 18 })
        } else {
            Color32::from_black_alpha(if selected { 12 } else { 8 })
        };
        ui.painter().rect_filled(rect, 4.0, fill);
    }
    icons::draw(
        ui.painter(),
        Rect::from_center_size(rect.left_center() + Vec2::new(12.0, 0.0), Vec2::splat(16.0)),
        icon,
        if selected { palette.ink } else { palette.muted },
        palette.chrome,
    );
    ui.painter().text(
        rect.left_center() + Vec2::new(28.0, 0.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(13.0),
        palette.ink,
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    response
}

fn menu_option_with_icon<R>(
    ui: &mut egui::Ui,
    icon: Icon,
    palette: theme::Palette,
    selected: bool,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let (slot, _) = ui.allocate_exact_size(
            Vec2::new(16.0, ui.spacing().interact_size.y),
            Sense::hover(),
        );
        icons::draw(
            ui.painter(),
            Rect::from_center_size(slot.center(), Vec2::splat(15.0)),
            icon,
            if selected { palette.ink } else { palette.muted },
            palette.chrome,
        );
        add_contents(ui)
    })
    .inner
}

fn element_menu_item(
    ui: &mut egui::Ui,
    label: &str,
    icon: Icon,
    palette: theme::Palette,
    selected: bool,
) -> Response {
    icon_menu_item(ui, label, icon, palette, selected, "fd13-element")
}
fn tb_double_arrow(painter: &egui::Painter, x: f32, y: f32, c: Color32) {
    icons::draw_symbol(
        painter,
        Rect::from_center_size(Pos2::new(x, y), Vec2::new(5.0, 9.0)),
        icons::Symbol::DoubleArrow,
        c,
    );
}
pub(crate) fn native_slider(
    ui: &mut egui::Ui,
    rect: Rect,
    value: &mut f32,
    range: [f32; 2],
    label: &str,
    palette: theme::Palette,
) {
    let response = ui.interact(
        rect,
        egui::Id::unique(("fd13-slider", label)),
        Sense::click_and_drag(),
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Slider, true, label));
    let left = rect.left() + 7.0;
    let right = rect.right() - 7.0;
    if (response.clicked() || response.dragged())
        && let Some(pos) = response.interact_pointer_pos()
    {
        *value =
            range[0] + ((pos.x - left) / (right - left)).clamp(0.0, 1.0) * (range[1] - range[0]);
    }
    let x = left + ((*value - range[0]) / (range[1] - range[0])).clamp(0.0, 1.0) * (right - left);
    let y = rect.center().y;
    ui.painter().line_segment(
        [Pos2::new(left, y), Pos2::new(right, y)],
        Stroke::new(2.0, palette.line.gamma_multiply(0.75)),
    );
    ui.painter()
        .circle_filled(Pos2::new(x, y + 0.6), 6.0, Color32::from_black_alpha(25));
    ui.painter()
        .circle_filled(Pos2::new(x, y), 5.5, palette.accent);
    ui.painter()
        .circle_filled(Pos2::new(x, y), 2.0, Color32::WHITE);
    ui.painter().circle_stroke(
        Pos2::new(x, y),
        5.5,
        Stroke::new(0.6, Color32::from_black_alpha(35)),
    );
    response.on_hover_text(label);
}
impl ScriptApp {
    pub(crate) fn palette(&self) -> theme::Palette {
        let ui_color = self.effective_ui_color();
        let shows_document_paper = matches!(
            self.view,
            View::Writing | View::Pages | View::TitlePage | View::SubtitleEditor
        );
        let mut palette = if shows_document_paper || ui_color.source == crate::UiColorSource::Page {
            self.document_palette()
        } else {
            theme::Palette::new(self.theme_mode)
        };

        if self.view == View::TitlePage && !self.theme_mode.is_dark() {
            palette.chrome = Color32::from_rgb(250, 251, 252);
        }
        palette = palette.with_ui_color(ui_color);
        if palette.follows_page && !shows_document_paper {
            palette.canvas = palette.lane;
        }
        if self.view == View::SubtitleEditor {
            let paper_accent = crate::theme::accent_color(palette.has_dark_paper());
            palette.selection = theme::selection_fill(palette.paper, paper_accent);
        }
        if self.uses_storyboard_appearance() && !matches!(self.view, View::Home | View::Projects) {
            palette.selection = theme::selection_fill(palette.chrome, palette.accent);
        }
        palette
    }
    pub(crate) fn toolbar_icon_tint(&self, palette: theme::Palette, available: bool) -> Color32 {
        match self.toolbar_icon_color {
            crate::ToolbarIconColor::Page if !palette.follows_page => {
                let page = self.document_palette();
                let tint = theme::contrasting_color(page.paper_ink, palette.chrome, 3.0);
                if available {
                    tint
                } else {
                    Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), 165)
                }
            }
            crate::ToolbarIconColor::Custom([r, g, b]) => {
                let tint =
                    theme::contrasting_color(Color32::from_rgb(r, g, b), palette.chrome, 3.0);
                if available {
                    tint
                } else {
                    Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), 165)
                }
            }
            crate::ToolbarIconColor::App | crate::ToolbarIconColor::Page => {
                if available {
                    palette.ink
                } else {
                    palette.muted
                }
            }
        }
    }

    pub(crate) fn workspace_toolbar_button(
        &mut self,
        ui: &mut egui::Ui,
        rect: Rect,
        label: &str,
        icon: icons::Icon,
        enabled: bool,
        active: bool,
    ) -> egui::Response {
        let palette = self.palette();
        let response = ui
            .add_enabled_ui(enabled, |ui| {
                workspace_toolbar_btn(ui, rect, label, palette, active)
            })
            .inner;
        self.control_rects.insert(label.into(), rect);
        let icon_center = if icon == icons::Icon::Views {
            rect.center() - vec2(6.0, 0.0)
        } else {
            rect.center()
        };
        draw_toolbar_icon(
            ui,
            &response,
            Rect::from_center_size(icon_center, Vec2::splat(TITLE_TOOLBAR_ICON_SIZE)),
            icon,
            self.toolbar_icon_tint(
                theme::Palette {
                    ink: if active { palette.accent } else { palette.ink },
                    ..palette
                },
                response.enabled(),
            ),
            palette.chrome,
        );
        if icon == icons::Icon::Views {
            icons::draw_symbol(
                ui.painter(),
                Rect::from_center_size(pos2(rect.right() - 10.0, rect.center().y), vec2(5.0, 2.5)),
                icons::Symbol::ChevronDown,
                self.toolbar_icon_tint(palette, response.enabled()),
            );
        }
        response.on_hover_text(label)
    }

    pub fn subtitle_video_mode_toolbar(
        &mut self,
        root: &mut egui::Ui,
        state: SubtitleVideoToolbarState,
    ) -> Option<SubtitleVideoToolbarAction> {
        use SubtitleVideoToolbarAction::*;

        self.control_rects.clear();
        let palette = self.palette();
        let enabled = self.close_dialog.is_none();
        Panel::top("subtitle-video-toolbar")
            .resizable(false)
            .frame(Frame::NONE.fill(palette.chrome))
            .show(root, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.add_enabled_ui(enabled, |ui| {
                    let title_rect = self.window_controls(ui, palette);
                    let width = ui.available_width();
                    let compact = width < 280.0;
                    if !compact {
                        ui.painter().text(
                            title_rect.center(),
                            Align2::CENTER_CENTER,
                            "Video + Subtitles",
                            ui_font(
                                13.0,
                                &scrupulous_studio_doc::TextStyle {
                                    bold: true,
                                    ..Default::default()
                                },
                            ),
                            palette.ink,
                        );
                    }
                    let (bar, _) = ui.allocate_exact_size(
                        Vec2::new(width, if compact { 92.0 } else { 46.0 }),
                        Sense::hover(),
                    );
                    self.control_rects
                        .insert("Video + Subtitles Toolbar".into(), bar);
                    ui.painter()
                        .hline(bar.x_range(), bar.bottom(), Stroke::new(1.0, palette.line));
                    let separator = bar.min + vec2(47.0, 13.0);
                    ui.painter().line_segment(
                        [separator, separator + vec2(0.0, 20.0)],
                        Stroke::new(0.8, palette.line.gamma_multiply(0.65)),
                    );

                    let (review_x, review_y) = if compact {
                        (10.0, 46.0)
                    } else {
                        (width - 76.0, 0.0)
                    };
                    let mut action = None;
                    for (x, y, label, icon, next, enabled) in [
                        (10.0, 0.0, "Workspace", Icon::Home, Workspace, true),
                        (
                            56.0,
                            0.0,
                            "Open Media Project",
                            Icon::Open,
                            OpenProject,
                            !state.project_open || state.project_saved,
                        ),
                        (
                            90.0,
                            0.0,
                            "Save Media Project",
                            Icon::Save,
                            SaveProject,
                            state.project_open,
                        ),
                        (
                            124.0,
                            0.0,
                            "Import Video + Subtitles",
                            Icon::Import,
                            ImportVideo,
                            !state.project_open,
                        ),
                        (
                            review_x,
                            review_y,
                            "Create Screenplay",
                            Icon::ScriptPage,
                            CreateScreenplay,
                            state.project_open && state.can_create_screenplay,
                        ),
                        (
                            review_x + 34.0,
                            review_y,
                            "Close Media Project",
                            Icon::Close,
                            CloseProject,
                            state.project_open && state.project_saved,
                        ),
                    ] {
                        let rect =
                            Rect::from_min_size(bar.min + vec2(x, y + 5.0), vec2(32.0, 36.0));
                        if self
                            .workspace_toolbar_button(ui, rect, label, icon, enabled, false)
                            .clicked()
                        {
                            action = Some(next);
                        }
                    }
                    action
                })
                .inner
            })
            .inner
    }

    pub fn set_window_minimize_handler(&mut self, handler: fn()) {
        self.window_minimize_handler = Some(handler);
    }

    fn window_controls(&mut self, ui: &mut egui::Ui, palette: theme::Palette) -> Rect {
        let (title_rect, drag) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 28.0), Sense::drag());
        self.control_rects
            .insert("Window Title Bar".into(), title_rect);
        let fullscreen = ui.input(|i| i.viewport().fullscreen.unwrap_or(false));
        if !fullscreen && drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        let maximize = if maximized {
            ("Maximize", "Restore", WindowIcon::Restore)
        } else {
            ("Maximize", "Maximize", WindowIcon::Maximize)
        };
        let fullscreen_label = if fullscreen {
            "Exit Full Screen"
        } else {
            "Enter Full Screen"
        };
        for (index, (id, label, icon)) in [
            ("Close", "Close", WindowIcon::Close),
            ("Minimize", "Minimize", WindowIcon::Minimize),
            maximize,
            (
                "Fullscreen",
                fullscreen_label,
                WindowIcon::Fullscreen(fullscreen),
            ),
        ]
        .into_iter()
        .enumerate()
        {
            if cfg!(target_arch = "wasm32") && matches!(icon, WindowIcon::Fullscreen(_)) {
                continue;
            }
            let center = Pos2::new(
                title_rect.left() + 18.0 + index as f32 * 26.0,
                title_rect.center().y,
            );
            let rect = Rect::from_center_size(center, Vec2::splat(24.0));
            self.control_rects.insert(format!("Window {id}"), rect);
            let enabled =
                !fullscreen || !matches!(icon, WindowIcon::Maximize | WindowIcon::Restore);
            let sense = if enabled {
                Sense::click()
            } else {
                Sense::hover()
            };
            let response = ui.interact(rect, egui::Id::unique(("window", id)), sense);
            let enabled = enabled && response.enabled();
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, label));
            if enabled {
                paint_toolbar_button(ui, &response, palette, false);
                if response.has_focus() {
                    ui.painter().rect_stroke(
                        rect,
                        6.0,
                        Stroke::new(1.0, palette.accent),
                        egui::StrokeKind::Inside,
                    );
                }
            }
            icons::draw_window_icon(
                ui.painter(),
                Rect::from_center_size(center, Vec2::splat(TITLE_TOOLBAR_ICON_SIZE)),
                icon,
                self.toolbar_icon_tint(palette, enabled),
                palette.chrome,
            );
            if response.clicked() {
                match icon {
                    WindowIcon::Close => self.file_action = Some(FileAction::Quit),
                    WindowIcon::Minimize => {
                        if let Some(minimize) = self.window_minimize_handler {
                            minimize();
                        } else {
                            ui.ctx()
                                .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                        }
                    }
                    WindowIcon::Maximize | WindowIcon::Restore => ui
                        .ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized)),
                    WindowIcon::Fullscreen(_) => {
                        self.run_menu_action(MenuAction::Fullscreen, ui.ctx());
                    }
                }
            }
            if enabled {
                response
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(label);
            } else if fullscreen {
                response.on_hover_text("Exit Full Screen to maximize or restore");
            }
        }

        title_rect
    }

    pub(crate) fn window_title_bar(&mut self, ui: &mut egui::Ui) {
        let palette = self.palette();
        let title_rect = self.window_controls(ui, palette);
        if self.view == View::TranscriptionLibrary {
            ui.painter().text(
                title_rect.center(),
                Align2::CENTER_CENTER,
                crate::transcription_library::MODE_NAME,
                FontId::proportional(13.0),
                palette.ink,
            );
            return;
        }
        let tool_button_size = 24.0;
        let tool_gap = 2.0;
        let tools_left = title_rect.right() - 8.0 - (2.0 * tool_button_size + tool_gap);
        let revision_width = 160.0;
        let revision_rect = (self.has_document()
            && self.view != View::TitlePage
            && !self.session.document.kind.is_visual_workspace())
        .then(|| {
            Rect::from_min_size(
                Pos2::new(tools_left - 12.0 - revision_width, title_rect.top() + 2.0),
                Vec2::new(revision_width, 24.0),
            )
        });
        for (index, (label, icon, action)) in [
            (
                "Dictionary",
                Icon::BookOpen,
                MenuAction::DictionaryThesaurus,
            ),
            (
                "Names Database",
                Icon::NamesDatabase,
                MenuAction::NamesDatabase,
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = Rect::from_min_size(
                Pos2::new(
                    tools_left + index as f32 * (tool_button_size + tool_gap),
                    title_rect.center().y - tool_button_size * 0.5,
                ),
                Vec2::splat(tool_button_size),
            );
            let enabled = self.menu_action_state(action, ui.ctx()).enabled;
            let response = ui
                .add_enabled_ui(enabled, |ui| toolbar_btn(ui, rect, label, palette, false))
                .inner;
            self.control_rects.insert(format!("{label} toolbar"), rect);
            draw_toolbar_icon(
                ui,
                &response,
                Rect::from_center_size(rect.center(), Vec2::splat(14.0)),
                icon,
                self.toolbar_icon_tint(palette, enabled),
                palette.chrome,
            );
            if response.clicked() {
                self.run_menu_action(action, ui.ctx());
            }
            response.on_hover_text(label);
        }

        let title_prefix = if self.view == View::TitlePage {
            "Title Page - "
        } else {
            ""
        };
        let document_title = if self.has_document() {
            self.session.document.title_page.title.as_str()
        } else {
            "Scrupulous"
        };
        let title_suffix = if self.unsaved() { " *" } else { "" };
        let full_title = format!("{title_prefix}{document_title}{title_suffix}");
        let title_font = ui_font(
            13.0,
            &scrupulous_studio_doc::TextStyle {
                bold: true,
                ..Default::default()
            },
        );
        // Keep the centered title and its hit area clear of the controls on either side.
        let title_padding = 24.0;
        let title_hit_padding = 14.0;
        let window_controls_width = if cfg!(target_arch = "wasm32") {
            82.0
        } else {
            108.0
        };
        let side_width = (title_rect.right() - revision_rect.map_or(tools_left, |r| r.left()))
            .max(window_controls_width);
        let max_title_width =
            (title_rect.width() - 2.0 * (side_width + 8.0) - title_padding - title_hit_padding)
                .max(40.0);
        let prefix_width = ui
            .painter()
            .layout_no_wrap(title_prefix.to_owned(), title_font.clone(), palette.ink)
            .size()
            .x;
        let suffix_width = ui
            .painter()
            .layout_no_wrap(title_suffix.to_owned(), title_font.clone(), palette.ink)
            .size()
            .x;
        let normalized_document_title = document_title
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let display_document_title = middle_ellipsize(
            ui,
            &normalized_document_title,
            (max_title_width - prefix_width - suffix_width).max(4.0),
            13.0,
        );
        let title = format!("{title_prefix}{display_document_title}{title_suffix}");
        let title_galley = ui
            .painter()
            .layout_no_wrap(title.clone(), title_font, palette.ink);
        let title_w = title_galley.size().x + title_padding;
        let title_click_rect = Rect::from_center_size(
            title_rect.center(),
            Vec2::new(title_w + title_hit_padding, 24.0),
        );
        let title_resp = ui
            .interact(
                title_click_rect,
                egui::Id::unique("document-title-menu"),
                Sense::click(),
            )
            .on_hover_text(full_title);
        if title_resp.hovered() {
            ui.painter().rect_filled(
                title_click_rect.shrink(2.0),
                4,
                palette.ink.gamma_multiply(0.04),
            );
        }
        let title_left = title_rect.center().x - title_w * 0.5;
        icons::draw(
            ui.painter(),
            Rect::from_center_size(
                Pos2::new(title_left + 7.0, title_rect.center().y),
                Vec2::splat(13.0),
            ),
            Icon::Title,
            palette.muted,
            palette.chrome,
        );
        ui.painter().galley(
            Pos2::new(
                title_left + 19.0,
                title_rect.center().y - title_galley.size().y * 0.5,
            ),
            title_galley,
            palette.ink,
        );
        egui::Popup::menu(&title_resp).show(|ui| self.document_menu(ui));
        if let Some(rect) = revision_rect {
            let active = self
                .session
                .document
                .active_revision
                .and_then(|id| self.session.document.revisions.iter().find(|r| r.id == id));
            let name = active.map_or("Revisions", |r| r.name.as_str());
            let label = format!(
                "{} · {}",
                name.chars().take(14).collect::<String>(),
                if self.session.document.revision_settings.enabled {
                    "On"
                } else {
                    "Off"
                }
            );
            let response =
                ui.interact(rect, egui::Id::unique("revision-indicator"), Sense::click());
            let dot = active.map_or(palette.muted, |r| color(r.color));
            ui.painter()
                .circle_filled(rect.min + Vec2::new(7.0, 12.0), 4.0, dot);
            ui.painter().text(
                rect.min + Vec2::new(17.0, 12.0),
                Align2::LEFT_CENTER,
                label,
                ui_font(11.0, &Default::default()),
                palette.ink,
            );
            self.control_rects.insert("Revision indicator".into(), rect);
            egui::Popup::menu(&response).show(|ui| {
                let mut enabled = self.session.document.revision_settings.enabled;
                if ui.checkbox(&mut enabled, "Revision Mode").changed() {
                    self.command(Command::SetRevisionMode { enabled });
                }
                let sets = self.session.document.revisions.clone();
                for r in sets {
                    if ui
                        .selectable_label(
                            self.session.document.active_revision == Some(r.id),
                            r.label(),
                        )
                        .clicked()
                    {
                        self.command(Command::SelectRevision { id: r.id });
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button("Revisions…").clicked() {
                    self.production_action(ProductionAction::Revisions, ui.ctx());
                    ui.close();
                }
            });
        }
    }

    pub(crate) fn header(&mut self, ui: &mut egui::Ui) {
        ui.style_mut().spacing.item_spacing = Vec2::ZERO;
        let palette = self.palette();
        self.window_title_bar(ui);
        if !self.native_menu {
            self.menu_bar(ui);
        }
        if self.view == View::TranscriptionLibrary {
            self.transcription_library_toolbar(ui);
            return;
        }
        if !self.has_document() {
            return;
        }
        if self.session.document.kind.is_visual_workspace()
            && !matches!(self.view, View::Home | View::Projects)
        {
            if self.session.document.kind == scrupulous_studio_doc::DocumentKind::PitchDeck {
                self.pitch_deck_toolbar(ui);
            } else {
                self.storyboard_toolbar(ui);
            }
            return;
        }
        if self.view == View::TitlePage {
            self.title_toolbar(ui);
            return;
        }
        if self.view == View::SubtitleEditor {
            self.subtitle_toolbar(ui);
            return;
        }
        if self.hide_writing_panels() {
            return;
        }
        let (bar, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::hover());
        let icon_size = MAIN_TOOLBAR_ICON_SIZE;
        let format_icon_size = MAIN_TOOLBAR_FORMAT_ICON_SIZE;
        let button_width = 32.0;
        let button_gap = 2.0;
        let group_gap = 10.0;
        let menu_width = button_width + 12.0;
        ui.painter().line_segment(
            [
                Pos2::new(bar.left(), bar.bottom()),
                Pos2::new(bar.right(), bar.bottom()),
            ],
            Stroke::new(1.0, palette.line),
        );

        let top_y = bar.center().y - 18.0;
        let btn_rect =
            |x: f32, w: f32| Rect::from_min_size(Pos2::new(x, top_y), Vec2::new(w, 36.0));
        let is_novel = self.session.document.kind.is_novel();
        let is_academic = self.session.document.kind.is_academic_writing();
        let is_long_form = self.session.document.kind.is_long_form();

        // --- Left Group ---
        let mut lx = bar.left() + 10.0;
        let views_rect = btn_rect(lx, menu_width);
        lx += menu_width + button_gap;
        let open_rect = btn_rect(lx, button_width);
        lx += button_width + button_gap;
        let save_rect = btn_rect(lx, button_width);
        lx += button_width + button_gap;
        let print_rect = btn_rect(lx, button_width);
        lx += button_width + group_gap;
        let pages_rect = btn_rect(lx, button_width);
        lx += button_width + button_gap;
        let cards_rect = btn_rect(lx, button_width);
        lx += button_width + button_gap;
        let board_rect = btn_rect(lx, button_width);
        let mapping_rect = if !is_long_form {
            lx += button_width + button_gap;
            let r = btn_rect(lx, button_width);
            lx += button_width;
            Some(r)
        } else {
            lx += button_width;
            None
        };

        // --- Center Group ---
        let center_w = 6.0 * button_width + 132.0 + 6.0 * button_gap;
        let mut cx = (bar.center().x - center_w * 0.5).max(lx + 8.0);
        let title_btn_rect = btn_rect(cx, button_width);
        cx += button_width + button_gap;
        let elem_rect = btn_rect(cx, 132.0);
        cx += 132.0 + button_gap;
        let bold_rect = btn_rect(cx, button_width);
        cx += button_width + button_gap;
        let italic_rect = btn_rect(cx, button_width);
        cx += button_width + button_gap;
        let underline_rect = btn_rect(cx, button_width);
        cx += button_width + button_gap;
        let aacaps_rect = btn_rect(cx, button_width);
        cx += button_width + button_gap;
        let strike_rect = btn_rect(cx, button_width);
        cx += button_width;

        // --- Right Group ---
        let dual_w = if is_long_form {
            0.0
        } else {
            button_width + button_gap
        };
        let right_w = 6.0 * button_width + menu_width + dual_w + 5.0 * button_gap + group_gap;
        let mut rx = (bar.right() - 10.0 - right_w).max(cx + 8.0);
        let undo_rect = btn_rect(rx, button_width);
        rx += button_width + button_gap;
        let redo_rect = btn_rect(rx, button_width);
        rx += button_width + group_gap;
        let dual_rect = if !is_long_form {
            let r = btn_rect(rx, button_width);
            rx += button_width + button_gap;
            Some(r)
        } else {
            None
        };
        let proofreading_rect = btn_rect(rx, button_width);
        rx += button_width + button_gap;
        let find_rect = btn_rect(rx, button_width);
        rx += button_width + button_gap;
        let preferences_rect = btn_rect(rx, button_width);
        rx += button_width + button_gap;
        let show_rect = btn_rect(rx, menu_width);
        rx += menu_width + button_gap;
        let inspector_rect = btn_rect(rx, button_width);

        let last_left_x = if let Some(ref m) = mapping_rect {
            m.right()
        } else {
            board_rect.right()
        };
        let dual_sep_x = if let Some(ref d) = dual_rect {
            (redo_rect.right() + d.left()) * 0.5
        } else {
            (redo_rect.right() + proofreading_rect.left()) * 0.5
        };

        for x in [
            (print_rect.right() + pages_rect.left()) * 0.5,
            (last_left_x + title_btn_rect.left()) * 0.5,
            (strike_rect.right() + undo_rect.left()) * 0.5,
            dual_sep_x,
        ] {
            ui.painter().line_segment(
                [Pos2::new(x, top_y + 8.0), Pos2::new(x, top_y + 28.0)],
                Stroke::new(0.8, palette.line.gamma_multiply(0.65)),
            );
        }

        // 1. Views [ 🗖 ˅ ]
        let views_active = self.split_view != SplitView::None;
        let views_resp = toolbar_btn(ui, views_rect, "Views", palette, views_active);
        self.control_rects.insert("Views".into(), views_rect);
        self.control_rects.insert("Split".into(), views_rect);
        draw_toolbar_icon(
            ui,
            &views_resp,
            Rect::from_center_size(
                Pos2::new(
                    views_rect.left() + button_width * 0.5,
                    views_rect.center().y,
                ),
                Vec2::splat(icon_size),
            ),
            Icon::Views,
            self.toolbar_icon_tint(palette, true),
            palette.chrome,
        );
        chevron(
            ui,
            views_rect.right() - 10.0,
            views_rect.center().y,
            self.toolbar_icon_tint(palette, false),
        );
        let views_resp = views_resp.on_hover_text("Views & Split");
        egui::Popup::menu(&views_resp).show(|ui| {
            ui.label(RichText::new("Views").strong());
            for (label, view, icon) in [
                ("Writing View", View::Writing, Icon::OutlineList),
                ("Page View", View::Pages, Icon::PageView),
                (
                    if is_novel {
                        "Chapter Outline"
                    } else if is_academic {
                        "Section Outline"
                    } else {
                        "Index Cards"
                    },
                    View::Cards,
                    Icon::Cards,
                ),
                ("Beat Board", View::Board, Icon::Board),
                ("Scene Mapping", View::SceneMapping, Icon::SceneMapping),
                ("Writing Stats", View::Reports, Icon::Stats),
                ("Projects", View::Projects, Icon::Documents),
                (
                    crate::transcription_library::MODE_NAME,
                    View::TranscriptionLibrary,
                    Icon::ElementDialogue,
                ),
            ] {
                let r = icon_menu_item(ui, label, icon, palette, self.view == view, "fd13-view");
                self.control_rects.insert(format!("Views {label}"), r.rect);
                if r.clicked() {
                    self.run_menu_action(MenuAction::View(view), ui.ctx());
                    if view == View::Cards && is_long_form {
                        self.card_mode = IndexCardMode::Summary;
                    }
                    ui.close();
                }
            }
            ui.separator();
            ui.label(RichText::new("Split View").strong());
            for (label, value, icon) in [
                ("No Split", SplitView::None, Icon::Views),
                ("Vertical Split", SplitView::Vertical, Icon::Split),
                (
                    "Horizontal Split",
                    SplitView::Horizontal,
                    Icon::SplitHorizontal,
                ),
            ] {
                let r = icon_menu_item(
                    ui,
                    label,
                    icon,
                    palette,
                    self.split_view == value,
                    "fd13-split",
                );
                self.control_rects.insert(format!("Views {label}"), r.rect);
                if r.clicked() {
                    self.split_view = value;
                    self.show_script_view();
                    ui.close();
                }
            }
        });

        let open_resp = toolbar_btn(ui, open_rect, "Open Script…", palette, false);
        self.control_rects
            .insert("Open Script toolbar".into(), open_rect);
        draw_toolbar_icon(
            ui,
            &open_resp,
            Rect::from_center_size(open_rect.center(), Vec2::splat(icon_size)),
            Icon::Open,
            self.toolbar_icon_tint(palette, true),
            palette.chrome,
        );
        if open_resp.clicked() {
            self.run_menu_action(MenuAction::File(FileAction::Open), ui.ctx());
        }
        open_resp.on_hover_text(if cfg!(target_os = "macos") {
            "Open Script… (Cmd+O)"
        } else {
            "Open Script… (Ctrl+O)"
        });

        // 2. Save [ 💾 ]
        let save_resp = toolbar_btn(ui, save_rect, "Save", palette, false);
        self.control_rects.insert("Save".into(), save_rect);
        draw_toolbar_icon(
            ui,
            &save_resp,
            Rect::from_center_size(save_rect.center(), Vec2::splat(icon_size)),
            Icon::Save,
            self.toolbar_icon_tint(palette, true),
            palette.chrome,
        );
        if save_resp.clicked() {
            self.file_action = Some(FileAction::Save);
        }
        save_resp.on_hover_text("Save (Cmd+S)");

        let print_enabled = self
            .menu_action_state(MenuAction::PdfExportOptions, ui.ctx())
            .enabled;
        let print_resp = ui
            .add_enabled_ui(print_enabled, |ui| {
                toolbar_btn(ui, print_rect, "Print", palette, self.pdf_export.is_some())
            })
            .inner;
        self.control_rects.insert("Print".into(), print_rect);
        let ejection_progress = print_hover_progress(ui, &print_resp);
        icons::draw_print(
            ui.painter(),
            Rect::from_center_size(print_rect.center(), Vec2::splat(icon_size)),
            self.toolbar_icon_tint(palette, print_enabled),
            palette.chrome,
            ejection_progress,
        );
        if print_resp.clicked() {
            self.run_menu_action(MenuAction::PdfExportOptions, ui.ctx());
        }
        print_resp.on_hover_text("PDF Export Options…");

        let pages_resp = toolbar_btn(
            ui,
            pages_rect,
            "Page View",
            palette,
            self.view == View::Pages,
        );
        self.control_rects
            .insert("Page View toolbar".into(), pages_rect);
        icons::draw(
            ui.painter(),
            Rect::from_center_size(pages_rect.center(), Vec2::splat(icon_size)),
            Icon::PageView,
            self.toolbar_icon_tint(palette, true),
            palette.chrome,
        );
        if pages_resp.clicked() {
            self.run_menu_action(MenuAction::View(View::Pages), ui.ctx());
        }
        pages_resp.on_hover_text("Page View");

        // 4. Cards [ 🗂 ]
        let cards_active = self.view == View::Cards;
        let cards_resp = toolbar_btn(ui, cards_rect, "Cards", palette, cards_active);
        self.control_rects.insert("Cards".into(), cards_rect);
        icons::draw(
            ui.painter(),
            Rect::from_center_size(cards_rect.center(), Vec2::splat(icon_size)),
            Icon::Cards,
            self.toolbar_icon_tint(palette, true),
            palette.chrome,
        );
        if cards_resp.clicked() {
            self.view = if self.view == View::Cards {
                View::Pages
            } else {
                if is_long_form {
                    self.card_mode = IndexCardMode::Summary;
                }
                View::Cards
            };
        }
        cards_resp.on_hover_text(if is_novel {
            "Chapter Outline"
        } else if is_academic {
            "Section Outline"
        } else {
            "Index Cards"
        });

        // 5. Beat Board [ 📋 ]
        let board_active = self.view == View::Board;
        let board_resp = toolbar_btn(ui, board_rect, "Beat Board", palette, board_active);
        self.control_rects.insert("Beat Board".into(), board_rect);
        icons::draw(
            ui.painter(),
            Rect::from_center_size(board_rect.center(), Vec2::splat(icon_size)),
            Icon::Board,
            self.toolbar_icon_tint(palette, true),
            palette.chrome,
        );
        if board_resp.clicked() {
            self.view = if self.view == View::Board {
                View::Pages
            } else {
                View::Board
            };
        }
        board_resp.on_hover_text("Beat Board");
        if let Some(mapping_rect) = mapping_rect {
            let mapping_resp = toolbar_btn(
                ui,
                mapping_rect,
                "Scene Mapping",
                palette,
                self.view == View::SceneMapping,
            );
            self.control_rects
                .insert("Scene Mapping".into(), mapping_rect);
            icons::draw(
                ui.painter(),
                Rect::from_center_size(mapping_rect.center(), Vec2::splat(icon_size)),
                Icon::SceneMapping,
                self.toolbar_icon_tint(palette, true),
                palette.chrome,
            );
            if mapping_resp.clicked() {
                self.run_menu_action(MenuAction::View(View::SceneMapping), ui.ctx());
            }
            mapping_resp.on_hover_text("Scene Mapping · Intention, Obstacle, Reaction");
        }

        // 6. Title Page [ 🗎 ]
        let title_active = self.view == View::TitlePage;
        let title_btn_resp = toolbar_btn(ui, title_btn_rect, "Title Page", palette, title_active);
        self.control_rects
            .insert("Title Page".into(), title_btn_rect);
        icons::draw(
            ui.painter(),
            Rect::from_center_size(title_btn_rect.center(), Vec2::splat(icon_size)),
            Icon::Title,
            self.toolbar_icon_tint(palette, true),
            palette.chrome,
        );
        if title_btn_resp.clicked() {
            self.title_return_view = self.view;
            self.view = View::TitlePage;
        }
        title_btn_resp.on_hover_text("Title Page");

        // 7. Elements Pill [ Scene Heading ↕ ] or [ Chapter Title ↕ ]
        let (current_id, current_name) = self
            .session
            .document
            .paragraph(self.session.selected)
            .map(|p| (p.id, self.session.document.element_name(p).to_owned()))
            .unwrap_or_else(|| {
                if is_novel {
                    (1, "Chapter Title".into())
                } else {
                    (1, "Scene Heading".into())
                }
            });
        let current_name = match self.view {
            View::Cards => if self.card_mode == IndexCardMode::Summary {
                "Summary"
            } else {
                "Script"
            }
            .into(),
            View::Board => "Beat".into(),
            View::SceneMapping => "Scene Mapping".into(),
            _ => current_name,
        };
        let elem_resp = toolbar_btn(ui, elem_rect, "Edit Elements", palette, false);
        self.control_rects.insert("Edit Elements".into(), elem_rect);
        ui.painter().text(
            elem_rect.left_center() + Vec2::new(10.0, 0.0),
            Align2::LEFT_CENTER,
            &current_name,
            FontId::proportional(11.0),
            palette.ink,
        );
        tb_double_arrow(
            ui.painter(),
            elem_rect.right() - 11.0,
            elem_rect.center().y,
            self.toolbar_icon_tint(palette, false),
        );
        let elem_resp = elem_resp.on_hover_text("Change Element (Tab / Enter)");
        let mut chosen = None;
        let mut open_edit = false;
        egui::Popup::menu(&elem_resp).show(|ui| {
            if self.view == View::Cards {
                self.card_view_options(ui);
                return;
            }
            if self.view == View::SceneMapping {
                if ui.button("Arrange in Script Order").clicked() {
                    self.command(Command::ArrangeSceneMappings);
                    ui.close();
                }
                ui.checkbox(&mut self.board_snap, "Grid Snapping");
                return;
            }
            if self.view == View::Board {
                if ui.button("New Beat").clicked() {
                    self.new_beat = true;
                    ui.close();
                }
                ui.checkbox(&mut self.board_snap, "Grid Snapping");
                return;
            }
            for def in &self.session.document.element_definitions {
                if element_menu_item(
                    ui,
                    &def.name,
                    element_icon(&def.name),
                    palette,
                    def.name == current_name,
                )
                .clicked()
                {
                    chosen = Some(def.name.clone());
                    ui.close();
                }
            }
            ui.separator();
            if ui.button("Edit Elements…").clicked() {
                open_edit = true;
                ui.close();
            }
        });
        if let Some(name) = chosen {
            self.command(Command::SetElement {
                id: current_id,
                name,
            });
        }
        if open_edit {
            self.open_elements_editor();
        }

        ui.add_enabled_ui(
            !matches!(self.view, View::Board | View::Cards | View::SceneMapping),
            |ui| {
                let selection_style = self
                    .selected_char_range(ui.ctx())
                    .and_then(|(id, start, end)| {
                        let document = &self.session.document;
                        let paragraph = document.paragraph(id)?;
                        scrupulous_studio_doc::emphasis::selection_style(
                            &paragraph.text,
                            start..end,
                            editor_emphasis_base(document, paragraph),
                            &paragraph.style_ranges,
                            !uses_literal_fdx_text(document),
                        )
                    })
                    .unwrap_or_default();
                let is_bold = selection_style.bold;
                let is_italic = selection_style.italic;
                let is_underline = selection_style.underline;
                let is_strike = selection_style.strikethrough;

                // 8. Bold [ B ]
                let bold_resp = toolbar_btn(ui, bold_rect, "Bold", palette, is_bold);
                self.control_rects.insert("Bold".into(), bold_rect);
                draw_formatting_icon(
                    ui,
                    &bold_resp,
                    Rect::from_center_size(bold_rect.center(), Vec2::splat(format_icon_size)),
                    FormattingIcon::Bold,
                    self.toolbar_icon_tint(palette, true),
                    is_bold,
                );
                if bold_resp.clicked() {
                    self.format_toggle_marker(ui.ctx(), "**");
                }
                bold_resp.on_hover_text("Bold (selection only)");

                // 9. Italic [ I ]
                let italic_resp = toolbar_btn(ui, italic_rect, "Italic", palette, is_italic);
                self.control_rects.insert("Italic".into(), italic_rect);
                draw_formatting_icon(
                    ui,
                    &italic_resp,
                    Rect::from_center_size(italic_rect.center(), Vec2::splat(format_icon_size)),
                    FormattingIcon::Italic,
                    self.toolbar_icon_tint(palette, true),
                    is_italic,
                );
                if italic_resp.clicked() {
                    self.format_toggle_marker(ui.ctx(), "*");
                }
                italic_resp.on_hover_text("Italic (selection only)");

                // 10. Underline [ U ]
                let underline_resp =
                    toolbar_btn(ui, underline_rect, "Underline", palette, is_underline);
                self.control_rects
                    .insert("Underline".into(), underline_rect);
                draw_formatting_icon(
                    ui,
                    &underline_resp,
                    Rect::from_center_size(underline_rect.center(), Vec2::splat(format_icon_size)),
                    FormattingIcon::Underline,
                    self.toolbar_icon_tint(palette, true),
                    is_underline,
                );
                if underline_resp.clicked() {
                    self.format_toggle_marker(ui.ctx(), "_");
                }
                underline_resp.on_hover_text("Underline (selection only)");

                // 11. All Caps [ AA ]
                let aacaps_resp = toolbar_btn(ui, aacaps_rect, "Uppercase", palette, false);
                self.control_rects.insert("Uppercase".into(), aacaps_rect);
                draw_formatting_icon(
                    ui,
                    &aacaps_resp,
                    Rect::from_center_size(aacaps_rect.center(), Vec2::splat(format_icon_size)),
                    FormattingIcon::Uppercase,
                    self.toolbar_icon_tint(palette, true),
                    false,
                );
                if aacaps_resp.clicked() {
                    self.format_toggle_case(ui.ctx());
                }
                aacaps_resp.on_hover_text("Change Case (selection only)");

                // 12. Strikethrough [ S ]
                let strike_resp = toolbar_btn(ui, strike_rect, "Strikethrough", palette, is_strike);
                self.control_rects
                    .insert("Strikethrough".into(), strike_rect);
                draw_formatting_icon(
                    ui,
                    &strike_resp,
                    Rect::from_center_size(strike_rect.center(), Vec2::splat(format_icon_size)),
                    FormattingIcon::Strikethrough,
                    self.toolbar_icon_tint(palette, true),
                    is_strike,
                );
                if strike_resp.clicked() {
                    self.format_toggle_marker(ui.ctx(), "~~");
                }
                strike_resp.on_hover_text("Strikethrough (selection only)");
            },
        );

        // --- Right Group ---
        // 13. Undo [ ↺ ]
        let undo_resp = toolbar_btn(ui, undo_rect, "Undo", palette, false);
        self.control_rects.insert("Undo".into(), undo_rect);
        draw_toolbar_icon(
            ui,
            &undo_resp,
            Rect::from_center_size(undo_rect.center(), Vec2::splat(icon_size)),
            Icon::Undo,
            self.toolbar_icon_tint(palette, self.session.can_undo()),
            palette.chrome,
        );
        if undo_resp.clicked() && self.session.can_undo() {
            self.session.undo();
        }
        undo_resp.on_hover_text("Undo (Cmd+Z)");

        // 14. Redo [ ↻ ]
        let redo_resp = toolbar_btn(ui, redo_rect, "Redo", palette, false);
        self.control_rects.insert("Redo".into(), redo_rect);
        draw_toolbar_icon(
            ui,
            &redo_resp,
            Rect::from_center_size(redo_rect.center(), Vec2::splat(icon_size)),
            Icon::Redo,
            self.toolbar_icon_tint(palette, self.session.can_redo()),
            palette.chrome,
        );
        if redo_resp.clicked() && self.session.can_redo() {
            self.session.redo();
        }
        redo_resp.on_hover_text("Redo (Cmd+Shift+Z)");

        // 15. Dual Dialogue [ 💬💬 ] (Screenplays only)
        if let Some(dual_rect) = dual_rect {
            let dual_target = self.dual_dialogue_target();
            let is_dual_active = dual_target.is_some_and(|(_, dual)| dual);
            let can_dual = dual_target.is_some();
            let dual_resp = toolbar_btn(ui, dual_rect, "Dual Dialogue", palette, is_dual_active);
            self.control_rects.insert("Dual Dialogue".into(), dual_rect);
            self.control_rects.insert("Collaboration".into(), dual_rect);
            icons::draw(
                ui.painter(),
                Rect::from_center_size(dual_rect.center(), Vec2::splat(icon_size)),
                Icon::DualDialogue,
                self.toolbar_icon_tint(palette, can_dual),
                palette.chrome,
            );
            if dual_resp.clicked() && can_dual {
                self.toggle_dual_dialogue();
            }
            dual_resp.on_hover_text(if is_dual_active {
                "Dual Dialogue (Active - click to split / Cmd+D)"
            } else if can_dual {
                "Dual Dialogue (Cmd+D)"
            } else {
                "Dual Dialogue (Select character or dialogue)"
            });
        }

        let proofreading_action = MenuAction::Proofing;
        let proofreading_enabled = self
            .menu_action_state(proofreading_action, ui.ctx())
            .enabled;
        let proofreading_resp = ui
            .add_enabled_ui(proofreading_enabled, |ui| {
                toolbar_btn(
                    ui,
                    proofreading_rect,
                    "Spelling and Grammar",
                    palette,
                    self.proofreading.is_some(),
                )
            })
            .inner;
        self.control_rects
            .insert("Spelling and Grammar".into(), proofreading_rect);
        let drawing =
            proofreading_resp.hovered() && proofreading_enabled && ui.style().animation_time > 0.0;
        let now = ui.input(|input| input.time);
        let underline_progress = ui.ctx().data_mut(|data| {
            let started = data.get_temp_mut_or_default::<Option<f64>>(
                proofreading_resp.id.with("underline-draw"),
            );
            if drawing {
                ((now - *started.get_or_insert(now)) / 0.5).clamp(0.0, 1.0) as f32
            } else {
                *started = None;
                1.0
            }
        });
        if underline_progress < 1.0 {
            ui.ctx().request_repaint();
        }
        icons::draw_proofreading(
            ui.painter(),
            Rect::from_center_size(proofreading_rect.center(), Vec2::splat(icon_size)),
            self.toolbar_icon_tint(palette, proofreading_enabled),
            egui::emath::ease_in_ease_out(underline_progress),
        );
        if proofreading_resp.clicked() {
            self.run_menu_action(proofreading_action, ui.ctx());
        }
        proofreading_resp.on_hover_text("Spelling & Grammar Checker (F7)");

        let find_resp = toolbar_btn(ui, find_rect, "Find", palette, self.find_open);
        self.control_rects.insert("Find".into(), find_rect);
        let find_focus = ui.ctx().animate_bool_with_time(
            find_resp.id.with("find-focus"),
            find_resp.hovered(),
            if ui.style().animation_time > 0.0 {
                0.32
            } else {
                0.0
            },
        );
        icons::draw_find(
            ui.painter(),
            Rect::from_center_size(find_rect.center(), Vec2::splat(icon_size)),
            self.toolbar_icon_tint(palette, true),
            egui::emath::ease_in_ease_out(find_focus),
        );
        if find_resp.clicked() {
            self.find_open = !self.find_open;
        }
        find_resp.on_hover_text("Find & Replace (Cmd+F)");

        // 16. Writer’s Preferences
        let preferences_resp = toolbar_btn(
            ui,
            preferences_rect,
            "Writer’s Preferences",
            palette,
            self.writer_preferences_open,
        );
        self.control_rects
            .insert("Writer’s Preferences".into(), preferences_rect);
        draw_toolbar_icon(
            ui,
            &preferences_resp,
            Rect::from_center_size(preferences_rect.center(), Vec2::splat(icon_size)),
            Icon::WriterPreferences,
            self.toolbar_icon_tint(palette, true),
            palette.chrome,
        );
        if preferences_resp.clicked() {
            self.open_writer_preferences();
        }
        preferences_resp.on_hover_text("Writer’s Preferences…");

        // 17. Show/Hide [ 👁 ˅ ]
        let show_resp = toolbar_btn(ui, show_rect, "Show/Hide", palette, false);
        self.control_rects.insert("Show/Hide".into(), show_rect);
        let now = ui.input(|i| i.time);
        let animations_enabled = ui.style().animation_time > 0.0;
        let blink_started = ui.ctx().data_mut(|data| {
            let (was_hovered, started) =
                data.get_temp_mut_or_default::<(bool, Option<f64>)>(show_resp.id.with("eye-blink"));
            if animations_enabled && show_resp.hovered() && !*was_hovered && started.is_none() {
                *started = Some(now);
            }
            *was_hovered = show_resp.hovered();
            if !animations_enabled || started.is_some_and(|start| now - start >= 0.32) {
                *started = None;
            }
            *started
        });
        let eye_openness = if let Some(started) = blink_started {
            ui.ctx().request_repaint();
            let elapsed = (now - started).max(0.0) as f32;
            if elapsed < 0.10 {
                1.0 - egui::emath::ease_in_ease_out(elapsed / 0.10)
            } else {
                // Briefly hold the eyelids shut, then reopen a little more slowly.
                egui::emath::ease_in_ease_out(((elapsed - 0.13) / 0.19).clamp(0.0, 1.0))
            }
        } else {
            1.0
        };
        icons::draw_eye(
            ui.painter(),
            Rect::from_center_size(
                Pos2::new(show_rect.left() + button_width * 0.5, show_rect.center().y),
                Vec2::splat(icon_size),
            ),
            self.toolbar_icon_tint(palette, true),
            eye_openness,
        );
        chevron(
            ui,
            show_rect.right() - 10.0,
            show_rect.center().y,
            self.toolbar_icon_tint(palette, false),
        );
        let show_resp = show_resp.on_hover_text("Show / Hide Panels & Appearance");
        egui::Popup::menu(&show_resp).show(|ui| {
            ui.label(RichText::new("Panels").strong());
            menu_option_with_icon(ui, Icon::Inspector, palette, self.show_inspector, |ui| {
                ui.checkbox(&mut self.show_inspector, "Inspector")
            });
            menu_option_with_icon(
                ui,
                Icon::OutlineList,
                palette,
                self.show_outliner_toolbar,
                |ui| ui.checkbox(&mut self.show_outliner_toolbar, "Outliner Timeline"),
            );
            menu_option_with_icon(ui, Icon::Ruler, palette, self.show_ruler, |ui| {
                ui.checkbox(&mut self.show_ruler, "Ruler")
            });
            let action = MenuAction::Toggle(MenuToggle::Typewriter);
            let state = self.menu_action_state(action, ui.ctx());
            let mut checked = state.checked;
            let response = menu_option_with_icon(ui, Icon::Focus, palette, checked, |ui| {
                ui.add_enabled(
                    state.enabled,
                    egui::Checkbox::new(&mut checked, "Typewriter Mode"),
                )
            });
            self.control_rects
                .insert("Appearance Typewriter Mode".into(), response.rect);
            if response.changed() {
                self.run_menu_action(action, ui.ctx());
                ui.close();
            }
            ui.separator();
            menu_option_with_icon(ui, Icon::Eye, palette, self.show_invisibles, |ui| {
                self.invisibles_menu_item(ui);
            });
            ui.separator();
            ui.label(RichText::new("Proofing").strong());
            let spelling =
                menu_option_with_icon(ui, Icon::Proofreading, palette, self.check_spelling, |ui| {
                    ui.checkbox(&mut self.check_spelling, "Check Spelling")
                });
            self.control_rects
                .insert("Appearance Check Spelling".into(), spelling.rect);
            let grammar =
                menu_option_with_icon(ui, Icon::Brain, palette, self.check_grammar, |ui| {
                    ui.checkbox(&mut self.check_grammar, "Check Grammar")
                });
            self.control_rects
                .insert("Appearance Check Grammar".into(), grammar.rect);
            ui.separator();
            let r = menu_option_with_icon(ui, Icon::AppearanceMixed, palette, false, |ui| {
                ui.button("Themes…")
            });
            self.control_rects.insert("Menu Themes".into(), r.rect);
            if r.clicked() {
                self.themes_open = true;
                ui.close();
            }
            ui.label(RichText::new("Appearance").strong());
            for mode in ThemeMode::ALL {
                let mode_icon = match mode {
                    ThemeMode::Light => Icon::Sun,
                    ThemeMode::Dark => Icon::Moon,
                    ThemeMode::DarkWithLightPage => Icon::AppearanceMixed,
                };
                let selected = self.theme_mode == mode;
                let response = menu_option_with_icon(ui, mode_icon, palette, selected, |ui| {
                    ui.radio(selected, mode.label())
                });
                if response.clicked() {
                    self.switch_to_default_theme(ui.ctx(), mode);
                    ui.close();
                }
            }
        });

        // 18. Inspector [ ◨ ]
        let inspector_resp = toolbar_btn(
            ui,
            inspector_rect,
            "Inspector",
            palette,
            self.show_inspector,
        );
        self.control_rects
            .insert("Inspector".into(), inspector_rect);
        icons::draw(
            ui.painter(),
            Rect::from_center_size(inspector_rect.center(), Vec2::splat(icon_size)),
            Icon::Inspector,
            self.toolbar_icon_tint(palette, true),
            palette.chrome,
        );
        if inspector_resp.clicked() {
            self.show_inspector = !self.show_inspector;
        }
        inspector_resp.on_hover_text("Toggle Inspector Side Panel");
    }
    pub(crate) fn outliner_toolbar(&mut self, ui: &mut egui::Ui) {
        let palette = self.palette().sidebar();
        let scene_colors = (self.effective_document_theme() != DocumentTheme::Default)
            .then(|| timeline_theme_colors(self.document_palette(), palette));
        palette.apply_sidebar(ui.visuals_mut());
        let (toolbar, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 102.0), Sense::hover());
        self.control_rects
            .insert("Outliner Timeline".into(), toolbar);
        ui.painter().rect_filled(toolbar, 0.0, palette.lane);

        let mut target_length = self.session.document.page_goal.clamp(1, 300);
        let mut zoom = self.timeline_zoom.clamp(0.5, 4.0);
        let controls_locked = self.outliner_controls_locked;
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(Rect::from_min_max(
                toolbar.left_top(),
                Pos2::new(toolbar.right(), toolbar.top() + 25.0),
            )),
            |ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(12.0);
                    let lock = ui
                        .add(
                            egui::Button::new("")
                                .frame(false)
                                .selected(controls_locked)
                                .min_size(Vec2::splat(22.0)),
                        )
                        .on_hover_text(if controls_locked {
                            "Unlock Target Length and Timeline Zoom"
                        } else {
                            "Lock Target Length and Timeline Zoom"
                        });
                    self.control_rects
                        .insert("Outliner Controls Lock".into(), lock.rect);
                    icons::draw(
                        ui.painter(),
                        lock.rect.shrink(3.0),
                        if controls_locked {
                            Icon::Unlock
                        } else {
                            Icon::Lock
                        },
                        if controls_locked {
                            palette.accent
                        } else {
                            palette.ink
                        },
                        palette.lane,
                    );
                    if lock.clicked() {
                        self.outliner_controls_locked = !self.outliner_controls_locked;
                    }
                    ui.separator();
                    ui.label(RichText::new("Zoom").size(10.0).color(palette.muted));
                    let response = ui.add_enabled(
                        !controls_locked,
                        egui::Slider::new(&mut zoom, 0.5..=4.0)
                            .suffix("×")
                            .show_value(true)
                            .custom_formatter(|value, _| format!("{value:.1}")),
                    );
                    self.control_rects
                        .insert("Outliner Timeline Zoom".into(), response.rect);
                    ui.separator();
                    ui.label(
                        RichText::new("Target Length")
                            .size(10.0)
                            .color(palette.muted),
                    );
                    let response = ui.add_enabled(
                        !controls_locked,
                        egui::Slider::new(&mut target_length, 1..=300)
                            .suffix(" pages")
                            .show_value(true),
                    );
                    self.control_rects
                        .insert("Outliner Target Length".into(), response.rect);
                });
            },
        );
        if target_length != self.session.document.page_goal {
            self.command(Command::SetGoal {
                pages: target_length,
            });
        }
        self.timeline_zoom = zoom;

        let timeline = Rect::from_min_max(
            Pos2::new(toolbar.left(), toolbar.top() + 25.0),
            toolbar.right_bottom(),
        );
        ui.scope_builder(egui::UiBuilder::new().max_rect(timeline), |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("outliner-timeline-scroll")
                .show_viewport(ui, |ui, viewport| {
                    let page_count = self.session.layout.pages.len().max(1).max(target_length);
                    let label_width = 78.0;
                    let page_width = ((timeline.width() - label_width - 8.0) / page_count as f32)
                        .max(1.0)
                        * zoom;
                    let content_width =
                        (label_width + page_count as f32 * page_width + 8.0).max(viewport.width());
                    let (bar, _) = ui.allocate_exact_size(
                        Vec2::new(content_width, timeline.height()),
                        Sense::hover(),
                    );
                    let left = bar.left() + label_width;
                    let right = bar.right() - 8.0;
                    let track_height = 25.0;
                    let gap = 2.0;
                    let scripts_y = bar.top() + 4.0;
                    let beats_y = scripts_y + track_height + gap;

                    ui.painter().line_segment(
                        [Pos2::new(left, bar.top()), Pos2::new(left, bar.bottom())],
                        Stroke::new(1.0, palette.line),
                    );
                    for page in 0..=page_count {
                        let x = left + page as f32 * page_width;
                        if x > right {
                            break;
                        }
                        ui.painter().line_segment(
                            [
                                Pos2::new(x, scripts_y),
                                Pos2::new(x, beats_y + track_height),
                            ],
                            Stroke::new(0.5, palette.line.gamma_multiply(0.55)),
                        );
                        if page < page_count && (page == 0 || page % 5 == 0) {
                            ui.painter().text(
                                Pos2::new(x + 3.0, bar.bottom() - 3.0),
                                Align2::LEFT_BOTTOM,
                                format!("{}", page + 1),
                                FontId::proportional(8.0),
                                palette.muted,
                            );
                        }
                    }

                    for (label, y) in [("Script", scripts_y), ("Outliner", beats_y)] {
                        ui.painter().text(
                            Pos2::new(bar.left() + 10.0, y + track_height * 0.5),
                            Align2::LEFT_CENTER,
                            label,
                            FontId::proportional(10.0),
                            palette.ink,
                        );
                        ui.painter().line_segment(
                            [
                                Pos2::new(bar.left(), y + track_height),
                                Pos2::new(right, y + track_height),
                            ],
                            Stroke::new(1.0, palette.line),
                        );
                    }

                    let data = self.inspector_data();
                    let scenes = &data.scenes;
                    let scene_pages: Vec<usize> = scenes
                        .iter()
                        .map(|scene| data.paragraph_pages.get(&scene.id).copied().unwrap_or(1))
                        .collect();
                    for (index, scene) in scenes.iter().enumerate() {
                        let start_page = scene_pages[index].saturating_sub(1);
                        let end_page = scene_pages
                            .get(index + 1)
                            .copied()
                            .unwrap_or(self.session.layout.pages.len().max(1) + 1)
                            .saturating_sub(1)
                            .max(start_page + 1);
                        let rect = Rect::from_min_max(
                            Pos2::new(left + start_page as f32 * page_width + 1.0, scripts_y + 2.0),
                            Pos2::new(
                                (left + end_page as f32 * page_width - 1.0).min(right),
                                scripts_y + track_height - 2.0,
                            ),
                        );
                        if rect.width() < 2.0 || !ui.is_rect_visible(rect) {
                            continue;
                        }
                        let assigned_color = (scene.color != Color::default()
                            && scene.color != Color(255, 255, 255))
                        .then_some(scene.color);
                        let (fill, border, ink) = if assigned_color.is_none()
                            && let Some(colors) = scene_colors
                        {
                            colors[index % colors.len()]
                        } else {
                            let border = color(assigned_color.unwrap_or(
                                TIMELINE_SCENE_COLORS[index % TIMELINE_SCENE_COLORS.len()],
                            ));
                            (border.gamma_multiply(0.72), border, palette.ink)
                        };
                        ui.painter().rect_filled(rect, 3.0, fill);
                        ui.painter().rect_stroke(
                            rect,
                            3.0,
                            Stroke::new(0.7, border),
                            egui::StrokeKind::Inside,
                        );
                        let title = if scene.heading.trim().is_empty() {
                            "UNTITLED SCENE"
                        } else {
                            scene.heading.as_str()
                        };
                        let display = middle_ellipsize(ui, title, rect.width() - 8.0, 8.5);
                        ui.painter().text(
                            rect.left_center() + Vec2::new(4.0, 0.0),
                            Align2::LEFT_CENTER,
                            display,
                            FontId::proportional(8.5),
                            ink,
                        );
                        let scene_response = ui.interact(
                            rect,
                            egui::Id::unique(("outliner-script-scene", scene.id)),
                            Sense::click(),
                        );
                        if scene_response.clicked() {
                            self.select(scene.id);
                        }
                        scene_response.on_hover_text(title);
                    }

                    for beat in &self.session.document.beats {
                        let page = beat
                            .page
                            .or_else(|| {
                                beat.scene
                                    .and_then(|id| data.paragraph_pages.get(&id).copied())
                            })
                            .unwrap_or_else(|| beat.x.max(1.0).round() as usize)
                            .clamp(1, page_count);
                        let rect = Rect::from_min_size(
                            Pos2::new(left + (page - 1) as f32 * page_width + 2.0, beats_y + 3.0),
                            Vec2::new((page_width - 4.0).max(12.0), track_height - 6.0),
                        );
                        if !ui.is_rect_visible(rect) {
                            continue;
                        }
                        let response = ui.interact(
                            rect,
                            egui::Id::unique(("outliner-beat", beat.id)),
                            Sense::hover(),
                        );
                        ui.painter()
                            .rect_filled(rect, 3.0, color(beat.color).gamma_multiply(0.8));
                        let display = middle_ellipsize(ui, &beat.title, rect.width() - 6.0, 8.5);
                        ui.painter().text(
                            rect.left_center() + Vec2::new(3.0, 0.0),
                            Align2::LEFT_CENTER,
                            display,
                            FontId::proportional(8.5),
                            palette.ink,
                        );
                        response.on_hover_text(format!("{} · Page {}", beat.title, page));
                    }
                });
        });
    }

    pub(crate) fn current_paragraph_info(&self) -> Option<(Id, String)> {
        self.session
            .document
            .paragraph(self.session.selected)
            .or_else(|| self.session.document.paragraphs.first())
            .map(|p| (p.id, p.text.clone()))
    }

    pub(crate) fn select_all(&mut self, ctx: &egui::Context) {
        for paragraph in &self.session.document.paragraphs {
            let id = egui::Id::unique(("paragraph", paragraph.id));
            if let Some(mut state) = egui::text_edit::TextEditState::load(ctx, id)
                && let Some(range) = state.cursor.char_range()
            {
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::one(range.primary)));
                state.store(ctx, id);
            }
        }
        self.all_selected = true;
        self.active_selection = None;
        ctx.request_repaint();
    }

    pub(crate) fn selected_char_range(&self, ctx: &egui::Context) -> Option<(Id, usize, usize)> {
        if self.all_selected {
            let (pid, text) = self.current_paragraph_info()?;
            return Some((pid, 0, text.chars().count()));
        }
        let (pid, _) = self.current_paragraph_info()?;
        if let Some((sel_id, a, b)) = self.active_selection
            && sel_id == pid
            && a < b
        {
            return Some((pid, a, b));
        }
        let id = egui::Id::unique(("paragraph", pid));
        egui::text_edit::TextEditState::load(ctx, id)
            .and_then(|s| s.cursor.char_range())
            .map(|r| {
                (
                    pid,
                    r.primary.index.0.min(r.secondary.index.0),
                    r.primary.index.0.max(r.secondary.index.0),
                )
            })
            .filter(|(_, a, b)| a < b)
    }

    pub(crate) fn selected_paragraph_indices(&self) -> Option<std::ops::Range<usize>> {
        let document = &self.session.document;
        if self.all_selected {
            return Some(0..document.paragraphs.len());
        }
        let (start_id, _, end_id, _) = self.multi_selection?.ordered(document)?;
        Some(document.index(start_id)?..document.index(end_id)? + 1)
    }

    pub(crate) fn format_toggle_marker(&mut self, ctx: &egui::Context, marker: &str) {
        let document = &self.session.document;
        let changes = |p: &scrupulous_studio_doc::Paragraph, a, b| {
            use scrupulous_studio_doc::emphasis;

            let base = editor_emphasis_base(document, p);
            let ranges = p.style_ranges.as_slice();
            let stored_styles = !ranges.is_empty() || base != Default::default();
            if uses_literal_fdx_text(document) {
                return (
                    vec![Command::ToggleStoredStyle {
                        id: p.id,
                        start: a,
                        end: b,
                        marker: marker.into(),
                    }],
                    a,
                    b,
                );
            }
            let mut commands = Vec::new();
            let Some((text, a, b)) =
                emphasis::toggle_with_styles(&p.text, a, b, marker, base, ranges)
            else {
                return (commands, a, b);
            };
            if stored_styles {
                commands.push(Command::SetStyle {
                    id: p.id,
                    style: Default::default(),
                });
            }
            if text != p.text {
                commands.push(Command::SetInlineEmphasis {
                    id: p.id,
                    text,
                    start: a,
                    end: b,
                });
            }
            (commands, a, b)
        };
        if let Some(range) = self.selected_paragraph_indices() {
            let commands = document.paragraphs[range]
                .iter()
                .filter(|p| !p.text.is_empty())
                .flat_map(|p| changes(p, 0, p.text.chars().count()).0)
                .collect();
            self.command_batch(commands);
            return;
        }
        if let Some((pid, a, b)) = self.selected_char_range(ctx)
            && let Some(p) = document.paragraph(pid)
        {
            let (commands, new_a, new_b) = changes(p, a, b);
            self.command_batch(commands);
            self.active_selection = Some((pid, new_a, new_b));
            let text_id = egui::Id::unique(("paragraph", pid));
            if let Some(mut state) = egui::text_edit::TextEditState::load(ctx, text_id) {
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(new_a),
                        egui::text::CCursor::new(new_b),
                    )));
                state.store(ctx, text_id);
            }
        }
    }

    pub(crate) fn format_toggle_case(&mut self, ctx: &egui::Context) {
        if let Some(range) = self.selected_paragraph_indices() {
            let commands = self.session.document.paragraphs[range]
                .iter()
                .filter(|p| !p.text.is_empty())
                .map(|p| {
                    let len = p.text.chars().count();
                    let (text, _, _) = writing::toggle_selection_case(&p.text, 0, len);
                    Command::SetText { id: p.id, text }
                })
                .collect();
            self.command_batch(commands);
            return;
        }
        if let Some((pid, a, b)) = self.selected_char_range(ctx)
            && let Some(p) = self.session.document.paragraph(pid)
        {
            let (new_text, new_a, new_b) = writing::toggle_selection_case(&p.text, a, b);
            self.command(Command::SetText {
                id: pid,
                text: new_text,
            });
            self.active_selection = Some((pid, new_a, new_b));
            let text_id = egui::Id::unique(("paragraph", pid));
            if let Some(mut state) = egui::text_edit::TextEditState::load(ctx, text_id) {
                state
                    .cursor
                    .set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(new_a),
                        egui::text::CCursor::new(new_b),
                    )));
                state.store(ctx, text_id);
            }
        }
    }

    pub(crate) fn set_selected_element_name(&mut self, name: &str) {
        if let Some(range) = self.selected_paragraph_indices() {
            let commands = self.session.document.paragraphs[range]
                .iter()
                .map(|p| Command::SetElement {
                    id: p.id,
                    name: name.to_owned(),
                })
                .collect();
            self.command_batch(commands);
            return;
        }
        self.command(Command::SetElement {
            id: self.session.selected,
            name: name.to_string(),
        });
    }

    pub(crate) fn insert_element_after_selection(&mut self, name: &str) {
        self.insert_element_after(name, Some(self.session.selected));
    }

    fn insert_element_after(&mut self, name: &str, after: Option<Id>) {
        let (kind, custom_name) = match name {
            "Scene Heading" => (scrupulous_studio_doc::Element::SceneHeading, None),
            "Action" => (scrupulous_studio_doc::Element::Action, None),
            "Character" => (scrupulous_studio_doc::Element::Character, None),
            "Parenthetical" => (scrupulous_studio_doc::Element::Parenthetical, None),
            "Dialogue" => (scrupulous_studio_doc::Element::Dialogue, None),
            "Transition" => (scrupulous_studio_doc::Element::Transition, None),
            "Shot" => (scrupulous_studio_doc::Element::Shot, None),
            _ => (
                scrupulous_studio_doc::Element::General,
                Some(name.to_string()),
            ),
        };
        let initial_text = if name == "Works Cited Heading" {
            "Works Cited"
        } else {
            ""
        };
        self.command(Command::Insert {
            after,
            kind,
            text: initial_text.to_string(),
        });
        if let Some(name) = custom_name {
            self.command(Command::SetElement {
                id: self.session.selected,
                name,
            });
        }
        if !initial_text.is_empty() {
            self.pending_cursor = Some((self.session.selected, initial_text.chars().count()));
        }
        self.scroll_to = Some(self.session.selected);
    }

    fn insert_mla_notes_page(&mut self) {
        let works_cited_index = self
            .session
            .document
            .paragraphs
            .iter()
            .position(|paragraph| {
                self.session.document.element_name(paragraph) == "Works Cited Heading"
            });
        let after = match works_cited_index {
            Some(index) => index
                .checked_sub(1)
                .and_then(|index| self.session.document.paragraphs.get(index))
                .map(|paragraph| paragraph.id),
            None => self
                .session
                .document
                .paragraphs
                .last()
                .map(|paragraph| paragraph.id),
        };
        self.insert_element_after("Notes Heading", after);
    }

    pub(crate) fn insert_mla_in_text_citation(&mut self, ctx: &egui::Context) {
        if !self.session.document.kind.is_academic_writing()
            || self.all_selected
            || self.multi_selection.is_some()
        {
            return;
        }
        let Some((paragraph_id, text)) = self.current_paragraph_info() else {
            return;
        };
        let char_count = text.chars().count();
        let text_id = egui::Id::unique(("paragraph", paragraph_id));
        let editor_range = egui::text_edit::TextEditState::load(ctx, text_id)
            .and_then(|state| state.cursor.char_range());
        let (start, end) = if let Some((_selected_id, start, end)) = self
            .active_selection
            .filter(|(selected_id, _, _)| *selected_id == paragraph_id)
        {
            (start, end)
        } else if let Some(range) = editor_range {
            (
                range.primary.index.0.min(range.secondary.index.0),
                range.primary.index.0.max(range.secondary.index.0),
            )
        } else {
            (char_count, char_count)
        };
        let start = start.min(char_count);
        let end = end.min(char_count).max(start);
        let citation = "(Author page)";
        let mut updated = String::with_capacity(text.len() + citation.len());
        let mut chars = text.chars();
        updated.extend(chars.by_ref().take(start));
        updated.push_str(citation);
        updated.extend(chars.skip(end - start));
        let cursor = start + citation.chars().count();
        self.command(Command::SetText {
            id: paragraph_id,
            text: updated,
        });
        self.active_selection = None;
        self.all_selected = false;
        let mut state = egui::text_edit::TextEditState::load(ctx, text_id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(egui::text::CCursorRange::one(
                egui::text::CCursor::new(cursor),
            )));
        state.store(ctx, text_id);
        ctx.memory_mut(|memory| memory.request_focus(text_id));
        self.scroll_to = Some(paragraph_id);
    }

    pub(crate) fn insert_page_break_after_selection(&mut self) {
        let after = self.session.selected;
        let target = if after != 0 {
            Some(after)
        } else {
            self.session.document.paragraphs.first().map(|p| p.id)
        };
        if let Some(sel_id) = target
            && let Some(p) = self.session.document.paragraph(sel_id).cloned()
        {
            let offset = self
                .active_selection
                .filter(|(id, _, _)| *id == sel_id)
                .map(|(_, _, b)| b)
                .unwrap_or(p.text.chars().count());
            let chars_count = p.text.chars().count();
            if offset > 0 && offset < chars_count {
                self.command(Command::Split { id: sel_id, offset });
                self.command(Command::Insert {
                    after: Some(sel_id),
                    kind: Element::PageBreak,
                    text: String::new(),
                });
                self.active_selection = None;
                self.all_selected = false;
                self.scroll_to = Some(self.session.selected);
                return;
            }
        }
        self.command(Command::Insert {
            after: target,
            kind: Element::PageBreak,
            text: String::new(),
        });
        let pb_id = self.session.selected;
        self.command(Command::Insert {
            after: Some(pb_id),
            kind: Element::Action,
            text: String::new(),
        });
        self.active_selection = None;
        self.all_selected = false;
        self.scroll_to = Some(self.session.selected);
    }

    pub(crate) fn document_tabs(&mut self, ui: &mut egui::Ui) {
        const HEIGHT: f32 = 40.0;

        let palette = self.palette();
        let dark = palette.chrome_mode(self.theme_mode).is_dark();
        let tab_color = |page_color, dark_gray, light_gray| {
            if palette.follows_page {
                page_color
            } else {
                Color32::from_gray(if dark { dark_gray } else { light_gray })
            }
        };
        let tab_bar = tab_color(palette.lane, 0x1E, 0xE8);
        let tab_active = tab_color(palette.chrome, 0x2C, 0xFF);
        let hover = tab_color(palette.ui_fill(0.04), 0x38, 0xF5);
        let pressed = tab_color(palette.ui_fill(0.18), 0x44, 0xE6);
        let border = tab_color(palette.line, 0x44, 0xD9);
        let text = tab_color(palette.ink, 0xFF, 0x1E);
        let text_secondary = tab_color(palette.muted, 0xB3, 0x6E);
        let icon = tab_color(palette.ink, 0xF5, 0x1E);
        let icon_secondary = tab_color(palette.muted, 0xB3, 0x75);
        let accent = if palette.follows_page {
            palette.accent
        } else if dark {
            Color32::from_rgb(60, 180, 175)
        } else {
            TEAL
        };

        let (bar, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), HEIGHT), Sense::hover());
        ui.painter().rect_filled(bar, CornerRadius::ZERO, tab_bar);
        ui.painter().line_segment(
            [bar.left_bottom(), bar.right_bottom()],
            Stroke::new(1.0, border),
        );

        // Right side: Theme toggle (Sun / Moon)
        let theme_w = 40.0;
        let theme_rect = Rect::from_min_max(
            Pos2::new(bar.right() - theme_w, bar.top()),
            Pos2::new(bar.right(), bar.bottom() - 1.0),
        );
        // A hairline divides the toggle from the tabs, like the launcher's header cells.
        ui.painter().line_segment(
            [
                Pos2::new(theme_rect.left() + 0.5, bar.top()),
                Pos2::new(theme_rect.left() + 0.5, bar.bottom()),
            ],
            Stroke::new(1.0, border),
        );
        let theme_resp = ui
            .interact(
                theme_rect,
                egui::Id::unique("theme-toggle-tab"),
                Sense::click(),
            )
            .on_hover_text(if dark {
                "Switch to default Light"
            } else {
                "Switch to default Dark"
            });
        if theme_resp.hovered() {
            ui.painter()
                .rect_filled(theme_rect, CornerRadius::ZERO, hover);
        }
        icons::draw(
            ui.painter(),
            Rect::from_center_size(theme_rect.center(), Vec2::splat(16.0)),
            if dark { Icon::Sun } else { Icon::Moon },
            icon,
            Color32::TRANSPARENT,
        );
        if theme_resp.clicked() {
            let next = if dark {
                ThemeMode::Light
            } else {
                ThemeMode::Dark
            };
            self.switch_to_default_theme(ui.ctx(), next);
        }
        self.control_rects.insert("Theme Toggle".into(), theme_rect);

        // Far left: Home button (always present, highlighted when on Home view or empty workspace)
        let home_w = 44.0;
        let home_rect = Rect::from_min_size(bar.min, Vec2::new(home_w, HEIGHT));
        let home_active = self.view != View::TranscriptionLibrary
            && (matches!(self.view, View::Home | View::Projects) || !self.has_document());
        let home_icon_tint = self.toolbar_icon_tint(palette, true);
        let home_resp = ui
            .interact(home_rect, egui::Id::unique("home-tab"), Sense::click())
            .on_hover_text("Home");
        if home_active {
            ui.painter()
                .rect_filled(home_rect, CornerRadius::ZERO, tab_active);
            ui.painter().line_segment(
                [home_rect.left_bottom(), home_rect.right_bottom()],
                Stroke::new(1.0, tab_active),
            );
        } else if home_resp.hovered() {
            ui.painter()
                .rect_filled(home_rect, CornerRadius::ZERO, hover);
        }
        icons::draw(
            ui.painter(),
            Rect::from_center_size(home_rect.center(), Vec2::splat(16.0)),
            Icon::Home,
            home_icon_tint,
            Color32::TRANSPARENT,
        );
        if home_resp.clicked() {
            self.view = View::Home;
        }
        self.control_rects.insert("Home Tab".into(), home_rect);

        // Vertical divider segment after Home button
        let sep_x = home_rect.right();
        ui.painter().line_segment(
            [Pos2::new(sep_x, bar.top()), Pos2::new(sep_x, bar.bottom())],
            Stroke::new(1.0, border),
        );

        // Middle scrollable area for tabs and the add new document button
        let scroll_rect = Rect::from_min_max(
            Pos2::new(sep_x + 1.0, bar.top()),
            Pos2::new((bar.right() - theme_w).max(sep_x + 1.0), bar.bottom()),
        );

        let mut tabs = self.tab_order.clone();
        tabs.retain(|tab| match tab {
            WorkspaceTab::TranscriptionLibrary => self.transcription_library.tab_is_open(),
            WorkspaceTab::Document(id) => self.open_documents.contains(id),
        });
        for id in self.open_documents.iter().copied() {
            let tab = WorkspaceTab::Document(id);
            if !tabs.contains(&tab) {
                tabs.push(tab);
            }
        }
        if self.transcription_library.tab_is_open()
            && !tabs.contains(&WorkspaceTab::TranscriptionLibrary)
        {
            tabs.push(WorkspaceTab::TranscriptionLibrary);
        }
        self.tab_order.clone_from(&tabs);

        let mut switch_tab = None;
        let mut close_tab = None;
        let mut rename_subtitle_tab = None;
        let mut reorder_tabs = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(scroll_rect), |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("document-tabs-scroll")
                .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;

                        for target in tabs {
                            let (title, active, dirty, subtitle_track, tab_icon) = match target {
                                WorkspaceTab::TranscriptionLibrary => (
                                    crate::transcription_library::MODE_NAME,
                                    self.view == View::TranscriptionLibrary,
                                    false,
                                    false,
                                    Icon::BookOpen,
                                ),
                                WorkspaceTab::Document(id) => {
                                    let current = id == self.active_document;
                                    let (title, document) = if current {
                                        let document = &self.session.document;
                                        (document.title_page.title.as_str(), Some(document))
                                    } else {
                                        self.library
                                            .projects
                                            .iter()
                                            .flat_map(|project| &project.documents)
                                            .find(|document| document.id == id)
                                            .map_or(("", None), |entry| {
                                                (
                                                    entry.title.as_str(),
                                                    Some(entry.document.as_ref()),
                                                )
                                            })
                                    };
                                    let subtitle_track = document.is_some_and(|document| {
                                        document
                                            .paragraphs
                                            .iter()
                                            .any(|cue| cue.subtitle_timing.is_some())
                                    });
                                    (
                                        title,
                                        current
                                            && !home_active
                                            && self.view != View::TranscriptionLibrary,
                                        current && self.session.dirty(),
                                        subtitle_track,
                                        Icon::Documents,
                                    )
                                }
                            };
                            let title = if title.trim().is_empty() {
                                "Untitled Screenplay"
                            } else {
                                title.trim()
                            };
                            let display_source =
                                title.split_whitespace().collect::<Vec<_>>().join(" ");
                            let font_id = FontId::proportional(12.5);
                            let galley = ui.painter().layout_no_wrap(
                                display_source.clone(),
                                font_id.clone(),
                                if active { text } else { text_secondary },
                            );
                            let mark_w = 22.0;
                            let close_w = 26.0;
                            let dot_w = if dirty { 12.0 } else { 0.0 };
                            let width = (galley.size().x + mark_w + close_w + dot_w + 18.0)
                                .clamp(120.0, 220.0);

                            let (tab, _) =
                                ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());
                            let close_rect = Rect::from_center_size(
                                Pos2::new(tab.right() - 15.0, tab.center().y),
                                Vec2::splat(18.0),
                            );
                            let body_rect = Rect::from_min_max(
                                tab.min,
                                Pos2::new(close_rect.left(), tab.bottom()),
                            );
                            let body = ui
                                .interact(
                                    body_rect,
                                    egui::Id::unique(("workspace-tab", target)),
                                    Sense::click_and_drag(),
                                )
                                .on_hover_text(title)
                                .on_hover_cursor(egui::CursorIcon::Grab);
                            body.dnd_set_drag_payload(target);
                            let drop_after = body
                                .dnd_hover_payload::<WorkspaceTab>()
                                .filter(|source| **source != target)
                                .map(|_| {
                                    ui.ctx()
                                        .pointer_interact_pos()
                                        .is_some_and(|position| position.x >= tab.center().x)
                                });
                            if let Some(source) = body.dnd_release_payload::<WorkspaceTab>() {
                                let pointer_x = ui
                                    .ctx()
                                    .pointer_interact_pos()
                                    .map_or(tab.center().x, |position| position.x);
                                let after = pointer_x >= tab.center().x;
                                reorder_tabs = Some((*source, target, after));
                            }
                            let is_hovered = body.hovered()
                                || tab.contains(
                                    ui.input(|i| i.pointer.hover_pos())
                                        .unwrap_or(Pos2::new(-1000.0, -1000.0)),
                                );

                            if active {
                                ui.painter()
                                    .rect_filled(tab, CornerRadius::ZERO, tab_active);
                                ui.painter().line_segment(
                                    [tab.left_bottom(), tab.right_bottom()],
                                    Stroke::new(1.0, tab_active),
                                );
                            } else if is_hovered {
                                ui.painter().rect_filled(tab, CornerRadius::ZERO, hover);
                            }
                            if let Some(after) = drop_after {
                                let marker_x = if after { tab.right() } else { tab.left() };
                                ui.painter().line_segment(
                                    [
                                        Pos2::new(marker_x, tab.top() + 3.0),
                                        Pos2::new(marker_x, tab.bottom() - 3.0),
                                    ],
                                    Stroke::new(2.0, accent),
                                );
                            }

                            // Document logo / icon
                            icons::draw(
                                ui.painter(),
                                Rect::from_center_size(
                                    Pos2::new(tab.left() + 16.0, tab.center().y),
                                    Vec2::splat(14.0),
                                ),
                                tab_icon,
                                if active { accent } else { icon_secondary },
                                Color32::TRANSPARENT,
                            );

                            // Document title
                            let text_left = tab.left() + 29.0;
                            let max_text_w = width - (29.0 + close_w + dot_w + 4.0);
                            let clip_rect = Rect::from_min_size(
                                Pos2::new(text_left, tab.top()),
                                Vec2::new(max_text_w.max(10.0), HEIGHT),
                            );
                            let display_title =
                                middle_ellipsize(ui, &display_source, max_text_w.max(10.0), 12.5);
                            let text_galley = ui.painter().layout_no_wrap(
                                display_title,
                                font_id,
                                if active { text } else { text_secondary },
                            );
                            ui.painter().with_clip_rect(clip_rect).galley(
                                Pos2::new(text_left, tab.center().y - text_galley.size().y * 0.5),
                                text_galley.clone(),
                                if active { text } else { text_secondary },
                            );

                            // Unsaved dot
                            if dirty {
                                let dot_x = text_left + text_galley.size().x.min(max_text_w) + 4.0;
                                ui.painter().text(
                                    Pos2::new(dot_x, tab.center().y),
                                    Align2::LEFT_CENTER,
                                    "•",
                                    FontId::proportional(14.0),
                                    text,
                                );
                            }

                            // Close button (visible on hover or active)
                            if is_hovered || active {
                                let close = ui
                                    .interact(
                                        close_rect,
                                        egui::Id::unique(("close-workspace-tab", target)),
                                        Sense::click(),
                                    )
                                    .on_hover_text("Close tab");
                                if close.hovered() {
                                    ui.painter().rect_filled(
                                        close_rect,
                                        CornerRadius::ZERO,
                                        pressed,
                                    );
                                }
                                icons::draw(
                                    ui.painter(),
                                    close_rect.shrink(4.0),
                                    Icon::Close,
                                    if close.hovered() {
                                        text
                                    } else {
                                        icon_secondary
                                    },
                                    Color32::TRANSPARENT,
                                );
                                if close.clicked() {
                                    close_tab = Some(target);
                                }
                            }

                            if body.clicked() && close_tab.is_none() {
                                switch_tab = Some(target);
                            }
                            if body.middle_clicked() {
                                close_tab = Some(target);
                            }
                            if subtitle_track && let WorkspaceTab::Document(id) = target {
                                if body.double_clicked() {
                                    switch_tab = Some(target);
                                    rename_subtitle_tab = Some(id);
                                }
                                body.context_menu(|ui| {
                                    let enabled = self
                                        .menu_action_state(
                                            MenuAction::View(View::SubtitleEditor),
                                            ui.ctx(),
                                        )
                                        .enabled;
                                    let rename = ui.add_enabled(
                                        enabled,
                                        egui::Button::new("Rename Subtitle Track…"),
                                    );
                                    self.control_rects
                                        .insert("Rename Subtitle Track Menu".into(), rename.rect);
                                    if rename.clicked() {
                                        switch_tab = Some(target);
                                        rename_subtitle_tab = Some(id);
                                        ui.close();
                                    }
                                });
                            }

                            // Divider between tabs
                            ui.painter().line_segment(
                                [
                                    Pos2::new(tab.right(), tab.top()),
                                    Pos2::new(tab.right(), tab.bottom()),
                                ],
                                Stroke::new(1.0, border),
                            );

                            match target {
                                WorkspaceTab::TranscriptionLibrary => {
                                    self.control_rects
                                        .insert("Transcription Library Tab".into(), tab);
                                    self.control_rects.insert(
                                        "Close Transcription Library Tab".into(),
                                        close_rect,
                                    );
                                }
                                WorkspaceTab::Document(id) => {
                                    self.control_rects.insert(format!("Document Tab {id}"), tab);
                                    self.control_rects
                                        .insert(format!("Close Tab {id}"), close_rect);
                                }
                            }
                        }

                        // Add new document button (+) placed right next to the tabs!
                        let (plus_slot, _) =
                            ui.allocate_exact_size(Vec2::new(38.0, HEIGHT), Sense::hover());
                        let plus_rect =
                            Rect::from_center_size(plus_slot.center(), Vec2::splat(28.0));
                        let plus = ui
                            .interact(
                                plus_rect,
                                egui::Id::unique("new-document-tab"),
                                Sense::click(),
                            )
                            .on_hover_text("New screenplay");
                        if plus.hovered() {
                            ui.painter()
                                .rect_filled(plus_rect, CornerRadius::ZERO, hover);
                        }
                        icons::draw(
                            ui.painter(),
                            plus_rect.shrink(7.0),
                            Icon::Plus,
                            icon,
                            Color32::TRANSPARENT,
                        );
                        self.control_rects
                            .insert("New Document Tab".into(), plus_rect);
                        if plus.clicked() {
                            self.file_action = Some(FileAction::New);
                        }
                    });
                });
        });

        if let Some((source, target, after)) = reorder_tabs
            && source != target
            && let Some(source_index) = self.tab_order.iter().position(|tab| *tab == source)
        {
            let source = self.tab_order.remove(source_index);
            if let Some(target_index) = self.tab_order.iter().position(|tab| *tab == target) {
                self.tab_order
                    .insert(target_index + usize::from(after), source);
                self.open_documents = self
                    .tab_order
                    .iter()
                    .filter_map(|tab| match tab {
                        WorkspaceTab::Document(id) => Some(*id),
                        WorkspaceTab::TranscriptionLibrary => None,
                    })
                    .collect();
            } else {
                self.tab_order.insert(source_index, source);
            }
        }

        if let Some(target) = switch_tab {
            match target {
                WorkspaceTab::TranscriptionLibrary => self.open_transcription_library(),
                WorkspaceTab::Document(id) => {
                    if id == self.active_document
                        && (home_active || self.view == View::TranscriptionLibrary)
                    {
                        self.view = if self
                            .session
                            .document
                            .paragraphs
                            .iter()
                            .any(|cue| cue.subtitle_timing.is_some())
                        {
                            View::SubtitleEditor
                        } else {
                            View::Pages
                        };
                    } else if id != self.active_document {
                        if let Some(project_id) = self.library.projects.iter().find_map(|p| {
                            p.documents
                                .iter()
                                .any(|document| document.id == id)
                                .then_some(p.id)
                        }) {
                            self.open_script(project_id, id);
                        } else {
                            self.active_document = id;
                            self.view = View::Pages;
                        }
                    } else if self.view != View::SubtitleEditor {
                        self.view = View::Pages;
                    }
                }
            }
        }

        if rename_subtitle_tab == Some(self.active_document) {
            self.begin_subtitle_track_rename(ui.ctx());
        }

        match close_tab {
            Some(WorkspaceTab::TranscriptionLibrary) => self.close_transcription_library_tab(),
            Some(WorkspaceTab::Document(id)) if id == self.active_document => {
                self.file_action = Some(FileAction::CloseDocument);
            }
            Some(WorkspaceTab::Document(id)) => {
                self.open_documents.retain(|open_id| *open_id != id)
            }
            None => {}
        }
    }

    pub(crate) fn menu_bar(&mut self, ui: &mut egui::Ui) {
        let palette = self.palette();
        let cmd = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl+"
        };
        let shift = if cfg!(target_os = "macos") {
            "⇧"
        } else {
            "Shift+"
        };
        let opt = if cfg!(target_os = "macos") {
            "⌥"
        } else {
            "Alt+"
        };

        let menu_bar_res = egui::MenuBar::new().ui(ui, |ui| {
            ui.style_mut().spacing.item_spacing = Vec2::new(2.0, 0.0);
            ui.style_mut().spacing.button_padding = Vec2::new(7.0, 3.0);
            ui.style_mut().visuals.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
            ui.style_mut().visuals.widgets.inactive.bg_stroke = Stroke::NONE;
            ui.style_mut().override_font_id = Some(FontId::proportional(12.0));

            // 1. File
            let resp = ui
                .menu_button("File", |ui| {
                    self.menu_file(ui, cmd, shift);
                })
                .response;
            self.control_rects.insert("Menu File".into(), resp.rect);
            self.control_rects.insert("File Menu".into(), resp.rect);

            // 2. Edit
            let resp = ui
                .add_enabled_ui(
                    self.has_document() || self.view == View::TranscriptionLibrary,
                    |ui| {
                        ui.menu_button("Edit", |ui| {
                            self.menu_edit(ui, cmd, shift, opt);
                        })
                    },
                )
                .inner
                .response;
            self.control_rects.insert("Menu Edit".into(), resp.rect);
            self.control_rects.insert("Edit Menu".into(), resp.rect);

            // 3. View
            let resp = ui
                .menu_button("View", |ui| {
                    self.menu_view(ui, cmd, shift);
                })
                .response;
            self.control_rects.insert("Menu View".into(), resp.rect);
            self.control_rects.insert("View Menu".into(), resp.rect);

            if self.view == View::TranscriptionLibrary
                || self.session.document.kind.is_visual_workspace()
            {
                let response = ui.menu_button("Help", |ui| self.menu_help(ui)).response;
                self.control_rects.insert("Menu Help".into(), response.rect);
                return;
            }

            // 4. Format
            let resp = ui
                .add_enabled_ui(self.has_document(), |ui| {
                    ui.menu_button("Format", |ui| {
                        self.menu_format(ui, cmd, shift, opt);
                    })
                })
                .inner
                .response;
            self.control_rects.insert("Menu Format".into(), resp.rect);
            self.control_rects.insert("Format Menu".into(), resp.rect);

            // 5. Insert
            let resp = ui
                .add_enabled_ui(self.has_document(), |ui| {
                    ui.menu_button("Insert", |ui| {
                        self.menu_insert(ui, cmd, shift);
                    })
                })
                .inner
                .response;
            self.control_rects.insert("Menu Insert".into(), resp.rect);
            self.control_rects.insert("Insert Menu".into(), resp.rect);

            // 6. Document
            let resp = ui
                .add_enabled_ui(self.has_document(), |ui| {
                    ui.menu_button("Document", |ui| {
                        self.menu_document(ui, cmd);
                    })
                })
                .inner
                .response;
            self.control_rects.insert("Menu Document".into(), resp.rect);
            self.control_rects.insert("Document Menu".into(), resp.rect);

            // 7. Tools
            let resp = ui
                .add_enabled_ui(self.has_document(), |ui| {
                    ui.menu_button("Tools", |ui| {
                        self.menu_tools(ui);
                    })
                })
                .inner
                .response;
            self.control_rects.insert("Menu Tools".into(), resp.rect);
            self.control_rects.insert("Tools Menu".into(), resp.rect);

            // 8. Production
            let resp = ui
                .add_enabled_ui(self.has_document(), |ui| {
                    ui.menu_button("Production", |ui| {
                        self.menu_production(ui);
                    })
                })
                .inner
                .response;
            self.control_rects
                .insert("Menu Production".into(), resp.rect);
            self.control_rects
                .insert("Production Menu".into(), resp.rect);

            // 9. Help
            let resp = ui
                .menu_button("Help", |ui| {
                    self.menu_help(ui);
                })
                .response;
            self.control_rects.insert("Menu Help".into(), resp.rect);
            self.control_rects.insert("Help Menu".into(), resp.rect);
        });

        let line_y = menu_bar_res.response.rect.bottom();
        ui.painter().line_segment(
            [
                Pos2::new(menu_bar_res.response.rect.left(), line_y),
                Pos2::new(menu_bar_res.response.rect.right(), line_y),
            ],
            Stroke::new(1.0, palette.line),
        );
    }

    pub(crate) fn menu_file(&mut self, ui: &mut egui::Ui, cmd: &str, shift: &str) {
        if self.view == View::TranscriptionLibrary {
            for (label, file_action) in [
                (
                    crate::transcription_library::PICK_FOLDER,
                    FileAction::OpenTranscriptionFolder,
                ),
                #[cfg(not(target_arch = "wasm32"))]
                (
                    "Reload Library Folder",
                    FileAction::ReloadTranscriptionFolder,
                ),
                (
                    "Export Search Results…",
                    FileAction::ExportTranscriptionResults,
                ),
            ] {
                let action = MenuAction::File(file_action);
                let mut button = egui::Button::new(label);
                if file_action == FileAction::OpenTranscriptionFolder {
                    button = button.shortcut_text(format!("{cmd}O"));
                }
                if ui
                    .add_enabled(self.menu_action_state(action, ui.ctx()).enabled, button)
                    .clicked()
                {
                    self.run_menu_action(action, ui.ctx());
                    ui.close();
                }
            }
            return;
        }
        let r = ui.add(egui::Button::new("New Screenplay").shortcut_text(format!("{cmd}N")));
        self.control_rects.insert("New Screenplay".into(), r.rect);
        if r.clicked() {
            self.file_action = Some(FileAction::New);
            ui.close();
        }
        let r = ui.add(egui::Button::new("New Novel").shortcut_text(format!("{shift}{cmd}N")));
        self.control_rects.insert("New Novel".into(), r.rect);
        if r.clicked() {
            self.file_action = Some(FileAction::NewNovel);
            ui.close();
        }
        let r = ui.button("New Academic Writing");
        self.control_rects
            .insert("New Academic Writing".into(), r.rect);
        if r.clicked() {
            self.file_action = Some(FileAction::NewAcademicWriting);
            ui.close();
        }
        let r = ui.button("New Multi-Cam Sitcom");
        self.control_rects
            .insert("New Multi-Cam Sitcom".into(), r.rect);
        if r.clicked() {
            self.file_action = Some(FileAction::NewMultiCamSitcom);
            ui.close();
        }
        let r = ui.button("New Storyboard");
        self.control_rects.insert("New Storyboard".into(), r.rect);
        if r.clicked() {
            self.file_action = Some(FileAction::NewStoryboard);
            ui.close();
        }
        let r = ui.button("New Pitch Deck");
        self.control_rects.insert("New Pitch Deck".into(), r.rect);
        if r.clicked() {
            self.file_action = Some(FileAction::NewPitchDeck);
            ui.close();
        }
        let r = ui.button("New Subtitle Track");
        self.control_rects
            .insert("New Subtitle Track".into(), r.rect);
        if r.clicked() {
            self.file_action = Some(FileAction::NewSubtitles);
            ui.close();
        }
        let r = ui.add(egui::Button::new("Open Script…").shortcut_text(format!("{cmd}O")));
        self.control_rects.insert("Open Script…".into(), r.rect);
        if r.clicked() {
            self.file_action = Some(FileAction::Open);
            ui.close();
        }
        if ui.button("Open Project…").clicked() {
            self.file_action = Some(FileAction::OpenProject);
            ui.close();
        }
        if ui.button("Sample Screenplay").clicked() {
            self.file_action = Some(FileAction::Sample);
            ui.close();
        }
        ui.separator();
        let is_screenplay = !self.has_document()
            || self.session.document.kind == scrupulous_studio_doc::DocumentKind::Screenplay;
        let is_long_form = self.session.document.kind.is_long_form();
        let supports_exports = is_screenplay || is_long_form;
        if is_screenplay {
            ui.menu_button("Import", |ui| {
                let any_label = scrupulous_switcher::ImportFormat::AnySupported.label();
                let r = ui.button(any_label);
                self.control_rects.insert(any_label.into(), r.rect);
                if r.clicked() {
                    self.file_action = Some(FileAction::ImportFormat(
                        scrupulous_switcher::ImportFormat::AnySupported,
                    ));
                    ui.close();
                }

                ui.separator();
                for (group, formats) in scrupulous_switcher::ImportFormat::GROUPS {
                    ui.menu_button(*group, |ui| {
                        if *group == "Video and subtitles" && !cfg!(target_arch = "wasm32") {
                            let r = ui.button("Video + Subtitles Mode…");
                            self.control_rects
                                .insert("Video + Subtitles Mode…".into(), r.rect);
                            if r.clicked() {
                                self.file_action = Some(FileAction::ImportSubtitleVideo);
                                ui.close();
                            }
                            ui.separator();
                        }
                        for fmt in *formats {
                            if cfg!(target_arch = "wasm32")
                                && *fmt == scrupulous_switcher::ImportFormat::Debugging
                            {
                                continue;
                            }
                            let r = ui.button(fmt.label());
                            self.control_rects.insert(fmt.label().into(), r.rect);
                            if r.clicked() {
                                self.file_action = Some(FileAction::ImportFormat(*fmt));
                                ui.close();
                            }
                        }
                        if *group == "PDF tools"
                            && ui.button("Add PDF Import Correction…").clicked()
                        {
                            self.file_action = Some(FileAction::AddPdfDebugCorrection);
                            ui.close();
                        }
                    });
                }
            });
        } else if !self.session.document.kind.is_visual_workspace() {
            ui.menu_button("Import", |ui| {
                ui.menu_button("Documents and ebooks", |ui| {
                    for format in [
                        scrupulous_switcher::ImportFormat::Epub,
                        scrupulous_switcher::ImportFormat::Fb2,
                    ] {
                        let r = ui.button(format.label());
                        self.control_rects.insert(format.label().into(), r.rect);
                        if r.clicked() {
                            self.file_action = Some(FileAction::ImportFormat(format));
                            ui.close();
                        }
                    }
                });
                ui.separator();
                if ui.button("Add PDF Import Correction…").clicked() {
                    self.file_action = Some(FileAction::AddPdfDebugCorrection);
                    ui.close();
                }
            });
        } else if self.session.document.kind == scrupulous_studio_doc::DocumentKind::Storyboard {
            ui.menu_button("Import", |ui| {
                let action = FileAction::ImportStoryboardSvg;
                let enabled = self
                    .menu_action_state(MenuAction::File(action), ui.ctx())
                    .enabled;
                let response = ui.add_enabled(enabled, egui::Button::new("SVG Drawing…"));
                self.control_rects
                    .insert("Import SVG Drawing".into(), response.rect);
                if response.clicked() {
                    self.file_action = Some(action);
                    ui.close();
                }
            });
        }
        if !self.has_document() {
            ui.separator();
            ui.add_enabled(
                false,
                egui::Button::new("Save").shortcut_text(format!("{cmd}S")),
            );
            if ui
                .add_enabled(self.unsaved(), egui::Button::new("Save Project"))
                .clicked()
            {
                self.file_action = Some(FileAction::SaveProject);
                ui.close();
            }
            if self.recovery_path.is_some() && ui.button("Recover Workspace").clicked() {
                self.file_action = Some(FileAction::Recover);
                ui.close();
            }
            ui.separator();
            self.menu_close_tab(ui, cmd);
            let r = ui.add(egui::Button::new("Quit Scrupulous").shortcut_text(format!("{cmd}Q")));
            self.control_rects.insert("Quit Scrupulous".into(), r.rect);
            if r.clicked() {
                self.file_action = Some(FileAction::Quit);
                ui.close();
            }
            return;
        }
        ui.separator();
        let r = ui.add(egui::Button::new("Save").shortcut_text(format!("{cmd}S")));
        self.control_rects.insert("Save Screenplay".into(), r.rect);
        if r.clicked() {
            self.file_action = Some(FileAction::Save);
            ui.close();
        }
        let r =
            ui.add(egui::Button::new("Save Script As…").shortcut_text(format!("{shift}{cmd}S")));
        self.control_rects.insert("Save Script As…".into(), r.rect);
        if r.clicked() {
            self.file_action = Some(FileAction::SaveAs);
            ui.close();
        }
        if ui.button("Save Project").clicked() {
            self.file_action = Some(FileAction::SaveProject);
            ui.close();
        }
        if ui
            .add_enabled(
                self.session.path.is_some()
                    && self.session.document.kind
                        == scrupulous_studio_doc::DocumentKind::Screenplay,
                egui::Button::new("Backup Vault…"),
            )
            .clicked()
        {
            self.file_action = Some(FileAction::BackupVault);
            ui.close();
        }
        if self.recovery_path.is_some() && ui.button("Recover Workspace").clicked() {
            self.file_action = Some(FileAction::Recover);
            ui.close();
        }
        ui.separator();
        if supports_exports {
            ui.menu_button("Export", |ui| {
                let r = ui.add(egui::Button::new("Export PDF…").shortcut_text(format!("{cmd}P")));
                self.control_rects.insert("Export PDF…".into(), r.rect);
                if r.clicked() {
                    self.file_action = Some(FileAction::Export("pdf"));
                    ui.close();
                }
                for mode in [RasterPdfMode::AntiAi, RasterPdfMode::ImageBased] {
                    if !mode.supports_document_kind(self.session.document.kind) {
                        continue;
                    }
                    let label = format!("{}…", mode.export_title());
                    let r = ui.button(&label);
                    self.control_rects.insert(label, r.rect);
                    if r.clicked() {
                        self.file_action = Some(FileAction::ExportRasterPdf(mode));
                        ui.close();
                    }
                }
                if is_screenplay && self.mp4_export_available {
                    let r = ui.button("Export MP4 Video…");
                    self.control_rects
                        .insert("Export MP4 Video…".into(), r.rect);
                    if r.clicked() {
                        self.file_action = Some(FileAction::ExportMp4Video);
                        ui.close();
                    }
                }
                if self.view == View::SubtitleEditor {
                    for (label, ext) in [
                        ("SubRip Subtitles (.srt)", "srt"),
                        ("WebVTT Subtitles (.vtt)", "vtt"),
                        ("Advanced SubStation Alpha (.ass)", "ass"),
                        ("SubStation Alpha (.ssa)", "ssa"),
                    ] {
                        let r = ui.button(label);
                        self.control_rects.insert(format!("Export {label}"), r.rect);
                        if r.clicked() {
                            self.file_action = Some(FileAction::Export(ext));
                            ui.close();
                        }
                    }
                }
                if is_screenplay {
                    let r = ui.button("Batch Watermark…");
                    self.control_rects.insert("Batch Watermark…".into(), r.rect);
                    if r.clicked() {
                        self.batch_watermark_open = true;
                        ui.close();
                    }
                }

                ui.separator();
                for (group, formats) in
                    scrupulous_switcher::ExportFormat::groups_for(self.session.document.kind)
                {
                    ui.menu_button(*group, |ui| {
                        for fmt in *formats {
                            let r = ui.button(fmt.label());
                            self.control_rects.insert(fmt.label().into(), r.rect);
                            if r.clicked() {
                                self.file_action = Some(FileAction::ExportFormat(*fmt));
                                ui.close();
                            }
                        }
                        if *group == "Production" {
                            ui.separator();
                            if ui.button("Export Shooting Schedule…").clicked() {
                                self.file_action = Some(FileAction::ExportSchedule);
                                ui.close();
                            }
                        }
                    });
                }
            });
        } else if self.session.document.kind == scrupulous_studio_doc::DocumentKind::Storyboard {
            ui.menu_button("Export", |ui| {
                let action = FileAction::ExportStoryboardSvg;
                let enabled = self
                    .menu_action_state(MenuAction::File(action), ui.ctx())
                    .enabled;
                let response = ui.add_enabled(enabled, egui::Button::new("SVG Drawing…"));
                self.control_rects
                    .insert("Export SVG Drawing".into(), response.rect);
                if response.clicked() {
                    self.file_action = Some(action);
                    ui.close();
                }
            });
        } else {
            ui.add_enabled(false, egui::Button::new("Export (writing documents only)"));
        }
        ui.separator();
        self.menu_close_tab(ui, cmd);
        let r = ui.add(egui::Button::new("Quit Scrupulous").shortcut_text(format!("{cmd}Q")));
        self.control_rects.insert("Quit Scrupulous".into(), r.rect);
        if r.clicked() {
            self.file_action = Some(FileAction::Quit);
            ui.close();
        }
    }

    fn menu_close_tab(&mut self, ui: &mut egui::Ui, cmd: &str) {
        let action = MenuAction::File(FileAction::CloseDocument);
        let label = match self.session.document.kind {
            scrupulous_studio_doc::DocumentKind::Storyboard => "Close Storyboard",
            scrupulous_studio_doc::DocumentKind::PitchDeck => "Close Pitch Deck",
            scrupulous_studio_doc::DocumentKind::AcademicWriting => "Close Academic Writing",
            _ => "Close Screenplay",
        };
        let response = ui.add_enabled(
            self.menu_action_state(action, ui.ctx()).enabled,
            egui::Button::new(label).shortcut_text(format!("{cmd}W")),
        );
        self.control_rects.insert(label.into(), response.rect);
        if response.clicked() {
            self.run_menu_action(action, ui.ctx());
            ui.close();
        }
    }

    fn menu_edit(&mut self, ui: &mut egui::Ui, cmd: &str, shift: &str, opt: &str) {
        if self.view == View::TranscriptionLibrary {
            if ui
                .add(egui::Button::new("Search Library…").shortcut_text(format!("{cmd}F")))
                .clicked()
            {
                self.run_menu_action(MenuAction::Find, ui.ctx());
                ui.close();
            }
            if ui.button("Emojis…").clicked() {
                self.run_menu_action(MenuAction::Emojis, ui.ctx());
                ui.close();
            }
            return;
        }
        if self.session.document.kind.is_visual_workspace() {
            for (label, action) in [
                ("Undo", MenuAction::Undo),
                ("Redo", MenuAction::Redo),
                ("Cut", MenuAction::Cut),
                ("Copy", MenuAction::Copy),
                ("Select All", MenuAction::SelectAll),
            ] {
                let enabled = self.menu_action_state(action, ui.ctx()).enabled;
                let response = ui.add_enabled(enabled, egui::Button::new(label));
                self.control_rects
                    .insert(format!("Edit {label}"), response.rect);
                if response.clicked() {
                    self.run_menu_action(action, ui.ctx());
                    ui.close();
                }
            }
            if ui.button("Paste").clicked() {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                ui.close();
            }
            ui.separator();
            if ui.button("Emojis…").clicked() {
                self.run_menu_action(MenuAction::Emojis, ui.ctx());
                ui.close();
            }
            return;
        }
        let r = ui.add_enabled(
            self.session.can_undo(),
            egui::Button::new("Undo").shortcut_text(format!("{cmd}Z")),
        );
        self.control_rects.insert("Edit Undo".into(), r.rect);
        if r.clicked() {
            self.session.undo();
            ui.close();
        }
        let r = ui.add_enabled(
            self.session.can_redo(),
            egui::Button::new("Redo").shortcut_text(format!("{shift}{cmd}Z")),
        );
        self.control_rects.insert("Edit Redo".into(), r.rect);
        if r.clicked() {
            self.session.redo();
            ui.close();
        }
        ui.separator();
        let r = ui.add(egui::Button::new("Cut").shortcut_text(format!("{cmd}X")));
        if r.clicked() {
            self.run_menu_action(MenuAction::Cut, ui.ctx());
            ui.close();
        }
        let r = ui.add(egui::Button::new("Copy").shortcut_text(format!("{cmd}C")));
        if r.clicked() {
            self.run_menu_action(MenuAction::Copy, ui.ctx());
            ui.close();
        }
        for (label, action) in [
            ("Copy as Fountain Text", MenuAction::CopyFountain),
            ("Paste Fountain Text", MenuAction::PasteFountain),
            ("Copy as Plain Text", MenuAction::CopyPlainText),
        ] {
            let enabled = self.menu_action_state(action, ui.ctx()).enabled;
            let response = ui.add_enabled(enabled, egui::Button::new(label));
            self.control_rects.insert(label.into(), response.rect);
            if response.clicked() {
                self.run_menu_action(action, ui.ctx());
                ui.close();
            }
        }
        let r = ui.add(egui::Button::new("Select All").shortcut_text(format!("{cmd}A")));
        if r.clicked() {
            self.select_all(ui.ctx());
            ui.close();
        }
        ui.separator();
        let r = ui.add(egui::Button::new("Find…").shortcut_text(format!("{cmd}F")));
        self.control_rects.insert("Find…".into(), r.rect);
        if r.clicked() {
            self.find_open = true;
            ui.close();
        }
        if ui.button("Find and Replace…").clicked() {
            self.find_open = true;
            ui.close();
        }
        ui.separator();
        let resp = ui.add(egui::Button::new("Elements…").shortcut_text(format!("{cmd}{opt}E")));
        self.control_rects.insert("Edit Elements".into(), resp.rect);
        if resp.clicked() {
            self.open_elements_editor();
            ui.close();
        }
        if ui.button("SmartType…").clicked() {
            self.open_smart_types_editor();
            ui.close();
        }
        ui.separator();
        if ui.button("Spelling and Grammar (F7)").clicked() {
            self.next_proofing_issue();
            ui.close();
        }
        ui.separator();
        if ui.button("Emojis…").clicked() {
            self.run_menu_action(MenuAction::Emojis, ui.ctx());
            ui.close();
        }
    }

    fn menu_view(&mut self, ui: &mut egui::Ui, cmd: &str, shift: &str) {
        if !cfg!(target_arch = "wasm32") {
            let state = self.menu_action_state(MenuAction::Fullscreen, ui.ctx());
            let label = if state.checked {
                "Exit Full Screen"
            } else {
                "Enter Full Screen"
            };
            let shortcut = if cfg!(target_os = "macos") {
                "⌃⌘F"
            } else {
                "F11"
            };
            let response = ui.add_enabled(
                state.enabled,
                egui::Button::new(label).shortcut_text(shortcut),
            );
            self.control_rects
                .insert("Menu Fullscreen".into(), response.rect);
            if response.clicked() {
                self.run_menu_action(MenuAction::Fullscreen, ui.ctx());
                ui.close();
            }
        }
        let console_action = MenuAction::Toggle(MenuToggle::Console);
        let console_state = self.menu_action_state(console_action, ui.ctx());
        let console_button = egui::Button::selectable(console_state.checked, "Console")
            .shortcut_text("Ctrl+`".to_owned());
        let console_response = ui.add_enabled(console_state.enabled, console_button);
        self.control_rects
            .insert("Menu Console".into(), console_response.rect);
        if console_response.clicked() {
            self.run_menu_action(console_action, ui.ctx());
            ui.close();
        }
        ui.separator();
        let library = MenuAction::View(View::TranscriptionLibrary);
        if ui
            .selectable_label(
                self.view == View::TranscriptionLibrary,
                crate::transcription_library::MODE_NAME,
            )
            .clicked()
        {
            self.run_menu_action(library, ui.ctx());
            ui.close();
        }
        if self.view == View::TranscriptionLibrary {
            for (label, action) in [
                ("Welcome", MenuAction::View(View::Home)),
                ("Projects", MenuAction::View(View::Projects)),
                ("Inspector", MenuAction::Toggle(MenuToggle::Inspector)),
            ] {
                let state = self.menu_action_state(action, ui.ctx());
                if ui
                    .add_enabled(
                        state.enabled,
                        egui::Button::selectable(state.checked, label),
                    )
                    .clicked()
                {
                    self.run_menu_action(action, ui.ctx());
                    ui.close();
                }
            }
            ui.separator();
            for mode in ThemeMode::ALL {
                if ui
                    .selectable_label(self.theme_mode == mode, mode.label())
                    .clicked()
                {
                    self.switch_to_default_theme(ui.ctx(), mode);
                    ui.close();
                }
            }
            return;
        }
        if !self.has_document() || self.session.document.kind.is_visual_workspace() {
            let mut views = vec![("Welcome", View::Home), ("Projects", View::Projects)];
            if self.has_document() {
                let label = if self.session.document.kind
                    == scrupulous_studio_doc::DocumentKind::PitchDeck
                {
                    "Pitch Deck"
                } else {
                    "Storyboard"
                };
                views.insert(0, (label, View::Pages));
            }
            for (label, view) in views {
                if ui.selectable_label(self.view == view, label).clicked() {
                    self.view = view;
                    ui.close();
                }
            }
            ui.separator();
            if !self.uses_storyboard_appearance() && ui.button("Themes…").clicked() {
                self.themes_open = true;
                ui.close();
            }
            for mode in ThemeMode::ALL {
                if ui
                    .selectable_label(self.theme_mode == mode, mode.label())
                    .clicked()
                {
                    self.switch_to_default_theme(ui.ctx(), mode);
                    ui.close();
                }
            }
            return;
        }
        let opt = if cfg!(target_os = "macos") {
            "⌥"
        } else {
            "Alt+"
        };
        let r = ui.add(
            egui::Button::new("Writing View (Normal)")
                .shortcut_text(format!("{cmd}{opt}1"))
                .selected(self.view == View::Writing),
        );
        self.control_rects.insert("Writing View".into(), r.rect);
        self.control_rects.insert("View Normal".into(), r.rect);
        if r.clicked() {
            self.view = View::Writing;
            ui.close();
        }
        let r = ui.selectable_label(self.view == View::Pages, "Page View");
        self.control_rects.insert("View Pages".into(), r.rect);
        self.control_rects.insert("Page View".into(), r.rect);
        if r.clicked() {
            self.view = View::Pages;
            ui.close();
        }
        let r = ui.selectable_label(self.view == View::SubtitleEditor, "Subtitle Editor");
        self.control_rects
            .insert("View Subtitle Editor".into(), r.rect);
        if r.clicked() {
            self.view = View::SubtitleEditor;
            ui.close();
        }
        let is_novel = self.session.document.kind.is_novel();
        let is_academic = self.session.document.kind.is_academic_writing();
        let is_long_form = self.session.document.kind.is_long_form();
        let r = ui.add(
            egui::Button::new(if is_novel {
                "Chapter Outline"
            } else if is_academic {
                "Section Outline"
            } else {
                "Index Cards"
            })
            .shortcut_text(format!("{cmd}{opt}2"))
            .selected(self.view == View::Cards),
        );
        self.control_rects.insert(
            if is_novel {
                "View Chapter Outline".into()
            } else if is_academic {
                "View Section Outline".into()
            } else {
                "View Cards".into()
            },
            r.rect,
        );
        if r.clicked() {
            self.view = View::Cards;
            self.card_mode = if is_long_form {
                IndexCardMode::Summary
            } else {
                IndexCardMode::Script
            };
            ui.close();
        }
        if !is_long_form {
            let r = ui.selectable_label(
                self.view == View::Cards && self.card_mode == IndexCardMode::Summary,
                "Index Cards – Summary",
            );
            self.control_rects
                .insert("Index Cards Summary".into(), r.rect);
            if r.clicked() {
                self.view = View::Cards;
                self.card_mode = IndexCardMode::Summary;
                ui.close();
            }
        }
        ui.menu_button("Cards Across", |ui| {
            for columns in 1..=9 {
                let r = ui.selectable_label(self.cards_across == columns, columns.to_string());
                self.control_rects
                    .insert(format!("Cards Across {columns}"), r.rect);
                if r.clicked() {
                    self.cards_across = columns;
                    ui.close();
                }
            }
        });
        let r = ui.add(
            egui::Button::new("Beat Board")
                .shortcut_text(format!("{cmd}{opt}3"))
                .selected(self.view == View::Board),
        );
        self.control_rects.insert("View Board".into(), r.rect);
        if r.clicked() {
            self.view = View::Board;
            ui.close();
        }
        let r = ui.selectable_label(self.view == View::SceneMapping, "Scene Mapping");
        self.control_rects
            .insert("View Scene Mapping".into(), r.rect);
        if r.clicked() {
            self.run_menu_action(MenuAction::View(View::SceneMapping), ui.ctx());
            ui.close();
        }
        if self.view == View::SceneMapping && ui.button("Arrange in Script Order").clicked() {
            self.run_menu_action(MenuAction::ArrangeSceneMappings, ui.ctx());
            ui.close();
        }
        if matches!(self.view, View::Board | View::SceneMapping) {
            ui.checkbox(&mut self.board_snap, "Grid Snapping");
        }
        ui.separator();
        ui.checkbox(&mut self.show_outliner_toolbar, "Outliner Timeline");
        if self.ai_workstation_available && self.session.document.kind.is_screenplay() {
            let action = MenuAction::Toggle(MenuToggle::AiWorkstation);
            let state = self.menu_action_state(action, ui.ctx());
            if ui
                .add_enabled(
                    state.enabled,
                    egui::Button::selectable(state.checked, AI_WORKSTATION_NAME),
                )
                .clicked()
            {
                self.run_menu_action(action, ui.ctx());
                ui.close();
            }
        }
        if self.subtitle_transcription_available && self.view == View::SubtitleEditor {
            let action = MenuAction::Toggle(MenuToggle::SubtitleTranscription);
            let state = self.menu_action_state(action, ui.ctx());
            if ui
                .add_enabled(
                    state.enabled,
                    egui::Button::selectable(state.checked, "Local Subtitle Transcription"),
                )
                .clicked()
            {
                self.run_menu_action(action, ui.ctx());
                ui.close();
            }
        }
        let focus_action = MenuAction::Toggle(MenuToggle::FocusMode);
        let focus_state = self.menu_action_state(focus_action, ui.ctx());
        let focus_button = egui::Button::new("Focus Mode")
            .shortcut_text(format!("{cmd}{shift}F"))
            .selected(focus_state.checked);
        let focus_response = ui.add_enabled(focus_state.enabled, focus_button);
        self.control_rects
            .insert("Menu Focus Mode".into(), focus_response.rect);
        if focus_response.clicked() {
            self.run_menu_action(focus_action, ui.ctx());
            ui.close();
        }
        let r = ui.add(
            egui::Button::new("Writing Stats and Reports")
                .shortcut_text(format!("{cmd}{opt}4"))
                .selected(self.view == View::Reports),
        );
        self.control_rects.insert("View Reports".into(), r.rect);
        if r.clicked() {
            self.view = View::Reports;
            ui.close();
        }
        let r = ui.selectable_label(self.view == View::TitlePage, "Title Page");
        self.control_rects.insert("View TitlePage".into(), r.rect);
        if r.clicked() {
            if self.view != View::TitlePage {
                self.title_return_view = self.view;
            }
            self.view = View::TitlePage;
            ui.close();
        }
        ui.separator();
        ui.menu_button("Split View", |ui| {
            if ui
                .selectable_label(self.split_view == SplitView::None, "No Split")
                .clicked()
            {
                self.split_view = SplitView::None;
                ui.close();
            }
            if ui
                .selectable_label(self.split_view == SplitView::Vertical, "Split Vertically")
                .clicked()
            {
                self.split_view = SplitView::Vertical;
                ui.close();
            }
            if ui
                .selectable_label(
                    self.split_view == SplitView::Horizontal,
                    "Split Horizontally",
                )
                .clicked()
            {
                self.split_view = SplitView::Horizontal;
                ui.close();
            }
        });
        ui.separator();
        for (label, action) in [
            (
                "Typewriter Mode",
                MenuAction::Toggle(MenuToggle::Typewriter),
            ),
            ("Typewriter Settings…", MenuAction::TypewriterSettings),
            ("Soundscapes", MenuAction::Toggle(MenuToggle::Soundscapes)),
            ("Soundscapes Settings…", MenuAction::SoundscapesSettings),
            ("Customize Cursor…", MenuAction::CustomizeCursor),
        ] {
            let state = self.menu_action_state(action, ui.ctx());
            let mut button = egui::Button::new(label).selected(state.checked);
            let control = if action == MenuAction::Toggle(MenuToggle::Typewriter) {
                button = button.shortcut_text(format!("{cmd}{shift}T"));
                "Menu Typewriter Mode"
            } else {
                label
            };
            let r = ui.add_enabled(state.enabled, button);
            self.control_rects.insert(control.into(), r.rect);
            if r.clicked() {
                self.run_menu_action(action, ui.ctx());
                ui.close();
            }
        }
        ui.menu_button("Cursor Style", |ui| {
            for style in crate::CursorStyle::ALL {
                let action = MenuAction::SetCursorStyle(style);
                let state = self.menu_action_state(action, ui.ctx());
                let r = ui.add_enabled(
                    state.enabled,
                    egui::Button::new(style.label()).selected(state.checked),
                );
                self.control_rects
                    .insert(format!("Cursor Style {}", style.label()), r.rect);
                if r.clicked() {
                    self.run_menu_action(action, ui.ctx());
                    ui.close();
                }
            }
            ui.separator();
            let state = self.menu_action_state(MenuAction::CustomizeCursor, ui.ctx());
            let r = ui.add_enabled(
                state.enabled,
                egui::Button::new("Customize Cursor…").selected(state.checked),
            );
            if r.clicked() {
                self.run_menu_action(MenuAction::CustomizeCursor, ui.ctx());
                ui.close();
            }
        });
        ui.separator();
        let r_insp = ui.checkbox(&mut self.show_inspector, "Inspector");
        self.control_rects
            .insert("Toggle Inspector".into(), r_insp.rect);
        let r = ui.checkbox(&mut self.show_ruler, "Ruler");
        self.control_rects.insert("Toggle Ruler".into(), r.rect);
        ui.separator();
        self.invisibles_menu_item(ui);
        ui.separator();
        ui.menu_button("Theme and Appearance", |ui| {
            if !self.uses_storyboard_appearance() && ui.button("Themes…").clicked() {
                self.themes_open = true;
                ui.close();
            }
            ui.separator();
            if ui
                .selectable_label(self.theme_mode == ThemeMode::Light, "Light Mode")
                .clicked()
            {
                self.switch_to_default_theme(ui.ctx(), ThemeMode::Light);
                ui.close();
            }
            if ui
                .selectable_label(self.theme_mode == ThemeMode::Dark, "Dark Mode")
                .clicked()
            {
                self.switch_to_default_theme(ui.ctx(), ThemeMode::Dark);
                ui.close();
            }
            if ui
                .selectable_label(
                    self.theme_mode == ThemeMode::DarkWithLightPage,
                    "Dark with Light Page",
                )
                .clicked()
            {
                self.switch_to_default_theme(ui.ctx(), ThemeMode::DarkWithLightPage);
                ui.close();
            }
        });
    }

    fn menu_format(&mut self, ui: &mut egui::Ui, cmd: &str, _shift: &str, opt: &str) {
        if ui
            .add(egui::Button::new("Elements Settings…").shortcut_text(format!("{cmd}{opt}E")))
            .clicked()
        {
            self.open_elements_editor();
            ui.close();
        }
        if self.session.document.kind == scrupulous_studio_doc::DocumentKind::Novel
            && ui.button("Book Page Styles…").clicked()
        {
            self.show_inspector = true;
            self.inspector_tab = 3;
            ui.close();
        }
        if ui.button("SmartType Settings…").clicked() {
            self.open_smart_types_editor();
            ui.close();
        }
        ui.separator();
        if self.session.document.kind == scrupulous_studio_doc::DocumentKind::Screenplay {
            let dual_state = self.dual_dialogue_target();
            let is_dual = dual_state.is_some_and(|(_, d)| d);
            let dual_btn = egui::Button::new("Dual Dialogue")
                .selected(is_dual)
                .shortcut_text(format!("{cmd}D"));
            if ui.add_enabled(dual_state.is_some(), dual_btn).clicked() {
                self.toggle_dual_dialogue();
                ui.close();
            }
            ui.separator();
        }
        ui.menu_button("Font Style", |ui| {
            if ui
                .add(egui::Button::new("Bold").shortcut_text(format!("{cmd}B")))
                .clicked()
            {
                self.menu_format_action(ui.ctx(), FormatAction::Bold);
                ui.close();
            }
            if ui
                .add(egui::Button::new("Italic").shortcut_text(format!("{cmd}I")))
                .clicked()
            {
                self.menu_format_action(ui.ctx(), FormatAction::Italic);
                ui.close();
            }
            if ui
                .add(egui::Button::new("Underline").shortcut_text(format!("{cmd}U")))
                .clicked()
            {
                self.menu_format_action(ui.ctx(), FormatAction::Underline);
                ui.close();
            }
            if ui.button("Strikethrough").clicked() {
                self.menu_format_action(ui.ctx(), FormatAction::Strikethrough);
                ui.close();
            }
            if ui.button("Change Case").clicked() {
                self.menu_format_action(ui.ctx(), FormatAction::ChangeCase);
                ui.close();
            }
        });
        ui.separator();
        ui.menu_button("Change Element to", |ui| {
            let defs: Vec<_> = self
                .session
                .document
                .element_definitions
                .iter()
                .map(|d| (d.name.clone(), d.shortcut))
                .collect();
            for (name, shortcut) in defs {
                let shortcut_str = shortcut.map(|s| format!("{cmd}{s}"));
                let mut btn = egui::Button::new(&name);
                if let Some(ref sc) = shortcut_str {
                    btn = btn.shortcut_text(sc);
                }
                if ui.add(btn).clicked() {
                    self.set_selected_element_name(&name);
                    ui.close();
                }
            }
        });
    }

    fn menu_insert(&mut self, ui: &mut egui::Ui, _cmd: &str, _shift: &str) {
        if self.view == View::Board {
            let r = ui.button("New Beat");
            self.control_rects.insert("New Beat".into(), r.rect);
            if r.clicked() {
                self.new_beat = true;
                ui.close();
            }
            ui.separator();
        }
        if self.view == View::Cards {
            let label = if self.session.document.kind.is_novel() {
                "New Chapter"
            } else if self.session.document.kind.is_academic_writing() {
                "New Section"
            } else {
                "New Scene"
            };
            let r = ui.button(label);
            self.control_rects.insert(label.into(), r.rect);
            if r.clicked() {
                self.insert_card_scene();
                ui.close();
            }
            ui.separator();
        }
        if self.session.document.kind.is_screenplay() {
            let add = MenuAction::AddAlternateDialogue;
            let add_state = self.menu_action_state(add, ui.ctx());
            let shortcut = if cfg!(target_os = "macos") {
                "⇧⌘."
            } else {
                "Ctrl+Alt+L"
            };
            let response = ui.add_enabled(
                add_state.enabled,
                egui::Button::new("Add Alt").shortcut_text(shortcut),
            );
            self.control_rects.insert("Add Alt".into(), response.rect);
            if response.clicked() {
                self.run_menu_action(add, ui.ctx());
                ui.close();
            }
            let remove = MenuAction::RemoveAlternateDialogue;
            let remove_state = self.menu_action_state(remove, ui.ctx());
            let response = ui.add_enabled(remove_state.enabled, egui::Button::new("Remove Alt"));
            self.control_rects
                .insert("Remove Alt".into(), response.rect);
            if response.clicked() {
                self.run_menu_action(remove, ui.ctx());
                ui.close();
            }
            ui.separator();
        }
        let insert_elements: Vec<&str> = if self.session.document.kind.is_novel() {
            vec![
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
            ]
        } else if self.session.document.kind.is_academic_writing() {
            if ui.button("MLA In-text Citation").clicked() {
                self.insert_mla_in_text_citation(ui.ctx());
                ui.close();
            }
            if ui.button("New Notes Page").clicked() {
                self.insert_mla_notes_page();
                ui.close();
            }
            if ui.button("New Works Cited Page").clicked() {
                let after = self
                    .session
                    .document
                    .paragraphs
                    .last()
                    .map(|paragraph| paragraph.id);
                self.insert_element_after("Works Cited Heading", after);
                ui.close();
            }
            ui.separator();
            vec![
                "MLA Name",
                "MLA Instructor",
                "MLA Course",
                "MLA Date",
                "Paper Title",
                "First Paragraph",
                "Body Text",
                "Section Heading",
                "Block Quote",
                "Notes Entry",
                "Works Cited Entry",
            ]
        } else {
            vec![
                "Scene Heading",
                "Action",
                "Character",
                "Parenthetical",
                "Dialogue",
                "Transition",
                "Shot",
                "Cast List",
                "New Act",
            ]
        };
        for name in insert_elements {
            if ui.button(format!("New {name}")).clicked() {
                self.insert_element_after_selection(name);
                ui.close();
            }
        }
        ui.separator();
        let enter_shortcut = if cfg!(target_os = "macos") {
            "⌘Enter"
        } else {
            "Ctrl+Enter"
        };
        if ui
            .add(egui::Button::new("Page Break").shortcut_text(enter_shortcut))
            .clicked()
        {
            self.insert_page_break_after_selection();
            ui.close();
        }
        if ui.button("Title Page").clicked() {
            if self.view != View::TitlePage {
                self.title_return_view = self.view;
            }
            self.view = View::TitlePage;
            ui.close();
        }
    }

    fn menu_document(&mut self, ui: &mut egui::Ui, _cmd: &str) {
        if ui.button("Writer’s Preferences…").clicked() {
            self.open_writer_preferences();
            ui.close();
        }
        if ui.button("Header and Footer…").clicked() {
            self.open_header_footer();
            ui.close();
        }
        ui.separator();
        if ui.button("Edit Title Page…").clicked() {
            if self.view != View::TitlePage {
                self.title_return_view = self.view;
            }
            self.view = View::TitlePage;
            ui.close();
        }
        let mut include = self.session.document.include_title_page;
        if ui
            .checkbox(&mut include, "Include Title Page in Exports")
            .changed()
        {
            self.command(Command::SetTitle {
                title: self.session.document.title_page.clone(),
                include,
            });
        }
    }

    fn menu_tools(&mut self, ui: &mut egui::Ui) {
        let action = MenuAction::TableRead;
        let enabled = self.menu_action_state(action, ui.ctx()).enabled;
        let r = ui.add_enabled(enabled, egui::Button::new("Table Read…"));
        self.control_rects.insert("Table Read".into(), r.rect);
        if r.clicked() {
            self.run_menu_action(action, ui.ctx());
            ui.close();
        }
        ui.separator();
        let action = MenuAction::MoreContinues;
        let enabled = self.menu_action_state(action, ui.ctx()).enabled;
        let r = ui.add_enabled(enabled, egui::Button::new("Mores and Continues…"));
        self.control_rects
            .insert("Mores and Continues".into(), r.rect);
        if r.clicked() {
            self.run_menu_action(action, ui.ctx());
            ui.close();
        }
        ui.separator();
        let action = MenuAction::GenderAnalysis;
        let enabled = self.menu_action_state(action, ui.ctx()).enabled;
        let r = ui.add_enabled(enabled, egui::Button::new("Gender Analysis…"));
        self.control_rects.insert("Gender Analysis".into(), r.rect);
        if r.clicked() {
            self.run_menu_action(action, ui.ctx());
            ui.close();
        }
        let action = MenuAction::RenameCharacter;
        let enabled = self.menu_action_state(action, ui.ctx()).enabled;
        let r = ui.add_enabled(enabled, egui::Button::new("Rename Character…"));
        self.control_rects.insert("Rename Character".into(), r.rect);
        if r.clicked() {
            self.run_menu_action(action, ui.ctx());
            ui.close();
        }
        let action = MenuAction::AppearanceMap;
        let enabled = self.menu_action_state(action, ui.ctx()).enabled;
        let r = ui.add_enabled(enabled, egui::Button::new("Map Appearances by Scene…"));
        self.control_rects
            .insert("Map Appearances by Scene".into(), r.rect);
        if r.clicked() {
            self.run_menu_action(action, ui.ctx());
            ui.close();
        }
        let action = MenuAction::NamesDatabase;
        let enabled = self.menu_action_state(action, ui.ctx()).enabled;
        let r = ui.add_enabled(enabled, egui::Button::new("Names Database…"));
        self.control_rects.insert("Names Database".into(), r.rect);
        if r.clicked() {
            self.run_menu_action(action, ui.ctx());
            ui.close();
        }
        let action = MenuAction::DictionaryThesaurus;
        let enabled = self.menu_action_state(action, ui.ctx()).enabled;
        let shortcut = if cfg!(target_os = "macos") {
            "⇧⌘D"
        } else {
            "Ctrl+Shift+D"
        };
        let r = ui.add_enabled(
            enabled,
            egui::Button::new("Dictionary and Thesaurus…").shortcut_text(shortcut),
        );
        self.control_rects
            .insert("Dictionary and Thesaurus".into(), r.rect);
        if r.clicked() {
            self.run_menu_action(action, ui.ctx());
            ui.close();
        }
        ui.separator();
        if ui
            .add(egui::Button::new("Spelling and Grammar Check").shortcut_text("F7"))
            .clicked()
        {
            self.next_proofing_issue();
            ui.close();
        }
        ui.separator();
        ui.checkbox(&mut self.check_spelling, "Check Spelling");
        ui.checkbox(&mut self.check_grammar, "Check Grammar");
        ui.separator();
        ui.checkbox(
            &mut self.proof_options.ignore_uppercase,
            "Ignore words in UPPERCASE",
        );
        ui.checkbox(
            &mut self.proof_options.ignore_numbers,
            "Ignore words with numbers",
        );
        ui.separator();
        ui.label(format!(
            "User Dictionary: {} words",
            scrupulous_suggest::user_dictionary().len()
        ));
        ui.label(format!(
            "This Document’s Dictionary: {} words",
            self.writer_preferences.personal_dictionary.len()
        ));
        ui.label(format!(
            "Ignored Words in This Document: {}",
            self.writer_preferences.ignored_words.len()
        ));
        ui.separator();
        if ui.button("Writing Sprint Timer…").clicked() {
            self.sprint_open = true;
            ui.close();
        }
    }

    fn menu_production(&mut self, ui: &mut egui::Ui) {
        use ProductionAction as P;
        for (label, action) in [
            ("Scene Numbers…", P::SceneNumbers),
            ("Edit Scene Number…", P::EditSceneNumber),
            ("Lock Scene Numbers", P::LockScenes),
            ("Unlock Scene Numbers", P::UnlockScenes),
            ("Omit / Restore Scene", P::OmitScene),
        ] {
            let ctx = ui.ctx().clone();
            let state = self.menu_action_state(MenuAction::Production(action), &ctx);
            if ui
                .add_enabled(
                    state.enabled,
                    egui::Button::new(label).selected(state.checked),
                )
                .clicked()
            {
                self.run_menu_action(MenuAction::Production(action), &ctx);
                ui.close();
            }
        }
        ui.separator();
        for (label, action) in [
            ("Revisions…", P::Revisions),
            ("Revision Mode", P::RevisionMode),
            ("Mark Revised", P::Mark),
            ("Clear Revised", P::Clear),
            ("Clear All Revisions", P::ClearAll),
            ("Go to Next Revision", P::Next),
            ("Go to Previous Revision", P::Previous),
        ] {
            let ctx = ui.ctx().clone();
            let state = self.menu_action_state(MenuAction::Production(action), &ctx);
            if ui
                .add_enabled(
                    state.enabled,
                    egui::Button::new(label).selected(state.checked),
                )
                .clicked()
            {
                self.run_menu_action(MenuAction::Production(action), &ctx);
                ui.close();
            }
        }
        ui.separator();
        for (label, action) in [
            ("Lock Pages", P::LockPages),
            ("Lock A Pages", P::LockInsertedPages),
            ("Unlock A Pages", P::UnlockInsertedPages),
            ("Unlock All Pages", P::UnlockAllPages),
        ] {
            let ctx = ui.ctx().clone();
            let state = self.menu_action_state(MenuAction::Production(action), &ctx);
            if ui
                .add_enabled(state.enabled, egui::Button::new(label))
                .clicked()
            {
                self.run_menu_action(MenuAction::Production(action), &ctx);
                ui.close();
            }
        }
        ui.menu_button("Locking Tools", |ui| {
            for (label, action) in [
                ("Relock Pages…", P::RelockPages),
                ("Adjust Locked Page…", P::AdjustLockedPage),
                ("Edit Locked Page Number…", P::EditLockedPageNumber),
                ("Lock New Page…", P::LockNewPage),
                ("Unlock Page", P::UnlockPage),
            ] {
                let ctx = ui.ctx().clone();
                let state = self.menu_action_state(MenuAction::Production(action), &ctx);
                if ui
                    .add_enabled(state.enabled, egui::Button::new(label))
                    .clicked()
                {
                    self.run_menu_action(MenuAction::Production(action), &ctx);
                    ui.close();
                }
            }
        });
        ui.separator();
        if ui.button("Shooting Schedule").clicked() {
            self.view = View::Schedule;
            ui.close();
        }
        if ui.button("Breakdown Reports").clicked() {
            self.view = View::Reports;
            ui.close();
        }
    }

    fn menu_help(&mut self, ui: &mut egui::Ui) {
        if ui.button("About Scrupulous").clicked() {
            self.about_dialog = true;
            ui.close();
        }
    }

    fn document_menu(&mut self, ui: &mut egui::Ui) {
        if !self.has_document() {
            ui.menu_button("File", |ui| self.menu_file(ui, "⌘", "⇧"));
            ui.menu_button("View", |ui| self.menu_view(ui, "⌘", "⇧"));
            ui.menu_button("Help", |ui| self.menu_help(ui));
            return;
        }
        let cmd = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl+"
        };
        let shift = if cfg!(target_os = "macos") {
            "⇧"
        } else {
            "Shift+"
        };
        let opt = if cfg!(target_os = "macos") {
            "⌥"
        } else {
            "Alt+"
        };

        ui.menu_button("File", |ui| self.menu_file(ui, cmd, shift));
        ui.menu_button("Edit", |ui| self.menu_edit(ui, cmd, shift, opt));
        ui.menu_button("View", |ui| self.menu_view(ui, cmd, shift));
        if self.session.document.kind.is_visual_workspace() {
            ui.menu_button("Help", |ui| self.menu_help(ui));
            return;
        }
        ui.menu_button("Format", |ui| self.menu_format(ui, cmd, shift, opt));
        ui.menu_button("Insert", |ui| self.menu_insert(ui, cmd, shift));
        ui.menu_button("Document", |ui| self.menu_document(ui, cmd));
        ui.menu_button("Tools", |ui| self.menu_tools(ui));
        ui.menu_button("Production", |ui| self.menu_production(ui));
        ui.menu_button("Help", |ui| self.menu_help(ui));
    }
    pub(crate) fn appearance_status_button(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let palette = self.palette();
        let mode = palette.chrome_mode(self.theme_mode);
        let next = if mode == self.theme_mode {
            mode.next()
        } else if mode.is_dark() {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        let label = format!(
            "Appearance: {}\nSwitch to default {}",
            mode.label(),
            next.label()
        );
        let response = ui
            .interact(
                rect,
                egui::Id::unique(("fd13-control", "Dark Mode")),
                Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        let button = rect.shrink(2.0);
        if response.is_pointer_button_down_on() || response.hovered() || response.has_focus() {
            let opacity = if response.is_pointer_button_down_on() {
                0.14
            } else {
                0.08
            };
            ui.painter()
                .rect_filled(button, 4.0, palette.ink.gamma_multiply(opacity));
        }
        if response.has_focus() {
            ui.painter().rect_stroke(
                button,
                4.0,
                Stroke::new(1.0, palette.accent),
                egui::StrokeKind::Inside,
            );
        }
        let icon = match mode {
            ThemeMode::Light => Icon::Sun,
            ThemeMode::Dark => Icon::Moon,
            ThemeMode::DarkWithLightPage => Icon::AppearanceMixed,
        };
        icons::draw(
            ui.painter(),
            Rect::from_center_size(rect.center(), Vec2::splat(18.0)),
            icon,
            self.toolbar_icon_tint(palette, true),
            palette.chrome,
        );
        self.control_rects.insert("Dark Mode".into(), rect);
        if response.clicked() {
            self.switch_to_default_theme(ui.ctx(), next);
        }
        response.on_hover_text(label);
    }

    pub(crate) fn status_bar(&mut self, ui: &mut egui::Ui) {
        if !self.has_document() {
            let palette = self.palette();
            let (r, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
            if let Some(timing) = self.sprint_timing(ui.input(|i| i.time)) {
                let available =
                    Rect::from_min_max(r.min + vec2(132.0, 0.0), r.max - vec2(218.0, 0.0));
                self.paint_sprint_status(ui, available, palette, timing);
            }
            ui.painter().text(
                r.left_center() + Vec2::new(16.0, 0.0),
                Align2::LEFT_CENTER,
                "No document open",
                FontId::proportional(10.0),
                palette.muted,
            );
            let rect = Rect::from_min_size(
                Pos2::new(r.right() - 30.0, r.top() + 1.0),
                Vec2::new(24.0, 22.0),
            );
            self.appearance_status_button(ui, rect);
            self.theme_picker_button(
                ui,
                Rect::from_min_size(
                    Pos2::new(r.right() - 218.0, r.top() + 1.0),
                    Vec2::new(180.0, 22.0),
                ),
            );
            return;
        }
        if self.view == View::TitlePage {
            self.title_status_bar(ui);
            return;
        }
        let palette = self.palette();
        let (r, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 24.0), Sense::hover());
        let sprint = self.sprint_timing(ui.input(|i| i.time));
        let sprint_width = sprint.map_or(0.0, |timing| {
            let available = Rect::from_min_max(r.min + vec2(262.0, 0.0), r.max - vec2(500.0, 0.0));
            self.paint_sprint_status(ui, available, palette, timing)
        });
        ui.painter().line_segment(
            [Pos2::new(r.left(), r.top()), Pos2::new(r.right(), r.top())],
            Stroke::new(1.0, palette.line),
        );
        let page = self
            .session
            .layout
            .page_for(self.session.selected)
            .unwrap_or(1);
        let page_count = self.session.layout.pages.len().max(1);
        let page_rect = Rect::from_min_size(r.min + Vec2::new(16.0, 0.0), Vec2::new(66.0, 24.0));
        let page_response = ui.interact(
            page_rect,
            egui::Id::unique("document-page-count"),
            Sense::click(),
        );
        self.control_rects
            .insert("Document Page Count".into(), page_rect);
        ui.painter().text(
            r.min + Vec2::new(28.0, 12.0),
            Align2::LEFT_CENTER,
            format!("{page} of {page_count}"),
            FontId::proportional(9.5),
            if page_response.hovered() {
                palette.accent
            } else {
                palette.muted
            },
        );
        page_response.clone().on_hover_text(format!(
            "Page {page} of {page_count} · Click to open Document Stats"
        ));
        egui::Popup::menu(&page_response).show(|ui| {
            let stats_rows = {
                let document = &self.session.document;
                let printable = document
                    .paragraphs
                    .iter()
                    .filter(|paragraph| paragraph.kind.is_printed())
                    .collect::<Vec<_>>();
                let format_count = crate::inspector::format_count;
                let characters_with_spaces = printable
                    .iter()
                    .map(|paragraph| paragraph.text.chars().count())
                    .sum::<usize>();
                let characters_without_spaces = printable
                    .iter()
                    .map(|paragraph| {
                        paragraph
                            .text
                            .chars()
                            .filter(|character| !character.is_whitespace())
                            .count()
                    })
                    .sum::<usize>();
                let lines = printable
                    .iter()
                    .map(|paragraph| paragraph.text.split('\n').count())
                    .sum::<usize>();
                let mut rows = vec![
                    ("Pages".to_owned(), format_count(page_count)),
                    ("Words".to_owned(), format_count(document.word_count())),
                    (
                        "Characters (no spaces)".to_owned(),
                        format_count(characters_without_spaces),
                    ),
                    (
                        "Characters (with spaces)".to_owned(),
                        format_count(characters_with_spaces),
                    ),
                    ("Paragraphs".to_owned(), format_count(printable.len())),
                    ("Lines".to_owned(), format_count(lines)),
                ];
                match document.kind {
                    scrupulous_studio_doc::DocumentKind::Screenplay => {
                        let scenes = document.scenes();
                        let characters = document.characters();
                        let character_count = characters
                            .keys()
                            .filter(|name| !name.trim().is_empty())
                            .count();
                        let dialogue_cues = characters
                            .iter()
                            .filter(|(name, _)| !name.trim().is_empty())
                            .map(|(_, stats)| stats.cues)
                            .sum::<usize>();
                        let dialogue_words = printable
                            .iter()
                            .filter(|paragraph| paragraph.kind == Element::Dialogue)
                            .map(|paragraph| paragraph.text.split_whitespace().count())
                            .sum::<usize>();
                        rows.extend([
                            ("Scenes".to_owned(), format_count(scenes.len())),
                            ("Characters".to_owned(), format_count(character_count)),
                            ("Dialogue Cues".to_owned(), format_count(dialogue_cues)),
                            ("Dialogue Words".to_owned(), format_count(dialogue_words)),
                        ]);
                    }
                    scrupulous_studio_doc::DocumentKind::Novel => {
                        let index_cards = document.index_cards();
                        let chapters = index_cards
                            .iter()
                            .filter(|scene| {
                                !document
                                    .paragraphs
                                    .get(scene.start)
                                    .is_some_and(|paragraph| {
                                        document.element_name(paragraph) == "Part Heading"
                                    })
                            })
                            .enumerate()
                            .map(|(index, scene)| (index + 1, scene.word_count))
                            .collect::<Vec<_>>();
                        let part_count = index_cards.len().saturating_sub(chapters.len());
                        let chapter_summary = |chapter: Option<&(usize, usize)>| {
                            chapter.map_or_else(
                                || "—".to_owned(),
                                |(number, words)| {
                                    format!("Chapter {number} · {} words", format_count(*words))
                                },
                            )
                        };
                        let longest = chapters.iter().max_by_key(|chapter| chapter.1);
                        let shortest = chapters.iter().min_by_key(|chapter| chapter.1);
                        rows.extend([
                            ("Chapters".to_owned(), format_count(chapters.len())),
                            ("Parts".to_owned(), format_count(part_count)),
                            ("Longest Chapter".to_owned(), chapter_summary(longest)),
                            ("Shortest Chapter".to_owned(), chapter_summary(shortest)),
                        ]);
                    }
                    scrupulous_studio_doc::DocumentKind::AcademicWriting => {
                        let sections = document.scenes();
                        rows.push(("Sections".to_owned(), format_count(sections.len())));
                    }
                    scrupulous_studio_doc::DocumentKind::FreeForm
                    | scrupulous_studio_doc::DocumentKind::Storyboard
                    | scrupulous_studio_doc::DocumentKind::PitchDeck => {}
                }
                rows
            };

            ui.set_min_width(300.0);
            ui.label(RichText::new("Document Stats").strong());
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(360.0)
                .show(ui, |ui| {
                    egui::Grid::new("document-stats-popover-grid")
                        .spacing(Vec2::new(14.0, 4.0))
                        .show(ui, |ui| {
                            for (label, value) in &stats_rows {
                                ui.label(RichText::new(label).color(palette.muted));
                                ui.label(RichText::new(value).strong().color(palette.ink));
                                ui.end_row();
                            }
                        });
                });
            self.control_rects
                .insert("Document Stats Popover".into(), ui.min_rect());
        });
        let novel = self.session.document.kind == scrupulous_studio_doc::DocumentKind::Novel;
        let novel_scenes = self.inspector_data().chapters;
        let novel_part_flags = novel_scenes
            .iter()
            .map(|scene| {
                self.session
                    .document
                    .paragraphs
                    .get(scene.start)
                    .is_some_and(|paragraph| {
                        self.session.document.element_name(paragraph) == "Part Heading"
                    })
            })
            .collect::<Vec<_>>();
        let selected_index = self.session.document.index(self.session.selected);
        let current_novel_index = novel_scenes.iter().position(|scene| {
            selected_index.is_some_and(|index| index >= scene.start && index < scene.end)
        });
        let current_chapter_number = current_novel_index
            .filter(|index| !novel_part_flags[*index])
            .map(|index| {
                novel_part_flags[..=index]
                    .iter()
                    .filter(|is_part| !**is_part)
                    .count()
            });
        let current_part_number = current_novel_index
            .filter(|index| novel_part_flags[*index])
            .map(|index| {
                novel_part_flags[..=index]
                    .iter()
                    .filter(|is_part| **is_part)
                    .count()
            });
        let current_chapter = current_novel_index
            .filter(|index| !novel_part_flags[*index])
            .and_then(|index| novel_scenes.get(index).cloned());
        let current_scene = if novel {
            None
        } else {
            self.inspector_data()
                .scenes
                .iter()
                .find(|scene| {
                    selected_index.is_some_and(|index| index >= scene.start && index < scene.end)
                })
                .cloned()
                .filter(|scene| !scene.heading.trim().is_empty())
        };
        let scene = if novel {
            current_chapter_number.map_or_else(
                || {
                    current_part_number
                        .map_or_else(|| "No Chapter".into(), |part| format!("Part {part}"))
                },
                |chapter| format!("Chapter {chapter}"),
            )
        } else {
            current_scene
                .as_ref()
                .map_or("No Scene".into(), |scene| format!("Scene {}", scene.number))
        };
        let scene_rect = Rect::from_min_size(r.min + Vec2::new(82.0, 0.0), Vec2::new(124.0, 24.0));
        let scene_response = ui.interact(
            scene_rect,
            egui::Id::unique("document-scene-status"),
            if current_scene.is_some() || current_chapter.is_some() {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let scene_status_control = if current_chapter.is_some() {
            "Chapter Stats Trigger"
        } else if current_scene.is_some() {
            "Scene Stats Trigger"
        } else {
            "Scene Status Label"
        };
        self.control_rects
            .insert(scene_status_control.into(), scene_rect);
        ui.painter().text(
            r.min + Vec2::new(86.0, 12.0),
            Align2::LEFT_CENTER,
            scene,
            FontId::proportional(9.5),
            if scene_response.hovered() && (current_scene.is_some() || current_chapter.is_some()) {
                palette.accent
            } else {
                palette.muted
            },
        );
        if let Some(scene) = current_scene.as_ref() {
            scene_response.clone().on_hover_text(format!(
                "Scene {} · Click to open Scene Stats",
                scene.number
            ));
            egui::Popup::menu(&scene_response).show(|ui| {
                let stats_rows = {
                    let document = &self.session.document;
                    let paragraphs = document
                        .paragraphs
                        .get(scene.start..scene.end)
                        .unwrap_or(&[]);
                    let printable = paragraphs
                        .iter()
                        .filter(|paragraph| paragraph.kind.is_printed())
                        .collect::<Vec<_>>();
                    let characters = paragraphs
                        .iter()
                        .filter(|paragraph| paragraph.kind == Element::Character)
                        .map(|paragraph| scrupulous_studio_doc::character_name(&paragraph.text))
                        .filter(|name| !name.is_empty())
                        .collect::<std::collections::BTreeSet<_>>();
                    let dialogue_cues = paragraphs
                        .iter()
                        .filter(|paragraph| {
                            paragraph.kind == Element::Character
                                && !scrupulous_studio_doc::character_name(&paragraph.text)
                                    .is_empty()
                        })
                        .count();
                    let word_count = printable
                        .iter()
                        .map(|paragraph| paragraph.text.split_whitespace().count())
                        .sum::<usize>();
                    let dialogue_words = printable
                        .iter()
                        .filter(|paragraph| paragraph.kind == Element::Dialogue)
                        .map(|paragraph| paragraph.text.split_whitespace().count())
                        .sum::<usize>();
                    let action_words = printable
                        .iter()
                        .filter(|paragraph| paragraph.kind == Element::Action)
                        .map(|paragraph| paragraph.text.split_whitespace().count())
                        .sum::<usize>();
                    let first_page = self.session.layout.page_for(scene.id);
                    let last_page = printable
                        .last()
                        .and_then(|paragraph| self.session.layout.page_for(paragraph.id))
                        .or(first_page);
                    let page_range = match (first_page, last_page) {
                        (Some(first), Some(last)) if first != last => format!("{first}–{last}"),
                        (Some(page), _) => page.to_string(),
                        _ => "—".to_owned(),
                    };
                    let format_count = crate::inspector::format_count;
                    vec![
                        ("Pages".to_owned(), page_range),
                        ("Words".to_owned(), format_count(word_count)),
                        ("Characters".to_owned(), format_count(characters.len())),
                        ("Dialogue Cues".to_owned(), format_count(dialogue_cues)),
                        ("Dialogue Words".to_owned(), format_count(dialogue_words)),
                        ("Action Words".to_owned(), format_count(action_words)),
                        ("Paragraphs".to_owned(), format_count(printable.len())),
                    ]
                };

                ui.set_min_width(300.0);
                ui.label(RichText::new("Scene Stats").strong());
                ui.label(
                    RichText::new(format!("Scene {} · {}", scene.number, scene.heading))
                        .small()
                        .color(palette.muted),
                );
                ui.separator();
                egui::Grid::new("scene-stats-popover-grid")
                    .spacing(Vec2::new(14.0, 4.0))
                    .show(ui, |ui| {
                        for (label, value) in &stats_rows {
                            ui.label(RichText::new(label).color(palette.muted));
                            ui.label(RichText::new(value).strong().color(palette.ink));
                            ui.end_row();
                        }
                    });
                self.control_rects
                    .insert("Scene Stats Popover".into(), ui.min_rect());
            });
        }
        if let (Some(chapter), Some(chapter_number)) =
            (current_chapter.as_ref(), current_chapter_number)
        {
            scene_response.clone().on_hover_text(format!(
                "Chapter {chapter_number} · Click to open Chapter Stats"
            ));
            egui::Popup::menu(&scene_response).show(|ui| {
                let stats_rows = {
                    let document = &self.session.document;
                    let paragraphs = document
                        .paragraphs
                        .get(chapter.start..chapter.end)
                        .unwrap_or(&[]);
                    let printable = paragraphs
                        .iter()
                        .filter(|paragraph| paragraph.kind.is_printed())
                        .collect::<Vec<_>>();
                    let characters_with_spaces = printable
                        .iter()
                        .map(|paragraph| paragraph.text.chars().count())
                        .sum::<usize>();
                    let characters_without_spaces = printable
                        .iter()
                        .map(|paragraph| {
                            paragraph
                                .text
                                .chars()
                                .filter(|character| !character.is_whitespace())
                                .count()
                        })
                        .sum::<usize>();
                    let lines = printable
                        .iter()
                        .map(|paragraph| paragraph.text.split('\n').count())
                        .sum::<usize>();
                    let word_count = printable
                        .iter()
                        .map(|paragraph| paragraph.text.split_whitespace().count())
                        .sum::<usize>();
                    let first_page = self.session.layout.page_for(chapter.id);
                    let last_page = printable
                        .last()
                        .and_then(|paragraph| self.session.layout.page_for(paragraph.id))
                        .or(first_page);
                    let page_range = match (first_page, last_page) {
                        (Some(first), Some(last)) if first != last => format!("{first}–{last}"),
                        (Some(page), _) => page.to_string(),
                        _ => "—".to_owned(),
                    };
                    let format_count = crate::inspector::format_count;
                    vec![
                        ("Pages".to_owned(), page_range),
                        ("Words".to_owned(), format_count(word_count)),
                        (
                            "Characters (no spaces)".to_owned(),
                            format_count(characters_without_spaces),
                        ),
                        (
                            "Characters (with spaces)".to_owned(),
                            format_count(characters_with_spaces),
                        ),
                        ("Paragraphs".to_owned(), format_count(printable.len())),
                        ("Lines".to_owned(), format_count(lines)),
                    ]
                };

                ui.set_min_width(300.0);
                ui.label(RichText::new("Chapter Stats").strong());
                ui.label(
                    RichText::new(format!("Chapter {chapter_number} · {}", chapter.heading))
                        .small()
                        .color(palette.muted),
                );
                ui.separator();
                egui::Grid::new("chapter-stats-popover-grid")
                    .spacing(Vec2::new(14.0, 4.0))
                    .show(ui, |ui| {
                        for (label, value) in &stats_rows {
                            ui.label(RichText::new(label).color(palette.muted));
                            ui.label(RichText::new(value).strong().color(palette.ink));
                            ui.end_row();
                        }
                    });
                self.control_rects
                    .insert("Chapter Stats Popover".into(), ui.min_rect());
            });
        }
        let kind = self
            .session
            .document
            .paragraph(self.session.selected)
            .map_or(Element::Action, |p| p.kind);
        let cmd_key = if cfg!(target_os = "macos") {
            "⌘"
        } else {
            "Ctrl"
        };
        let mut key_hint: Option<(String, String, String)> = None;
        let hint = if self.focus_mode_active() {
            "Focus Mode · Esc to leave".into()
        } else if self.typewriter_active() {
            if self
                .typewriter_audio_status
                .as_ref()
                .is_some_and(|s| s.starts_with("Sounds unavailable"))
            {
                "Typewriter Mode · Sound unavailable · Settings".into()
            } else {
                "Typewriter Mode · Esc to leave · Settings".into()
            }
        } else if self.view == View::SceneMapping {
            "Map each scene".into()
        } else if self.view == View::Board {
            "Double-click to create a beat · Drag a title to move · Right-click for colors".into()
        } else if self.view == View::Cards && novel {
            "Write chapter notes on the cards · Drag to reorder · Double-click to open".into()
        } else if self.view == View::Cards {
            "Double-click a card to go to script · Right-click for card options".into()
        } else {
            let selected = self.session.document.paragraph(self.session.selected);
            let after_tab = selected.map_or_else(
                || kind.after_tab().label().into(),
                |paragraph| {
                    if self.session.document.kind.is_screenplay() {
                        crate::writing::screenplay_tab_hint(&self.session.document, paragraph)
                    } else {
                        paragraph.kind.after_tab().label().into()
                    }
                },
            );
            let after_enter = selected.map_or_else(
                || kind.after_enter().label().into(),
                |paragraph| {
                    self.session
                        .document
                        .element_format_ref(paragraph)
                        .next_element
                        .clone()
                },
            );
            key_hint = Some((after_tab, after_enter, cmd_key.into()));
            String::new()
        };
        let cmd_held = ui.input(|i| i.modifiers.command);
        let hint_left = r.min + vec2(210.0, 0.0);
        let hint_right = (r.right() - 560.0 - sprint_width).max(hint_left.x);
        let hint_rect = Rect::from_min_max(hint_left, pos2(hint_right, r.bottom()));
        let center = hint_rect.center();
        if self.typewriter_active() {
            let r = ui.interact(
                hint_rect,
                egui::Id::unique("typewriter-status"),
                Sense::click(),
            );
            self.control_rects
                .insert("Typewriter Status".into(), r.rect);
            if r.clicked() {
                self.typewriter_settings_open = true;
            }
            r.on_hover_text("Open Typewriter settings");
        }
        let text = if self.error.is_some() {
            self.error.as_deref().unwrap_or("")
        } else if cmd_held {
            "1 Scene Heading  2 Action  3 Character  4 Parenthetical  5 Dialogue  6 Transition  7 Shot  8 Cast List  9 New Act"
        } else {
            &hint
        };
        let painter = ui
            .painter()
            .with_clip_rect(hint_rect.intersect(ui.clip_rect()));
        if let Some((after_tab, after_enter, command_key)) = key_hint
            .as_ref()
            .filter(|_| self.error.is_none() && !cmd_held)
        {
            paint_status_key_hint(
                &painter,
                center,
                after_tab,
                after_enter,
                command_key,
                palette,
                if sprint_width > 0.0 {
                    hint_rect.width()
                } else {
                    f32::INFINITY
                },
            );
        } else {
            painter.text(
                center,
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(9.5),
                if self.error.is_some() {
                    Color32::from_rgb(191, 77, 66)
                } else {
                    palette.muted
                },
            );
        }
        let info = Rect::from_min_size(r.min, Vec2::new(210.0, 24.0));
        let word_count = self.inspector_data().word_count;
        let words_text = if self.session.document.kind.is_novel() {
            let rounded = scrupulous_studio_doc::round_manuscript_words(word_count);
            format!("{word_count} words ({rounded})")
        } else {
            format!("{word_count} words")
        };
        ui.interact(info, egui::Id::unique("document-status"), Sense::hover())
            .on_hover_text(format!("{}\n{}", words_text, self.status));
        for (index, label, icon, active) in [
            (0, "Focus Mode", Icon::Eye, self.focus_mode_active()),
            (
                1,
                "Soundscapes",
                Icon::Soundscapes,
                self.soundscapes.enabled || self.soundscapes_open,
            ),
            (2, "Sprint Timer", Icon::Timer, sprint.is_some()),
            (3, "Typewriter Mode", Icon::Focus, self.typewriter_active()),
        ] {
            if matches!(index, 0 | 3) && !matches!(self.view, View::Writing | View::Pages) {
                continue;
            }
            let left = r.right() - 552.0 + index as f32 * 26.0;
            let left = if index < 2 { left - sprint_width } else { left };
            let rect = Rect::from_min_size(pos2(left, r.top() + 1.0), vec2(24.0, 22.0));
            let tint = if active {
                ui.painter()
                    .rect_filled(rect.shrink(2.0), 4, palette.accent.gamma_multiply(0.16));
                palette.accent
            } else {
                self.toolbar_icon_tint(palette, true)
            };
            let response = control_with_icon_tint(ui, rect, label, icon, palette, tint, false);
            self.control_rects.insert(label.into(), rect);
            if response.clicked() {
                match index {
                    0 => self.run_menu_action(MenuAction::Toggle(MenuToggle::FocusMode), ui.ctx()),
                    1 => self.soundscapes_open = !self.soundscapes_open,
                    2 => self.sprint_open = !self.sprint_open,
                    _ => self.run_menu_action(MenuAction::Toggle(MenuToggle::Typewriter), ui.ctx()),
                }
            }
            if index == 1 {
                let hover_text = if self.soundscapes.enabled {
                    let mut layers = Vec::new();
                    if self.soundscapes.rain_enabled && self.soundscapes.rain_volume > 0.0 {
                        layers.push(format!(
                            "Rain {}%",
                            (self.soundscapes.rain_volume * 100.0).round() as i32
                        ));
                    }
                    if self.soundscapes.cafe_enabled && self.soundscapes.cafe_volume > 0.0 {
                        layers.push(format!(
                            "Cafe {}%",
                            (self.soundscapes.cafe_volume * 100.0).round() as i32
                        ));
                    }
                    if self.soundscapes.fire_enabled && self.soundscapes.fire_volume > 0.0 {
                        layers.push(format!(
                            "Fire {}%",
                            (self.soundscapes.fire_volume * 100.0).round() as i32
                        ));
                    }
                    if self.soundscapes.thunder_enabled && self.soundscapes.thunder_volume > 0.0 {
                        layers.push(format!(
                            "Thunder {}%",
                            (self.soundscapes.thunder_volume * 100.0).round() as i32
                        ));
                    }
                    if self.soundscapes.wind_enabled && self.soundscapes.wind_volume > 0.0 {
                        layers.push(format!(
                            "Wind {}%",
                            (self.soundscapes.wind_volume * 100.0).round() as i32
                        ));
                    }
                    if self.soundscapes.musical_keys_enabled {
                        layers.push(format!(
                            "Musical Keys ({})",
                            self.soundscapes.musical_keys_instrument.label()
                        ));
                    }
                    let layers_text = if layers.is_empty() {
                        "No layers active".to_string()
                    } else {
                        layers.join(", ")
                    };
                    let mode = if self.soundscapes.typing_only {
                        " · Typing only"
                    } else {
                        ""
                    };
                    format!(
                        "Soundscapes: On (Vol {}%{mode})\n{}\nClick to open Soundscapes",
                        (self.soundscapes.master_volume * 100.0).round() as i32,
                        layers_text
                    )
                } else {
                    "Soundscapes: Muted\nClick to open Soundscapes".to_string()
                };
                response.on_hover_text(hover_text);
            } else if let Some(timing) = sprint.filter(|_| index == 2) {
                let words = self
                    .session
                    .document
                    .word_count()
                    .saturating_sub(self.sprint_start_words);
                response.on_hover_text(timing.status_text(words));
            } else {
                response.on_hover_text(label);
            }
        }
        self.appearance_status_button(
            ui,
            Rect::from_min_size(
                Pos2::new(r.right() - 448.0, r.top() + 1.0),
                Vec2::new(24.0, 22.0),
            ),
        );
        self.theme_picker_button(
            ui,
            Rect::from_min_size(
                Pos2::new(r.right() - 410.0, r.top() + 1.0),
                Vec2::new(174.0, 22.0),
            ),
        );
        let page_zoom = matches!(self.view, View::Writing | View::Pages);
        let slider = Rect::from_min_size(
            Pos2::new(
                r.right() - if page_zoom { 224.0 } else { 146.0 },
                r.top() + 4.0,
            ),
            Vec2::new(if page_zoom { 96.0 } else { 92.0 }, 20.0),
        );
        if self.view == View::Cards {
            ui.painter().text(
                slider.center(),
                Align2::CENTER_CENTER,
                format!("{} cards across", self.cards_across),
                FontId::proportional(9.5),
                palette.muted,
            );
            return;
        }
        let zoom = match self.view {
            View::Board => &mut self.board_zoom,
            View::SceneMapping => &mut self.scene_mapping_zoom,
            _ => &mut self.zoom,
        };
        let previous_zoom = *zoom;
        if page_zoom {
            let locked = self.page_zoom_locked;
            ui.scope_builder(egui::UiBuilder::new().max_rect(slider), |ui| {
                if locked {
                    let mut display_zoom = *zoom;
                    native_slider(
                        ui,
                        slider,
                        &mut display_zoom,
                        [0.6, 5.0],
                        "Page zoom",
                        palette,
                    );
                } else {
                    native_slider(ui, slider, zoom, [0.6, 5.0], "Page zoom", palette);
                }
            });
        } else {
            native_slider(ui, slider, zoom, [0.25, 2.0], "Board zoom", palette);
        }
        let zoom_value = *zoom;
        if !matches!(self.view, View::Board | View::SceneMapping) && zoom_value != previous_zoom {
            self.fit_page_width = false;
        }
        ui.painter().text(
            Pos2::new(
                r.right() - if page_zoom { 84.0 } else { 16.0 },
                r.center().y,
            ),
            Align2::RIGHT_CENTER,
            format!("{}%", (zoom_value * 100.0).round() as u32),
            FontId::proportional(if page_zoom { 11.0 } else { 9.5 }),
            if page_zoom {
                palette.ink
            } else {
                palette.muted
            },
        );
        if page_zoom {
            let fit_rect = Rect::from_min_size(
                Pos2::new(r.right() - 52.0, r.top() + 2.0),
                Vec2::new(22.0, 20.0),
            );
            let fit_response = ui
                .scope_builder(egui::UiBuilder::new().max_rect(fit_rect), |ui| {
                    ui.add(
                        egui::Button::new("")
                            .frame(false)
                            .selected(self.fit_page_width)
                            .min_size(fit_rect.size()),
                    )
                })
                .inner
                .on_hover_text("Fit Page to Window");
            self.control_rects
                .insert("Fit Page to Window".into(), fit_response.rect);
            icons::draw(
                ui.painter(),
                fit_response.rect.shrink(3.0),
                Icon::Fit,
                if self.fit_page_width {
                    palette.accent
                } else {
                    palette.ink
                },
                palette.chrome,
            );
            if fit_response.clicked() && !self.page_zoom_locked {
                self.fit_page_width = !self.fit_page_width;
            }

            let lock_rect = Rect::from_min_size(
                Pos2::new(r.right() - 28.0, r.top() + 2.0),
                Vec2::new(22.0, 20.0),
            );
            let mut lock_response = ui
                .scope_builder(egui::UiBuilder::new().max_rect(lock_rect), |ui| {
                    ui.add(
                        egui::Button::new("")
                            .frame(false)
                            .selected(self.page_zoom_locked)
                            .min_size(lock_rect.size()),
                    )
                })
                .inner;
            lock_response = lock_response.on_hover_text(if self.page_zoom_locked {
                "Unlock Page Zoom"
            } else {
                "Lock Page Zoom"
            });
            self.control_rects
                .insert("Page Zoom Lock".into(), lock_response.rect);
            icons::draw(
                ui.painter(),
                lock_response.rect.shrink(3.0),
                if self.page_zoom_locked {
                    Icon::Unlock
                } else {
                    Icon::Lock
                },
                if self.page_zoom_locked {
                    palette.accent
                } else {
                    palette.ink
                },
                palette.chrome,
            );
            if lock_response.clicked() {
                self.page_zoom_locked = !self.page_zoom_locked;
            }
            let rect = Rect::from_min_size(
                Pos2::new(r.right() - 128.0, r.top() + 2.0),
                Vec2::new(42.0, 20.0),
            );
            let response = ui.interact(rect, egui::Id::unique("script-zoom-menu"), Sense::click());
            self.control_rects.insert("Script zoom menu".into(), rect);
            egui::Popup::menu(&response).show(|ui| {
                for percent in [60, 90, 100, 125, 150, 200, 250, 300, 400, 500] {
                    let r = ui.selectable_label(
                        !self.fit_page_width && (self.zoom * 100.0).round() as u32 == percent,
                        format!("{percent}%"),
                    );
                    self.control_rects
                        .insert(format!("Script zoom {percent}"), r.rect);
                    if r.clicked() && !self.page_zoom_locked {
                        self.zoom = percent as f32 / 100.0;
                        self.fit_page_width = false;
                        ui.close();
                    }
                }
                ui.separator();
                let r = ui.selectable_label(self.fit_page_width, "Fit Width");
                self.control_rects.insert("Fit Width".into(), r.rect);
                if r.clicked() {
                    self.fit_page_width = true;
                    ui.close();
                }
            });
            response.on_hover_text("Choose page magnification");
        }
    }
}
