//! Non-printing overlays. Never add marks to a text buffer or its layout job.
use crate::*;
use egui::{Align2, Galley, Pos2, Rect, Stroke};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Space,
    Tab,
    LineBreak,
    Paragraph,
}

fn marks(galley: &Galley, size: f32, paragraph_end: bool) -> Vec<(Kind, Rect)> {
    let mut marks = Vec::new();
    for (index, row) in galley.rows.iter().enumerate() {
        for (index, glyph) in row.glyphs.iter().enumerate() {
            let kind = match glyph.chr {
                ' ' | '\u{a0}' => Kind::Space,
                '\t' => Kind::Tab,
                _ => continue,
            };
            let mut rect = glyph.logical_rect();
            if let Some(next) = row.glyphs.get(index + 1) {
                rect.max.x = next.pos.x.max(rect.max.x);
            }
            marks.push((kind, rect.translate(row.pos.to_vec2())));
        }
        let kind = if row.ends_with_newline {
            Kind::LineBreak
        } else if paragraph_end && index + 1 == galley.rows.len() {
            Kind::Paragraph
        } else {
            continue;
        };
        marks.push((
            kind,
            Rect::from_min_size(
                row.pos + egui::vec2(row.glyphs.last().map_or(row.size.x, |g| g.max_x()), 0.0),
                egui::vec2(size * 0.6, row.size.y),
            ),
        ));
    }
    marks
}

pub(super) fn paint(
    painter: &egui::Painter,
    galley: &Galley,
    origin: Pos2,
    size: f32,
    ink: Color32,
    paragraph_end: bool,
    document: &Document,
) {
    for (kind, rect) in marks(galley, size, paragraph_end) {
        paint_mark(
            painter,
            kind,
            rect.translate(origin.to_vec2()),
            size,
            ink,
            document,
        );
    }
}

fn paint_mark(
    painter: &egui::Painter,
    kind: Kind,
    rect: Rect,
    size: f32,
    ink: Color32,
    document: &Document,
) {
    if !rect.intersects(painter.clip_rect()) {
        return;
    }
    let stroke = Stroke::new((size / 14.0).max(0.6), ink);
    let center = rect.center();
    match kind {
        Kind::Space => {
            painter.circle_filled(center, (size * 0.065).max(0.65), ink);
        }
        Kind::Tab | Kind::LineBreak => {
            // Vector arrows also work with font subsets lacking arrow glyphs.
            let half = (rect.width() * 0.35).min(size * 0.7);
            let head = size * 0.18;
            let (start, tip) = if kind == Kind::Tab {
                (
                    center - egui::vec2(half, 0.0),
                    center + egui::vec2(half, 0.0),
                )
            } else {
                let right = center + egui::vec2(half, 0.0);
                painter.line_segment([right - egui::vec2(0.0, head * 1.8), right], stroke);
                (right, center - egui::vec2(half, 0.0))
            };
            painter.line_segment([start, tip], stroke);
            let direction = if kind == Kind::Tab { -1.0 } else { 1.0 };
            for y in [-head, head] {
                painter.line_segment([tip + egui::vec2(direction * head, y), tip], stroke);
            }
        }
        Kind::Paragraph => {
            painter.text(
                rect.left_center(),
                Align2::LEFT_CENTER,
                "¶",
                document_display_font(document, size, &Default::default()),
                ink,
            );
        }
    }
}

/// Layout trims some wrap whitespace. Reveal it from the source range, but only
/// mark actual newlines; a wrapped line or a locked page boundary is not a return.
pub(super) struct PreviewSource {
    pub text: Vec<char>,
    pub uppercase: bool,
}

fn preview_text(
    line: &scrupulous_studio_layout::Line,
    source: &PreviewSource,
    paragraph_end: bool,
) -> (String, bool) {
    let mut text = line.text.clone();
    if paragraph_end {
        return (text, false);
    }
    // Include the delimiter even when the paginator assigns it to the next
    // empty row. Each explicit newline still gets exactly one return mark.
    let end = (line.source_end + 1).min(source.text.len());
    let segment: String = source
        .text
        .get(line.source_start..end)
        .unwrap_or_default()
        .iter()
        .collect();
    let segment = if source.uppercase {
        segment.to_uppercase()
    } else {
        segment
    };
    let suffix = segment.strip_prefix(&line.text).unwrap_or_default();
    for ch in suffix.chars().take_while(|ch| ch.is_whitespace()) {
        if ch == '\n' {
            return (text, true);
        }
        text.push(ch);
    }
    (text, false)
}

pub(super) fn paint_preview(
    painter: &egui::Painter,
    line: &scrupulous_studio_layout::Line,
    source: &PreviewSource,
    paragraph_end: bool,
    origin: Pos2,
    scale: f32,
    ink: Color32,
    document: &Document,
) {
    let (text, has_return) = preview_text(line, source, paragraph_end);
    let size = line.font_size * scale;
    let galley = painter.layout_no_wrap(
        text,
        document_display_font(document, size, &line.style),
        ink,
    );
    paint(
        painter,
        &galley,
        origin,
        size,
        ink,
        paragraph_end && !has_return,
        document,
    );
    if has_return && let Some(row) = galley.rows.last() {
        let rect = Rect::from_min_size(
            origin + row.pos.to_vec2() + egui::vec2(row.size.x, 0.0),
            egui::vec2(size * 0.6, row.size.y),
        );
        paint_mark(painter, Kind::LineBreak, rect, size, ink, document);
    }
}

