//! Offscreen UI rendering for screenshots and verification without touching desktop focus.
use crate::{
    ScriptApp,
    theme::{Palette, ThemeMode},
};
use egui::{
    Align2, Color32, ColorImage, FontId, TextureId,
    epaint::{Primitive, Vertex},
};
use image::ImageEncoder as _;
use scrupulous_studio_doc::{Document, TitleAlignment, TitleField};
use scrupulous_studio_layout::{CHAR_WIDTH, FONT_SIZE, paginate, wrap};
use scrupulous_switcher::pdf::{PdfExportOptions, PdfPreview, RasterPdfMode, RasterPdfWriter};
use std::{collections::HashMap, path::Path};

pub fn render(app: &mut ScriptApp, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    render_sized(app, path, [1410, 861], false)
}
pub fn render_sized(
    app: &mut ScriptApp,
    path: &Path,
    size: [u32; 2],
    retina: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    render_sized_with_overlay(app, path, size, retina, |_, _| {})
}

/// Render application-owned overlays using the same fonts, textures and meshes as
/// the desktop, without opening a window or changing the user's desktop focus.
pub fn render_sized_with_overlay(
    app: &mut ScriptApp,
    path: &Path,
    size: [u32; 2],
    retina: bool,
    mut overlay: impl FnMut(&mut ScriptApp, &egui::Context),
) -> Result<(), Box<dyn std::error::Error>> {
    if !(320..=2560).contains(&size[0]) || !(360..=1600).contains(&size[1]) {
        return Err("Screenshot dimensions are out of range".into());
    }
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, app.dark);
    ctx.style_mut_of(ctx.theme(), |style| style.animation_time = 0.0);
    let mut textures: HashMap<TextureId, ColorImage> = HashMap::new();
    let mut output = None;
    let frames = if app.typewriter_active() && !app.typewriter_settings_open {
        60
    } else {
        5
    };
    for frame in 0..frames {
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(size[0] as f32, size[1] as f32),
            )),
            time: Some(frame as f64 / 60.0),
            ..Default::default()
        };
        raw.viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(2.0);
        let mut next = ctx.run_ui(raw, |ui| {
            app.ui(ui);
            overlay(app, ui.ctx());
        });
        apply_texture_deltas(&mut textures, &next.textures_delta);
        next.textures_delta.clear();
        output = Some(next);
    }
    let output = output.ok_or("UI produced no output")?;
    let image = rasterize(&ctx, output, &textures, size, 2, app.palette().canvas)?;
    let image = if retina {
        image
    } else {
        image::imageops::resize(
            &image,
            size[0],
            size[1],
            image::imageops::FilterType::Triangle,
        )
    };
    image.save(path)?;
    Ok(())
}

/// Render the Storage Bins workspace with numbered highlights for the user manual.
pub fn render_storage_bins_guide(
    app: &mut ScriptApp,
    path: &Path,
    size: [u32; 2],
    retina: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    render_sized_with_overlay(app, path, size, retina, |app, ctx| {
        let snippet = app
            .session
            .document
            .storage_bins
            .iter()
            .find(|bin| bin.kind == scrupulous_studio_doc::StorageBinKind::Snippet)
            .map(|bin| bin.id);
        let note = app
            .session
            .document
            .storage_bins
            .iter()
            .find(|bin| bin.kind == scrupulous_studio_doc::StorageBinKind::Note)
            .map(|bin| bin.id);
        let todo = app
            .session
            .document
            .storage_bins
            .iter()
            .find(|bin| bin.kind == scrupulous_studio_doc::StorageBinKind::Todo)
            .map(|bin| bin.id);
        let mut targets = vec![
            ("Storage Bins Filter Snippets".to_owned(), 1),
            ("Storage Bins Search".to_owned(), 2),
        ];
        if let Some(id) = snippet {
            targets.push((format!("Storage Bin {id} Insert Copy"), 3));
        }
        if let Some(id) = note {
            targets.push((format!("Storage Bin {id} Card"), 4));
        }
        if let Some(id) = todo {
            targets.push((format!("Storage Bin {id} Card"), 5));
        }
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Foreground,
            egui::Id::unique("storage-bins-guide-highlights"),
        ));
        let accent = app.palette().accent;
        for (key, number) in targets {
            let Some(rect) = app.control_rects.get(&key).copied() else {
                continue;
            };
            painter.rect_stroke(
                rect.expand(2.0),
                4,
                egui::Stroke::new(1.8, accent),
                egui::StrokeKind::Outside,
            );
            let badge = egui::pos2(rect.left() + 2.0, rect.top() + 2.0);
            painter.circle_filled(badge, 8.0, accent);
            painter.text(
                badge,
                egui::Align2::CENTER_CENTER,
                number.to_string(),
                egui::FontId::proportional(9.0),
                egui::Color32::WHITE,
            );
        }
    })
}

