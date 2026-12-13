//! Live, bounded PDF import previews. The worker owns recognition; this view owns textures.
use crate::{ScriptApp, theme::Palette};
use egui::{Align2, Color32, FontId, RichText, Sense, Stroke, StrokeKind, Vec2};
use scrupulous_switcher::pdf_import::{PdfImportEvent, PdfImportStage, PdfPreviewLine};
use serde::{Deserialize, Serialize};
use std::{sync::Arc, time::Instant};

const MAX_PREVIEW_EDGE: u32 = 1400;
const MAX_PREVIEW_LINES: usize = 500;
const MAX_PREVIEW_TEXT: usize = 96_000;

pub struct PdfPreviewImage {
    pub size: [usize; 2],
    pub pixels: Vec<u8>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct PdfImportSnapshot {
    pub page_index: usize,
    pub total_pages: usize,
    pub completed_pages: usize,
    pub total_words: usize,
    pub stage: PdfImportStage,
    pub page_size: [f32; 2],
    #[serde(skip)]
    pub image: Option<Arc<PdfPreviewImage>>,
    /// Size of the current preview image, sent separately over the web worker bridge.
    pub image_size: Option<[usize; 2]>,
    /// Increments whenever the preview image changes or is cleared.
    pub image_revision: u64,
    pub lines: Arc<[PdfPreviewLine]>,
    pub text: Arc<str>,
    pub region: Option<[f32; 4]>,
    pub rows: (usize, usize),
    pub final_text: bool,
    pub page_words: usize,
    pub truncated: bool,
}

impl Default for PdfImportSnapshot {
    fn default() -> Self {
        Self {
            page_index: 0,
            total_pages: 0,
            completed_pages: 0,
            total_words: 0,
            stage: PdfImportStage::ReadingPdf,
            page_size: [612.0, 792.0],
            image: None,
            image_size: None,
            image_revision: 0,
            lines: Arc::from([]),
            text: Arc::from(""),
            region: None,
            rows: (0, 0),
            final_text: false,
            page_words: 0,
            truncated: false,
        }
    }
}

impl PdfImportSnapshot {
    /// Fold observations on the worker, then publish only its latest snapshot.
    pub fn apply(&mut self, event: PdfImportEvent<'_>) {
        match event {
            PdfImportEvent::PageStarted {
                index,
                total,
                width,
                height,
                ..
            } => {
                self.page_index = index;
                self.total_pages = total;
                self.page_size = valid_page_size(width, height);
                self.stage = PdfImportStage::ReadingText;
                self.image = None;
                self.image_size = None;
                self.image_revision = self.image_revision.wrapping_add(1);
                self.lines = Arc::from([]);
                self.text = Arc::from("");
                self.region = None;
                self.rows = (0, 0);
                self.final_text = false;
                self.page_words = 0;
                self.truncated = false;
            }
            PdfImportEvent::Stage(stage) => {
                self.stage = stage;
            }
            PdfImportEvent::PageImage {
                pixels,
                width,
                height,
                page_width,
                page_height,
            } => {
                let Some(source) =
                    image::ImageBuffer::<image::Luma<u8>, _>::from_raw(width, height, pixels)
                else {
                    return;
                };
                if width == 0 || height == 0 {
                    return;
                }
                let scale = (MAX_PREVIEW_EDGE as f32 / width.max(height) as f32).min(1.0);
                let resized = image::imageops::resize(
                    &source,
                    (width as f32 * scale).max(1.0) as u32,
                    (height as f32 * scale).max(1.0) as u32,
                    image::imageops::FilterType::Triangle,
                );
                let size = [resized.width() as usize, resized.height() as usize];
                self.image = Some(Arc::new(PdfPreviewImage {
                    size,
                    pixels: resized.into_raw(),
                }));
                self.image_size = Some(size);
                self.image_revision = self.image_revision.wrapping_add(1);
                self.page_size = valid_page_size(page_width, page_height);
            }
            PdfImportEvent::ScanPrepared { .. }
            | PdfImportEvent::ScanRecognition(_)
            | PdfImportEvent::ScanRowDecisions(_)
            | PdfImportEvent::OrientationAttempts(_)
            | PdfImportEvent::ScreenplayBodyStart { .. }
            | PdfImportEvent::ScreenplayPage { .. }
            | PdfImportEvent::LayoutReady { .. } => {}
            PdfImportEvent::Text {
                lines,
                region,
                completed,
                total,
                final_text,
            } => {
                let mut remaining = MAX_PREVIEW_TEXT;
                let mut preview = Vec::new();
                self.page_words = lines
                    .iter()
                    .map(|line| line.text.split_whitespace().count())
                    .sum();
                self.truncated = lines.len() > MAX_PREVIEW_LINES;
                for line in lines.iter().take(MAX_PREVIEW_LINES) {
                    if line.text.len() > remaining {
                        let end = line.text.floor_char_boundary(remaining);
                        preview.push(PdfPreviewLine {
                            text: line.text[..end].to_owned(),
                            x: line.x,
                            y: line.y,
                        });
                        self.truncated = true;
                        break;
                    }
                    remaining -= line.text.len();
                    preview.push(line.clone());
                }
                let mut text = String::new();
                for line in &preview {
                    if text.len() >= MAX_PREVIEW_TEXT {
                        self.truncated = true;
                        break;
                    }
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    let indent = if line.x.is_finite() {
                        ((line.x - self.page_size[0] * 0.12) / 7.2)
                            .round()
                            .clamp(0.0, 32.0) as usize
                    } else {
                        0
                    };
                    let indent = indent.min(MAX_PREVIEW_TEXT.saturating_sub(text.len()));
                    text.extend(std::iter::repeat_n(' ', indent));
                    let available = MAX_PREVIEW_TEXT.saturating_sub(text.len());
                    let end = line.text.floor_char_boundary(available);
                    text.push_str(&line.text[..end]);
                    if end < line.text.len() {
                        self.truncated = true;
                        break;
                    }
                }
                self.text = Arc::from(text);
                self.lines = Arc::from(preview);
                self.region = region;
                self.rows = (completed.min(total), total);
                self.final_text = final_text;
            }
            PdfImportEvent::PageFinished => {
                if self.completed_pages <= self.page_index {
                    self.total_words += self.page_words;
                    self.completed_pages = self.page_index + 1;
                }
                self.final_text = true;
                self.region = None;
            }
        }
    }
}

fn valid_page_size(width: f32, height: f32) -> [f32; 2] {
    if width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0 {
        [width, height]
    } else {
        [612.0, 792.0]
    }
}

pub struct PdfImportPreview {
    pub snapshot: PdfImportSnapshot,
    filename: String,
    started: Instant,
    texture: Option<egui::TextureHandle>,
    uploaded: Option<Arc<PdfPreviewImage>>,
    zoom: f32,
    follow_text: bool,
    compact_tab: usize,
}

impl PdfImportPreview {
    pub fn new(filename: String) -> Self {
        Self {
            snapshot: PdfImportSnapshot::default(),
            filename,
            started: Instant::now(),
            texture: None,
            uploaded: None,
            zoom: 1.0,
            follow_text: true,
            compact_tab: 0,
        }
    }