impl ScriptApp {
    pub(crate) fn invisibles_menu_item(&mut self, ui: &mut egui::Ui) {
        let action = MenuAction::Toggle(MenuToggle::Invisibles);
        let state = self.menu_action_state(action, ui.ctx());
        let mut checked = state.checked;
        let response = ui.add_enabled(
            state.enabled,
            egui::Checkbox::new(&mut checked, "Show Invisibles"),
        );
        self.control_rects
            .insert("Show Invisibles".into(), response.rect);
        if response.changed() {
            self.run_menu_action(action, ui.ctx());
        }
        response
            .on_hover_text("Space dots, tab arrows, line breaks and paragraph marks (Cmd/Ctrl+J)");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_follow_glyph_positions_and_ignore_soft_wraps() {
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let font = script_font(16.0, &Default::default());
            let text = "Één  word\twraps across rows\n\nLast ";
            let galley = ui
                .painter()
                .layout(text.into(), font.clone(), Color32::BLACK, 110.0);
            let markers = marks(&galley, 16.0, true);
            assert!(galley.rows.len() > 3);
            assert_eq!(markers.iter().filter(|(k, _)| *k == Kind::Space).count(), 5);
            assert_eq!(markers.iter().filter(|(k, _)| *k == Kind::Tab).count(), 1);
            assert_eq!(
                markers
                    .iter()
                    .filter(|(k, _)| *k == Kind::LineBreak)
                    .count(),
                2
            );
            assert_eq!(
                markers
                    .iter()
                    .filter(|(k, _)| *k == Kind::Paragraph)
                    .count(),
                1
            );
            for row in &galley.rows {
                for glyph in row.glyphs.iter().filter(|g| g.chr == ' ') {
                    let expected = glyph.logical_rect().translate(row.pos.to_vec2());
                    assert!(markers.iter().any(|(kind, rect)| *kind == Kind::Space
                        && rect.min == expected.min
                        && rect.max.y == expected.max.y
                        && rect.width() >= expected.width()));
                }
            }
            let empty = ui
                .painter()
                .layout_no_wrap(String::new(), font, Color32::BLACK);
            assert_eq!(marks(&empty, 16.0, true).len(), 1);
            assert!(marks(&empty, 16.0, false).is_empty());
        });
        output.textures_delta.clear();
    }

    #[test]
    fn aligned_marks_include_trailing_spaces_and_justified_gaps() {
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            for align in [egui::Align::Min, egui::Align::Center, egui::Align::Max] {
                let mut job = egui::text::LayoutJob::simple(
                    "A word and another word  ".into(),
                    script_font(16.0, &Default::default()),
                    Color32::BLACK,
                    110.0,
                );
                job.halign = align;
                job.justify = true;
                let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
                let markers = marks(&galley, 16.0, true);
                let row = &galley.rows[galley.rows.len() - 1];
                let glyph = &row.glyphs[row.glyphs.len() - 1];
                let end = markers.iter().find(|(kind, _)| *kind == Kind::Paragraph);
                assert!(
                    end.is_some_and(|(_, r)| (r.left() - row.pos.x - glyph.max_x()).abs() < 0.01)
                );
                for row in &galley.rows {
                    for (index, glyph) in
                        row.glyphs.iter().enumerate().filter(|(_, g)| g.chr == ' ')
                    {
                        let right = row
                            .glyphs
                            .get(index + 1)
                            .map_or(glyph.max_x(), |g| g.pos.x.max(glyph.max_x()));
                        assert!(markers.iter().any(|(kind, r)| *kind == Kind::Space
                            && (r.center().x - row.pos.x - (glyph.pos.x + right) / 2.0).abs()
                                < 0.01));
                    }
                }
            }
        });
        output.textures_delta.clear();
    }

    #[test]
    fn preview_returns_follow_source_including_blank_lines_and_page_splits() {
        for text in [
            "A\n\nB",
            "A\n",
            "\n\n",
            "Één  word\tlast ",
            "Straße ".repeat(600).as_str(),
        ] {
            let doc = scrupulous_studio_doc::Document {
                paragraphs: vec![scrupulous_studio_doc::Paragraph::new(
                    1,
                    Element::SceneHeading,
                    text,
                )],
                ..Default::default()
            };
            let layout = scrupulous_studio_layout::paginate(&doc);
            let lines: Vec<_> = layout
                .pages
                .iter()
                .flat_map(|p| &p.lines)
                .filter(|l| !l.generated)
                .collect();
            let source = PreviewSource {
                text: text.chars().collect(),
                uppercase: true,
            };
            let returns = lines
                .iter()
                .enumerate()
                .filter(|(i, l)| preview_text(l, &source, i + 1 == lines.len()).1)
                .count();
            assert_eq!(
                returns,
                text.chars().filter(|c| *c == '\n').count(),
                "{text:?}"
            );
            assert!(
                lines
                    .last()
                    .is_some_and(|line| !preview_text(line, &source, true).1)
            );
        }
    }
}