fn apply_texture_deltas(
    textures: &mut HashMap<TextureId, ColorImage>,
    deltas: &egui::TexturesDelta,
) {
    for (id, deltas) in &deltas.set {
        for delta in deltas {
            let egui::ImageData::Color(image) = &delta.image;
            if let Some([x, y]) = delta.pos {
                if let Some(tex) = textures.get_mut(id) {
                    let image_size = image.resolution();
                    let texture_size = tex.resolution();
                    for yy in 0..image_size[1] {
                        for xx in 0..image_size[0] {
                            if let (Some(dst), Some(src)) = (
                                tex.pixels_mut()
                                    .get_mut((y + yy) * texture_size[0] + x + xx),
                                image.pixels().get(yy * image_size[0] + xx),
                            ) {
                                *dst = *src;
                            }
                        }
                    }
                }
            } else {
                textures.insert(*id, (**image).clone());
            }
        }
    }
}

/// Render each paginated document page as a standalone PNG image.
pub fn render_document_png_pages(
    document: &Document,
) -> Result<Vec<Vec<u8>>, Box<dyn std::error::Error>> {
    render_document_png_pages_with_progress(document, |_, _| {})
}

/// Render each paginated document page as a standalone PNG image and report completed pages.
pub fn render_document_png_pages_with_progress(
    document: &Document,
    mut progress: impl FnMut(usize, usize),
) -> Result<Vec<Vec<u8>>, Box<dyn std::error::Error>> {
    let exported = scrupulous_switcher::typography::export_document(document)?;
    let document = exported.as_ref();
    let ctx = egui::Context::default();
    ScriptApp::configure(&ctx, false);
    // egui texture updates are incremental, so retain atlases across rendered pages.
    let mut textures = HashMap::new();
    let layout = paginate(document);
    let total_pages = layout.pages.len() + usize::from(document.include_title_page);
    let mut completed_pages = 0;
    let mut pages = Vec::with_capacity(total_pages);
    let paper_size = document.paper.size();
    if document.include_title_page {
        pages.push(render_png_page(
            &ctx,
            &mut textures,
            paper_size,
            |ctx, painter| {
                draw_title_page(ctx, painter, document, paper_size);
            },
        )?);
        completed_pages += 1;
        progress(completed_pages, total_pages);
    }
    for page in &layout.pages {
        pages.push(render_png_page(
            &ctx,
            &mut textures,
            (page.width, page.height),
            |_, painter| {
                draw_body_page(painter, document, page);
            },
        )?);
        completed_pages += 1;
        progress(completed_pages, total_pages);
    }
    Ok(pages)
}

/// Render an image-based PDF using the PDF export settings and page preview renderer.
pub fn render_image_based_pdf(
    document: &Document,
    options: &PdfExportOptions,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    render_raster_pdf(document, options, RasterPdfMode::ImageBased)
}

pub fn render_raster_pdf(
    document: &Document,
    options: &PdfExportOptions,
    mode: RasterPdfMode,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut export = RasterPdfExport::new(document, options, mode)?;
    while export.advance()? {}
    export.finish()
}

#[derive(Clone, Copy)]
pub enum RasterPdfProgress {
    Preparing,
    Pages { completed: usize, total: usize },
    Saving,
}

impl RasterPdfProgress {
    pub fn show(self, ctx: &egui::Context, mode: RasterPdfMode) {
        let (message, fraction) = match self {
            Self::Preparing => ("Preparing pages…".to_string(), 0.0),
            Self::Pages { completed, total } => (
                format!("Processed {completed} of {total} pages"),
                completed as f32 / total.max(1) as f32,
            ),
            Self::Saving => ("Saving PDF…".to_string(), 1.0),
        };
        egui::Window::new(format!("Exporting {}", mode.label()))
            .id(egui::Id::unique("raster-pdf-export-progress"))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.label(message);
                ui.add(
                    egui::ProgressBar::new(fraction)
                        .desired_width(260.0)
                        .show_percentage(),
                );
            });
    }
}