    fn upload(&mut self, ctx: &egui::Context) {
        let Some(image) = &self.snapshot.image else {
            self.texture = None;
            self.uploaded = None;
            return;
        };
        if self
            .uploaded
            .as_ref()
            .is_some_and(|old| Arc::ptr_eq(old, image))
        {
            return;
        }
        let color = egui::ColorImage::from_gray(image.size, &image.pixels);
        if let Some(texture) = &mut self.texture {
            texture.set(color, egui::TextureOptions::LINEAR);
        } else {
            self.texture =
                Some(ctx.load_texture("pdf-import-page", color, egui::TextureOptions::LINEAR));
        }
        self.uploaded = Some(image.clone());
    }
}

impl ScriptApp {
    /// Returns true only when the user explicitly cancels the import.
    pub fn show_pdf_import(&mut self, ctx: &egui::Context, preview: &mut PdfImportPreview) -> bool {
        preview.upload(ctx);
        let palette = self.palette();
        let screen = ctx.content_rect();
        let width = (screen.width() - 32.0).clamp(280.0, 1100.0);
        let height = (screen.height() - 48.0).clamp(250.0, 790.0);
        let compact = width < 720.0;
        let mut cancel = false;
        let id = egui::Id::NULL.with("pdf-import-progress-modal");
        let response = egui::Modal::new(id)
            .area(egui::Modal::default_area(id).fade_in(false))
            .frame(
                egui::Frame::popup(&ctx.style_of(ctx.theme()))
                    .fill(palette.chrome)
                    .inner_margin(0)
                    .stroke(Stroke::new(1.0, palette.line))
                    .corner_radius(6),
            )
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.set_max_width(width);
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let (accent, _) = ui.allocate_exact_size(Vec2::new(width, 3.0), Sense::hover());
                ui.painter().rect_filled(accent, 0, palette.accent);
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(20, 15))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let title_width = (ui.available_width() - 112.0).max(125.0);
                            ui.vertical(|ui| {
                                ui.set_width(title_width);
                                ui.label(
                                    RichText::new(
                                        if preview.filename.to_ascii_lowercase().ends_with(".png") {
                                            "Loading PNG image"
                                        } else {
                                            "Loading PDF"
                                        },
                                    )
                                    .size(21.0)
                                    .strong()
                                    .color(palette.ink),
                                );
                                let label = ui.add(
                                    egui::Label::new(
                                        RichText::new(&preview.filename)
                                            .size(11.0)
                                            .color(palette.muted),
                                    )
                                    .truncate()
                                    .sense(Sense::hover()),
                                );
                                label.on_hover_text(&preview.filename);
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let seconds = preview.started.elapsed().as_secs();
                                    ui.label(
                                        RichText::new(format!(
                                            "{}:{:02} elapsed",
                                            seconds / 60,
                                            seconds % 60
                                        ))
                                        .small()
                                        .color(palette.muted),
                                    );
                                },
                            );
                        });
                    });
                egui::Frame::NONE
                    .fill(palette.lane)
                    .inner_margin(egui::Margin::symmetric(20, 12))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add(egui::Spinner::new().size(15.0).color(palette.accent));
                            ui.add_space(7.0);
                            let snapshot = &preview.snapshot;
                            let label = if snapshot.total_pages > 0
                                && snapshot.stage != PdfImportStage::AssemblingScreenplay
                            {
                                format!(
                                    "Page {} of {}",
                                    snapshot.page_index + 1,
                                    snapshot.total_pages
                                )
                            } else {
                                snapshot.stage.label().to_owned()
                            };
                            ui.label(RichText::new(label).strong().size(12.0).color(palette.ink));
                            if snapshot.stage != PdfImportStage::AssemblingScreenplay
                                && snapshot.total_pages > 0
                            {
                                ui.add_space(10.0);
                                ui.label(
                                    RichText::new(snapshot.stage.label())
                                        .size(11.0)
                                        .color(palette.muted),
                                );
                            }
                        });
                        ui.add_space(8.0);
                        let snapshot = &preview.snapshot;
                        let fraction = if snapshot.total_pages > 0 {
                            snapshot.completed_pages as f32 / snapshot.total_pages as f32
                        } else {
                            0.0
                        };
                        ui.add(
                            egui::ProgressBar::new(fraction)
                                .desired_width(ui.available_width())
                                .desired_height(5.0)
                                .fill(palette.accent),
                        );
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "{} pages extracted",
                                    snapshot.completed_pages
                                ))
                                .small()
                                .color(palette.muted),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "{}%",
                                            (fraction * 100.0).round() as u32
                                        ))
                                        .small()
                                        .color(palette.muted),
                                    );
                                },
                            );
                        });
                    });
                if compact {
                    ui.horizontal(|ui| {
                        let page = ui.selectable_label(preview.compact_tab == 0, "Page preview");
                        self.control_rects
                            .insert("PDF Preview Tab".into(), page.rect);
                        if page.clicked() {
                            preview.compact_tab = 0;
                        }
                        let text = ui.selectable_label(preview.compact_tab == 1, "Extracted text");
                        self.control_rects.insert("PDF Text Tab".into(), text.rect);
                        if text.clicked() {
                            preview.compact_tab = 1;
                        }
                    });
                }
                let body_height = (height - if compact { 270.0 } else { 245.0 }).max(100.0);
                if compact {
                    if preview.compact_tab == 0 {
                        page_pane(ui, preview, palette, body_height, &mut self.control_rects);
                    } else {
                        text_pane(ui, preview, palette, body_height, &mut self.control_rects);
                    }
                } else {
                    ui.columns(2, |columns| {
                        page_pane(
                            &mut columns[0],
                            preview,
                            palette,
                            body_height,
                            &mut self.control_rects,
                        );
                        text_pane(
                            &mut columns[1],
                            preview,
                            palette,
                            body_height,
                            &mut self.control_rects,
                        );
                    });
                }
                ui.separator();
                egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric(20, 12))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if !compact {
                                ui.label(
                                    RichText::new("Text may change as recognition is refined.")
                                        .size(10.5)
                                        .color(palette.muted),
                                );
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let button = ui.add_sized(
                                        [110.0, 29.0],
                                        egui::Button::new("Cancel import"),
                                    );
                                    self.control_rects
                                        .insert("Cancel PDF Import".into(), button.rect);
                                    cancel |= button.clicked();
                                },
                            );
                        });
                    });
            });
        self.control_rects
            .insert("PDF Import Window".into(), response.response.rect);
        cancel || ctx.input(|input| input.key_pressed(egui::Key::Escape))
    }
}