/// An offscreen export that renders and encodes a page on each call to `advance`.
pub struct RasterPdfExport {
    preview: PdfPreview,
    ctx: egui::Context,
    textures: HashMap<TextureId, ColorImage>,
    title_image: Option<egui::TextureHandle>,
    writer: RasterPdfWriter,
    options: PdfExportOptions,
    completed: usize,
    total: usize,
}

impl RasterPdfExport {
    pub fn new(
        document: &Document,
        options: &PdfExportOptions,
        mode: RasterPdfMode,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        if !mode.supports_document_kind(document.kind) {
            return Err(format!(
                "{} export is not supported for {} documents.",
                mode.label(),
                document.kind.label()
            )
            .into());
        }
        let preview = scrupulous_switcher::pdf::preview_with_options(document, options)?;
        let total = preview.pages.len() + usize::from(preview.include_title_page);
        let writer = RasterPdfWriter::new(&preview.document, total, mode)?;
        let ctx = egui::Context::default();
        ScriptApp::configure(&ctx, false);
        let title_image = preview
            .document
            .title_page
            .image
            .as_ref()
            .map(|source| {
                let rgba = image::load_from_memory(&source.png)?.to_rgba8();
                Ok::<_, image::ImageError>(ctx.load_texture(
                    "image-based-pdf-title-image",
                    ColorImage::from_rgba_unmultiplied(
                        [rgba.width() as usize, rgba.height() as usize],
                        rgba.as_raw(),
                    ),
                    egui::TextureOptions::LINEAR,
                ))
            })
            .transpose()?;
        Ok(Self {
            preview,
            ctx,
            textures: HashMap::new(),
            title_image,
            writer,
            options: options.clone(),
            completed: 0,
            total,
        })
    }

    pub fn progress(&self) -> RasterPdfProgress {
        if self.completed == self.total {
            RasterPdfProgress::Saving
        } else {
            RasterPdfProgress::Pages {
                completed: self.completed,
                total: self.total,
            }
        }
    }

    /// Returns `false` once all the pages have been rendered and encoded.
    pub fn advance(&mut self) -> Result<bool, Box<dyn std::error::Error>> {
        if self.completed == self.total {
            return Ok(false);
        }
        let index = self.completed;
        let title_offset = usize::from(self.preview.include_title_page);
        let page_size = if index < title_offset {
            self.preview.document.paper.size()
        } else {
            let page = &self.preview.pages[index - title_offset];
            (page.width, page.height)
        };
        let png = render_png_page(&self.ctx, &mut self.textures, page_size, |_, painter| {
            crate::pdf_export::paint_pdf_preview_page_for_export(
                painter,
                egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(page_size.0, page_size.1)),
                &self.preview,
                self.title_image.as_ref(),
                index,
                1.0,
                Palette::new(ThemeMode::Light),
            );
        })?;
        self.writer.add_page(&png)?;
        self.completed += 1;
        Ok(true)
    }

    pub fn finish(self) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        Ok(self.writer.finish_with_options(&self.options)?)
    }
}

fn render_png_page(
    ctx: &egui::Context,
    textures: &mut HashMap<TextureId, ColorImage>,
    page_size: (f32, f32),
    draw: impl FnOnce(&egui::Context, &egui::Painter),
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    const SCALE: u32 = 2;
    let width = page_size.0.ceil().max(1.0) as u32;
    let height = page_size.1.ceil().max(1.0) as u32;
    if width > 3_000 || height > 3_000 || u64::from(width) * u64::from(height) > 4_000_000 {
        return Err("Page dimensions exceed the PNG export limit".into());
    }
    let mut raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(width as f32, height as f32),
        )),
        ..Default::default()
    };
    raw.viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .native_pixels_per_point = Some(SCALE as f32);
    let mut draw = Some(draw);
    let mut output = ctx.run_ui(raw, |ui| {
        let rect =
            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(width as f32, height as f32));
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, Color32::WHITE);
        if let Some(draw) = draw.take() {
            draw(ui.ctx(), &painter);
        }
    });
    apply_texture_deltas(textures, &output.textures_delta);
    let free_textures = std::mem::take(&mut output.textures_delta.free);
    // We apply texture updates locally; discard the delta before egui's guard drops it.
    output.textures_delta.clear();
    let image = rasterize(
        ctx,
        output,
        textures,
        [width, height],
        SCALE,
        Color32::WHITE,
    )?;
    for texture in free_textures {
        textures.remove(&texture);
    }
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png).write_image(
        image.as_raw(),
        image.width(),
        image.height(),
        image::ExtendedColorType::Rgba8,
    )?;
    Ok(png)
}

fn draw_body_page(
    painter: &egui::Painter,
    document: &Document,
    page: &scrupulous_studio_layout::Page,
) {
    if document.revision_settings.pdf_page_colors
        && let Some(revision) = page
            .revision
            .and_then(|id| document.revisions.iter().find(|revision| revision.id == id))
    {
        painter.rect_filled(
            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(page.width, page.height)),
            0.0,
            Color32::from_rgb(revision.color.0, revision.color.1, revision.color.2),
        );
    }
    let page_scene_number = page.lines.iter().find_map(|line| {
        document
            .paragraphs
            .iter()
            .find(|paragraph| {
                paragraph.id == line.paragraph
                    && paragraph.kind == scrupulous_studio_doc::Element::SceneHeading
            })
            .and_then(|paragraph| paragraph.scene_number.as_deref())
    });
    let header_first_page = page.number == 1;
    if document.header_footer.show_header
        && (!header_first_page || document.header_footer.header_first_page)
    {
        draw_header_or_footer(
            painter,
            document,
            page,
            document.running_header_template(),
            45.0,
            if document.kind.is_novel() {
                108.0
            } else {
                54.0
            },
            page_scene_number,
        );
    }
    if document.header_footer.show_footer
        && (!header_first_page || document.header_footer.footer_first_page)
    {
        draw_header_or_footer(
            painter,
            document,
            page,
            &document.header_footer.footer,
            page.height - 45.0,
            54.0,
            page_scene_number,
        );
    }
    for line in &page.lines {
        let font_size = if line.font_size > 0.0 {
            line.font_size
        } else {
            FONT_SIZE
        };
        let character_width = CHAR_WIDTH * font_size / FONT_SIZE;
        if line.runs.is_empty() {
            if !line.text.is_empty() {
                painter.text(
                    egui::pos2(line.x, line.y + 1.0),
                    Align2::LEFT_TOP,
                    &line.text,
                    document_font(document, font_size, &line.style),
                    Color32::BLACK,
                );
            }
        } else {
            let mut x = line.x;
            for run in &line.runs {
                let revision = run
                    .revision
                    .and_then(|id| document.revisions.iter().find(|revision| revision.id == id));
                let mut style = run.style.unwrap_or(line.style);
                if let Some(revision) = revision {
                    style.bold |= revision.style.bold;
                    style.italic |= revision.style.italic;
                    style.underline |= revision.style.underline;
                    style.strikethrough |= revision.style.strikethrough;
                }
                let color = revision
                    .and_then(|revision| revision.text_color)
                    .map_or(Color32::BLACK, |color| {
                        Color32::from_rgb(color.0, color.1, color.2)
                    });
                painter.text(
                    egui::pos2(x, line.y + 1.0),
                    Align2::LEFT_TOP,
                    &run.text,
                    document_font(document, font_size, &style),
                    color,
                );
                let width = run.text.chars().count() as f32 * character_width;
                draw_text_marks(painter, x, line.y, width, font_size, style, color);
                x += width;
            }
        }
        if line.runs.is_empty() {
            draw_text_marks(
                painter,
                line.x,
                line.y,
                line.text.chars().count() as f32 * character_width,
                font_size,
                line.style,
                Color32::BLACK,
            );
        }
        if let Some(id) = line.revision {
            let mark = document
                .revisions
                .iter()
                .find(|revision| revision.id == id)
                .map_or("*", |revision| revision.mark.as_str());
            painter.text(
                egui::pos2(
                    document.revision_settings.mark_location * 72.0,
                    line.y + 1.0,
                ),
                Align2::LEFT_TOP,
                mark,
                document_font(document, FONT_SIZE, &Default::default()),
                Color32::BLACK,
            );
        }
    }
}