fn page_pane(
    ui: &mut egui::Ui,
    preview: &mut PdfImportPreview,
    palette: Palette,
    height: f32,
    controls: &mut crate::ControlRects,
) {
    egui::Frame::NONE.inner_margin(12).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("PAGE PREVIEW")
                    .size(10.0)
                    .strong()
                    .color(palette.muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let plus = ui.small_button("+");
                controls.insert("PDF Zoom In".into(), plus.rect);
                if plus.clicked() {
                    preview.zoom = (preview.zoom + 0.25).min(3.0);
                }
                let fit = ui.small_button(if preview.zoom == 1.0 {
                    "Fit".to_owned()
                } else {
                    format!("{}%", (preview.zoom * 100.0) as u32)
                });
                controls.insert("PDF Zoom Fit".into(), fit.rect);
                if fit.clicked() {
                    preview.zoom = 1.0;
                }
                let minus = ui.small_button("−");
                controls.insert("PDF Zoom Out".into(), minus.rect);
                if minus.clicked() {
                    preview.zoom = (preview.zoom - 0.25).max(1.0);
                }
            });
        });
        ui.add_space(8.0);
        let size = Vec2::new(ui.available_width(), height - 35.0);
        let (viewport, _) = ui.allocate_exact_size(size, Sense::hover());
        controls.insert("PDF Page Preview".into(), viewport);
        ui.painter().rect_filled(viewport, 3, palette.canvas);
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(viewport.shrink(10.0)),
            |ui| {
                ui.set_clip_rect(viewport);
                egui::ScrollArea::both()
                    .id_salt("pdf-page-preview")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let [width, page_height] = preview.snapshot.page_size;
                        let scale = ((viewport.width() - 26.0) / width)
                            .min((viewport.height() - 26.0) / page_height)
                            * preview.zoom;
                        let page_size = Vec2::new(width * scale, page_height * scale);
                        let horizontal = ((viewport.width() - 20.0 - page_size.x) / 2.0).max(0.0);
                        ui.horizontal(|ui| {
                            ui.add_space(horizontal);
                            let (paper, _) = ui.allocate_exact_size(page_size, Sense::hover());
                            ui.painter().rect_filled(
                                paper.translate(Vec2::new(2.0, 3.0)),
                                0,
                                Color32::from_black_alpha(22),
                            );
                            ui.painter().rect_filled(paper, 0, Color32::WHITE);
                            if let Some(texture) = &preview.texture {
                                ui.painter().image(
                                    texture.id(),
                                    paper,
                                    egui::Rect::from_min_max(
                                        egui::Pos2::ZERO,
                                        egui::pos2(1.0, 1.0),
                                    ),
                                    Color32::WHITE,
                                );
                            } else if !preview.snapshot.lines.is_empty() {
                                let painter = ui.painter().with_clip_rect(paper);
                                for line in preview.snapshot.lines.iter() {
                                    if line.x.is_finite() && line.y.is_finite() {
                                        painter.text(
                                            paper.min + Vec2::new(line.x, line.y - 10.0) * scale,
                                            Align2::LEFT_TOP,
                                            &line.text,
                                            FontId::monospace((12.0 * scale).max(1.0)),
                                            Color32::BLACK,
                                        );
                                    }
                                }
                            } else {
                                ui.painter().text(
                                    paper.center(),
                                    Align2::CENTER_CENTER,
                                    "Preparing page preview…",
                                    FontId::proportional(11.0),
                                    Color32::GRAY,
                                );
                            }
                            if let Some([x0, y0, x1, y1]) = preview.snapshot.region {
                                let rect = egui::Rect::from_min_max(
                                    paper.min + paper.size() * egui::vec2(x0, y0),
                                    paper.min + paper.size() * egui::vec2(x1, y1),
                                )
                                .expand(2.0);
                                ui.painter().rect_filled(
                                    rect,
                                    1,
                                    palette.accent.linear_multiply(0.12),
                                );
                                ui.painter().rect_stroke(
                                    rect,
                                    1,
                                    Stroke::new(1.0, palette.accent),
                                    StrokeKind::Inside,
                                );
                            }
                            ui.painter().rect_stroke(
                                paper,
                                0,
                                Stroke::new(1.0, Color32::from_gray(205)),
                                StrokeKind::Inside,
                            );
                        });
                    });
            },
        );
        let caption = if preview.snapshot.image.is_some() {
            if preview.snapshot.region.is_some() {
                "Source scan · latest recognized row highlighted"
            } else {
                "Source scan"
            }
        } else {
            "Text layer preview"
        };
        pane_caption(ui, viewport, caption, palette);
    });
}