fn draw_header_or_footer(
    painter: &egui::Painter,
    document: &Document,
    page: &scrupulous_studio_layout::Page,
    template: &str,
    baseline: f32,
    left_margin: f32,
    page_scene_number: Option<&str>,
) {
    if template.trim().is_empty() {
        return;
    }
    let parts = template.split('\t').collect::<Vec<_>>();
    let (left, center, right) = match parts.as_slice() {
        [single] => {
            if single.contains("{{Page") {
                ("", "", *single)
            } else {
                (*single, "", "")
            }
        }
        [first, second] if second.contains("{{Page") => (*first, "", *second),
        [first, second] => (*first, *second, ""),
        [left, center, right] => (*left, *center, *right),
        [first, rest @ ..] => (
            *first,
            if rest.len() >= 2 {
                rest[rest.len() / 2]
            } else {
                ""
            },
            rest.last().copied().unwrap_or(""),
        ),
        [] => ("", "", ""),
    };
    let values = [left, center, right]
        .map(|text| expand_page_tokens(text, document, page, page_scene_number));
    let right_margin = page.width
        - if document.kind.is_novel() {
            108.0
        } else {
            72.0
        };
    for (index, text) in values.into_iter().enumerate() {
        if text.trim().is_empty() {
            continue;
        }
        let text_width = if document.kind.is_novel() {
            scrupulous_studio_layout::book_text_width(
                document,
                &text,
                FONT_SIZE,
                Default::default(),
            )
        } else {
            text.chars().count() as f32 * CHAR_WIDTH
        };
        let x = match index {
            0 => left_margin,
            1 => (page.width - text_width) * 0.5,
            _ => right_margin - text_width,
        };
        painter.text(
            egui::pos2(x, baseline - 9.0),
            Align2::LEFT_TOP,
            text,
            document_font(document, FONT_SIZE, &Default::default()),
            Color32::BLACK,
        );
    }
}

pub(crate) fn expand_page_tokens(
    template: &str,
    document: &Document,
    page: &scrupulous_studio_layout::Page,
    page_scene_number: Option<&str>,
) -> String {
    let mut text = template.replace("{{Chapter}}", &page.chapter);
    for token in ["{{Page}}", "{{Page #}}", "{{Label}}"] {
        text = text.replace(token, &page.label);
    }
    let title = document.title_page.title.trim();
    for token in ["{{Title}}", "{{File Name}}", "{{FileName}}"] {
        text = text.replace(token, title);
    }
    text = text.replace("{{Author}}", document.title_page.author.trim());
    let academic_name = document
        .paragraphs
        .iter()
        .find(|paragraph| document.element_name(paragraph) == "MLA Name")
        .map(|paragraph| paragraph.text.trim())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| document.title_page.author.trim());
    let last_name = academic_name.split_whitespace().last().unwrap_or("");
    text = text.replace("{{Last Name}}", last_name);
    let date = document.title_page.draft_date.trim();
    text = text
        .replace("{{Date}}", date)
        .replace("{{Last Revised}}", date);
    text = text.replace("{{Scene}}", page_scene_number.unwrap_or(""));
    let active_revision = document
        .active_revision
        .and_then(|id| document.revisions.iter().find(|revision| revision.id == id))
        .map(|revision| revision.label())
        .unwrap_or_default();
    text = text
        .replace("{{Active Revision}}", &active_revision)
        .replace("{{Draft}}", &active_revision);
    let collated_revision = page
        .revision
        .and_then(|id| document.revisions.iter().find(|revision| revision.id == id))
        .map(|revision| revision.label())
        .unwrap_or_else(|| active_revision.clone());
    text.replace("{{Collated Revisions}}", &collated_revision)
}

fn draw_text_marks(
    painter: &egui::Painter,
    x: f32,
    y: f32,
    width: f32,
    font_size: f32,
    style: scrupulous_studio_doc::TextStyle,
    color: Color32,
) {
    if style.underline {
        let mark_y = y + font_size * 11.5 / FONT_SIZE;
        painter.line_segment(
            [egui::pos2(x, mark_y), egui::pos2(x + width, mark_y)],
            egui::Stroke::new(0.5, color),
        );
    }
    if style.strikethrough {
        let mark_y = y + font_size * 5.5 / FONT_SIZE;
        painter.line_segment(
            [egui::pos2(x, mark_y), egui::pos2(x + width, mark_y)],
            egui::Stroke::new(0.5, color),
        );
    }
}