fn text_pane(
    ui: &mut egui::Ui,
    preview: &mut PdfImportPreview,
    palette: Palette,
    height: f32,
    controls: &mut crate::ControlRects,
) {
    egui::Frame::NONE.inner_margin(12).show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("EXTRACTED TEXT")
                    .size(10.0)
                    .strong()
                    .color(palette.muted),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let follow = ui.checkbox(&mut preview.follow_text, "Follow text");
                controls.insert("PDF Follow Text".into(), follow.rect);
            });
        });
        ui.add_space(8.0);
        let (viewport, _) = ui.allocate_exact_size(
            Vec2::new(ui.available_width(), height - 35.0),
            Sense::hover(),
        );
        controls.insert("PDF Extracted Text".into(), viewport);
        ui.painter().rect_filled(viewport, 3, palette.paper);
        ui.painter().rect_stroke(
            viewport,
            3,
            Stroke::new(1.0, palette.line),
            StrokeKind::Inside,
        );
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(viewport.shrink(14.0)),
            |ui| {
                ui.set_clip_rect(viewport.shrink(1.0));
                let text = fountain_preview_text(&preview.snapshot.lines);
                egui::ScrollArea::both()
                    .id_salt(("pdf-extracted-text", preview.snapshot.page_index))
                    .stick_to_bottom(preview.follow_text)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if preview.snapshot.lines.is_empty() {
                            ui.add_space(20.0);
                            ui.label(
                                RichText::new(
                                    "Extracted text will appear here as the page is read.",
                                )
                                .size(12.0)
                                .color(palette.paper_muted),
                            );
                        } else {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(text)
                                        .font(crate::script_font(12.0, &Default::default()))
                                        .color(palette.paper_ink),
                                )
                                .wrap_mode(egui::TextWrapMode::Extend)
                                .selectable(true),
                            );
                        }
                    });
            },
        );
        let snapshot = &preview.snapshot;
        let details = if snapshot.truncated {
            "Preview limited to keep import responsive".to_owned()
        } else if snapshot.final_text {
            format!(
                "{} lines · {} words on this page",
                snapshot.lines.len(),
                snapshot.page_words
            )
        } else if snapshot.rows.1 > 0 {
            format!(
                "Reading row {} of {} · draft text",
                snapshot.rows.0, snapshot.rows.1
            )
        } else {
            "Waiting for page text".into()
        };
        pane_caption(ui, viewport, &details, palette);
    });
}