fn document_font(
    document: &Document,
    size: f32,
    style: &scrupulous_studio_doc::TextStyle,
) -> FontId {
    crate::document_font(document, size, style)
}

fn draw_title_page(
    ctx: &egui::Context,
    painter: &egui::Painter,
    document: &Document,
    page_size: (f32, f32),
) {
    let (width, height) = page_size;
    if let Some(image) = &document.title_page.image
        && let Ok(png) = crate::title_page::title_image_png(image, 2048)
        && let Ok(decoded) = image::load_from_memory(&png)
    {
        let rgba = decoded.to_rgba8();
        let texture = ctx.load_texture(
            "png-export-title-image",
            ColorImage::from_rgba_unmultiplied(
                [rgba.width() as usize, rgba.height() as usize],
                rgba.as_raw(),
            ),
            egui::TextureOptions::LINEAR,
        );
        let (x, y, image_width, image_height) =
            image.layout((width, height), (rgba.width() as f32, rgba.height() as f32));
        let rect =
            egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(image_width, image_height));
        painter.image(
            texture.id(),
            rect,
            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    for field in TitleField::ALL {
        let text = document.title_page.text(field);
        if text.is_empty() {
            continue;
        }
        let format = document.title_page.format(field);
        let text = if format.uppercase {
            text.to_uppercase()
        } else {
            text.to_owned()
        };
        let lines = wrap(&text, ((width - 144.0) / CHAR_WIDTH).max(1.0) as usize);
        let font = document_font(document, FONT_SIZE, &format.style);
        let mut y = height * field.position() - 10.0;
        for line in &lines {
            let line_width = line.chars().count() as f32 * CHAR_WIDTH;
            let x = match format.alignment {
                TitleAlignment::Left | TitleAlignment::Justify => 72.0,
                TitleAlignment::Center => (width - line_width) * 0.5,
                TitleAlignment::Right => width - 72.0 - line_width,
            };
            painter.text(
                egui::pos2(x, y),
                Align2::LEFT_TOP,
                line,
                font.clone(),
                Color32::BLACK,
            );
            draw_text_marks(
                painter,
                x,
                y,
                line_width,
                FONT_SIZE,
                format.style,
                Color32::BLACK,
            );
            if format.strikethrough {
                draw_text_marks(
                    painter,
                    x,
                    y,
                    line_width,
                    FONT_SIZE,
                    scrupulous_studio_doc::TextStyle {
                        strikethrough: true,
                        ..Default::default()
                    },
                    Color32::BLACK,
                );
            }
            y += 12.0;
        }
    }
}

fn rasterize(
    ctx: &egui::Context,
    output: egui::FullOutput,
    textures: &HashMap<TextureId, ColorImage>,
    size: [u32; 2],
    scale: u32,
    background: Color32,
) -> Result<image::RgbaImage, Box<dyn std::error::Error>> {
    let scale = scale as f32;
    let raster_width = size[0] as usize * scale as usize;
    let raster_height = size[1] as usize * scale as usize;
    let mut pixels = vec![0_u8; raster_width * raster_height * 4];
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.copy_from_slice(&background.to_array());
    }
    for clipped in ctx.tessellate(output.shapes, output.pixels_per_point) {
        let Primitive::Mesh(mesh) = clipped.primitive else {
            continue;
        };
        let Some(texture) = textures.get(&mesh.texture_id) else {
            continue;
        };
        for tri in mesh.indices.as_chunks::<3>().0 {
            let (Some(a), Some(b), Some(c)) = (
                mesh.vertices.get(tri[0] as usize),
                mesh.vertices.get(tri[1] as usize),
                mesh.vertices.get(tri[2] as usize),
            ) else {
                continue;
            };
            let a = scaled(*a, scale);
            let mut b = scaled(*b, scale);
            let mut c = scaled(*c, scale);
            let mut area = edge(a.pos, b.pos)(c.pos);
            if area.abs() < 0.001 {
                continue;
            }
            if area < 0.0 {
                std::mem::swap(&mut b, &mut c);
                area = -area;
            }
            // Match GPU rasterization so adjacent triangles blend a shared pixel only once.
            let weight = |from: egui::Pos2, to: egui::Pos2| {
                let owns_edge = to.y < from.y || (to.y == from.y && to.x > from.x);
                let distance = edge(from, to);
                move |point| {
                    let d = distance(point);
                    (d > 0.0 || (d == 0.0 && owns_edge)).then_some((d / area) as f32)
                }
            };
            let weight_a = weight(b.pos, c.pos);
            let weight_b = weight(c.pos, a.pos);
            let weight_c = weight(a.pos, b.pos);
            let min_x = a
                .pos
                .x
                .min(b.pos.x)
                .min(c.pos.x)
                .max(clipped.clip_rect.left() * scale)
                .floor()
                .max(0.0) as usize;
            let min_y = a
                .pos
                .y
                .min(b.pos.y)
                .min(c.pos.y)
                .max(clipped.clip_rect.top() * scale)
                .floor()
                .max(0.0) as usize;
            let max_x = a
                .pos
                .x
                .max(b.pos.x)
                .max(c.pos.x)
                .min(clipped.clip_rect.right() * scale)
                .ceil()
                .max(0.0)
                .min(raster_width as f32) as usize;
            let max_y = a
                .pos
                .y
                .max(b.pos.y)
                .max(c.pos.y)
                .min(clipped.clip_rect.bottom() * scale)
                .ceil()
                .max(0.0)
                .min(raster_height as f32) as usize;
            for y in min_y..max_y {
                for x in min_x..max_x {
                    let point = egui::pos2(x as f32 + 0.5, y as f32 + 0.5);
                    let (Some(wa), Some(wb), Some(wc)) =
                        (weight_a(point), weight_b(point), weight_c(point))
                    else {
                        continue;
                    };
                    let uv = a.uv.to_vec2() * wa + b.uv.to_vec2() * wb + c.uv.to_vec2() * wc;
                    let sample = sample(texture, uv);
                    let ac = a.color.to_array();
                    let bc = b.color.to_array();
                    let cc = c.color.to_array();
                    let mut src = [0.0; 4];
                    for channel in 0..4 {
                        src[channel] = (ac[channel] as f32 * wa
                            + bc[channel] as f32 * wb
                            + cc[channel] as f32 * wc)
                            * sample[channel]
                            / 255.0;
                    }
                    if let Some(dst) =
                        pixels.get_mut((y * raster_width + x) * 4..(y * raster_width + x) * 4 + 4)
                    {
                        for channel in 0..3 {
                            dst[channel] = (src[channel]
                                + dst[channel] as f32 * (1.0 - src[3] / 255.0))
                                .clamp(0.0, 255.0) as u8;
                        }
                    }
                }
            }
        }
    }
    image::RgbaImage::from_raw(raster_width as u32, raster_height as u32, pixels)
        .ok_or_else(|| "Invalid screenshot buffer".into())
}
fn scaled(mut v: Vertex, s: f32) -> Vertex {
    v.pos *= s;
    v
}
fn edge(a: egui::Pos2, b: egui::Pos2) -> impl Fn(egui::Pos2) -> f64 {
    let [ax, ay, bx, by] = [a.x, a.y, b.x, b.y].map(f64::from);
    // Reversing an edge negates these coefficients, even at subpixel coordinates.
    let (x, y, offset) = (ay - by, bx - ax, ax * by - bx * ay);
    move |point| x * f64::from(point.x) + y * f64::from(point.y) + offset
}
fn sample(image: &ColorImage, uv: egui::Vec2) -> [f32; 4] {
    let [w, h] = image.resolution();
    if w == 0 || h == 0 {
        return [255.0, 255.0, 255.0, 255.0];
    }
    let u = uv.x.rem_euclid(1.0) * w as f32;
    let v = uv.y.rem_euclid(1.0) * h as f32;
    let x0 = (u.floor() as usize) % w;
    let y0 = (v.floor() as usize) % h;
    let x1 = (x0 + 1) % w;
    let y1 = (y0 + 1) % h;
    let fx = u - u.floor();
    let fy = v - v.floor();
    let mut out = [0.0; 4];
    for (x, y, weight) in [
        (x0, y0, (1.0 - fx) * (1.0 - fy)),
        (x1, y0, fx * (1.0 - fy)),
        (x0, y1, (1.0 - fx) * fy),
        (x1, y1, fx * fy),
    ] {
        let pixel = image
            .pixels()
            .get(y * w + x)
            .copied()
            .unwrap_or(Color32::WHITE)
            .to_array();
        for n in 0..4 {
            out[n] += pixel[n] as f32 * weight;
        }
    }
    out
}