fn fountain_preview_text(lines: &[PdfPreviewLine]) -> String {
    // Fountain is plain, left-aligned text; use PDF coordinates only to retain paragraph gaps.
    let mut text = String::new();
    let mut previous_y = None;
    for line in lines {
        let content = line.text.trim();
        if content.is_empty() {
            continue;
        }
        if !text.is_empty() {
            text.push('\n');
            if previous_y.is_some_and(|y: f32| line.y.is_finite() && line.y - y > 18.0) {
                text.push('\n');
            }
        }
        text.push_str(content);
        previous_y = line.y.is_finite().then_some(line.y);
    }
    text
}

fn pane_caption(ui: &mut egui::Ui, viewport: egui::Rect, text: &str, palette: Palette) {
    let rect = egui::Rect::from_min_size(
        viewport.left_bottom() + Vec2::new(0.0, 6.0),
        Vec2::new(viewport.width(), 16.0),
    );
    ui.put(
        rect,
        egui::Label::new(RichText::new(text).size(10.0).color(palette.muted)).truncate(),
    );
    ui.advance_cursor_after_rect(rect);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn observed_preview() -> PdfImportPreview {
        let mut preview = PdfImportPreview::new(
            "A very long screenplay filename that should truncate safely.pdf".into(),
        );
        preview.snapshot.apply(PdfImportEvent::PageStarted {
            index: 2,
            declared_rotation_degrees: 0,
            total: 56,
            width: 612.0,
            height: 792.0,
        });
        preview.snapshot.completed_pages = 2;
        preview.snapshot.apply(PdfImportEvent::Text {
            lines: &[
                PdfPreviewLine {
                    x: 90.0,
                    y: 100.0,
                    text: "A GUEST OPENS THE DOOR.".into(),
                },
                PdfPreviewLine {
                    x: 234.0,
                    y: 124.0,
                    text: "HOST".into(),
                },
                PdfPreviewLine {
                    x: 144.0,
                    y: 148.0,
                    text: "We were expecting you.".into(),
                },
            ],
            region: Some([0.2, 0.17, 0.7, 0.2]),
            completed: 6,
            total: 40,
            final_text: false,
        });
        preview
    }

    #[test]
    fn pdf_import_is_opaque_on_its_first_visible_frame_even_with_animations_enabled() {
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 2.0);
        let mut app = ScriptApp::without_document();
        app.set_theme_mode(&ctx, crate::ThemeMode::Light);
        let mut preview = observed_preview();
        // egui measures a new Area in an invisible sizing pass. Keep the clock
        // fixed so the first painted frame cannot rely on a fade having elapsed.
        let mut sizing = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1440.0, 950.0),
                )),
                time: Some(0.0),
                ..Default::default()
            },
            |ui| {
                app.ui(ui);
                app.show_pdf_import(ui.ctx(), &mut preview);
            },
        );
        sizing.textures_delta.clear();
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(1440.0, 950.0),
                )),
                time: Some(0.0),
                ..Default::default()
            },
            |ui| {
                app.ui(ui);
                app.show_pdf_import(ui.ctx(), &mut preview);
            },
        );
        output.textures_delta.clear();
        let window = app.control_rects["PDF Import Window"];
        fn solid_frame(shape: &egui::Shape, window: egui::Rect, color: Color32) -> bool {
            match shape {
                egui::Shape::Vec(shapes) => {
                    shapes.iter().any(|shape| solid_frame(shape, window, color))
                }
                egui::Shape::Rect(rect) => {
                    rect.fill == color
                        && rect.fill.a() == 255
                        && rect.rect.expand(2.0).contains_rect(window)
                }
                _ => false,
            }
        }
        assert!(
            output.shapes.iter().any(|shape| solid_frame(
                &shape.shape,
                window,
                app.palette().chrome
            )),
            "the modal background must be opaque before any fade animation can advance"
        );
    }

    #[test]
    fn pdf_import_preview_fits_large_and_compact_windows_and_can_cancel() {
        for size in [
            egui::vec2(1440.0, 950.0),
            egui::vec2(680.0, 780.0),
            egui::vec2(360.0, 560.0),
        ] {
            let ctx = egui::Context::default();
            ScriptApp::configure(&ctx, false);
            let mut app = ScriptApp::without_document();
            let mut preview = observed_preview();
            for frame in 0..3 {
                let mut output = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                        time: Some(frame as f64 * 0.1),
                        ..Default::default()
                    },
                    |ui| {
                        app.ui(ui);
                        assert!(!app.show_pdf_import(ui.ctx(), &mut preview));
                    },
                );
                output.textures_delta.clear();
            }
            let window = app.control_rects["PDF Import Window"];
            assert!(
                window.width() <= size.x && window.height() <= size.y,
                "{size:?}: {window:?}"
            );
            for key in ["PDF Page Preview", "Cancel PDF Import", "PDF Zoom In"] {
                assert!(
                    window.expand(1.0).contains_rect(app.control_rects[key]),
                    "{key}: {size:?}"
                );
            }
            if size.x >= 720.0 {
                assert!(app.control_rects.contains_key("PDF Extracted Text"));
            } else {
                assert!(app.control_rects.contains_key("PDF Text Tab"));
            }
            let mut output = ctx.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    events: vec![egui::Event::Key {
                        key: egui::Key::Escape,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                    ..Default::default()
                },
                |ui| {
                    assert!(app.show_pdf_import(ui.ctx(), &mut preview));
                },
            );
            output.textures_delta.clear();
        }
    }

    #[test]
    fn pdf_import_snapshots_reset_between_pages_and_bound_preview_memory() {
        let mut snapshot = PdfImportSnapshot::default();
        let pixels = vec![180; 2400 * 3200];
        snapshot.apply(PdfImportEvent::PageImage {
            pixels: &pixels,
            width: 2400,
            height: 3200,
            page_width: 612.0,
            page_height: 792.0,
        });
        let image = snapshot.image.as_ref().unwrap();
        assert_eq!(image.size, [1050, 1400]);
        assert_eq!(image.pixels.len(), 1050 * 1400);
        let lines = vec![PdfPreviewLine {
            text: "世界 ".repeat(25_000),
            x: 90.0,
            y: 100.0,
        }];
        snapshot.apply(PdfImportEvent::Text {
            lines: &lines,
            region: None,
            completed: 1,
            total: 1,
            final_text: true,
        });
        assert!(snapshot.truncated);
        assert!(!snapshot.text.is_empty() && snapshot.text.len() <= MAX_PREVIEW_TEXT);
        assert_eq!(snapshot.page_words, 25_000);
        snapshot.apply(PdfImportEvent::PageFinished);
        assert_eq!(snapshot.total_words, 25_000);
        snapshot.apply(PdfImportEvent::PageStarted {
            index: 1,
            declared_rotation_degrees: 0,
            total: 2,
            width: f32::NAN,
            height: 0.0,
        });
        assert!(snapshot.image.is_none() && snapshot.text.is_empty());
        assert_eq!(snapshot.page_size, [612.0, 792.0]);
        assert_eq!(snapshot.total_words, 25_000);
        assert!(snapshot.region.is_none());
    }
}
