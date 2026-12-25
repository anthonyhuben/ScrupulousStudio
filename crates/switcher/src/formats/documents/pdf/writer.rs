use crate::{Error, Result};
use krilla::{
    color::rgb,
    destination::XyzDestination,
    geom::{PathBuilder, Point, Size, Transform},
    image::Image,
    metadata::{DateTime, Metadata},
    num::NormalizedF32,
    outline::{Outline, OutlineNode},
    page::PageSettings,
    paint::{Fill, Stroke},
    text::{Font, Tag, TextDirection},
};
use rand::{RngExt, SeedableRng, rngs::StdRng};
use rustybuzz::{UnicodeBuffer, Variation};
use scrupulous_studio_doc::{
    DisplayFontWeights, Document, Element, NovelFont, ScreenplayFont, TitleAlignment, TitleField,
};
use scrupulous_studio_layout::{
    CHAR_WIDTH, FONT_SIZE, Page, PrintSettings, character_width, paginate_with_metrics, wrap,
};
use std::sync::Arc;
use ttf_parser::OutlineBuilder;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;
use write_fonts::{
    FontBuilder,
    from_obj::ToOwnedTable,
    read::{FontRef, TableProvider, types::NameId},
    tables::{name::Name, os2::Os2},
};

#[cfg(test)]
use super::anti_ai;
use super::{
    PdfExportOptions, WatermarkLayer, WatermarkOptions, WatermarkOrientation, WatermarkPages,
    WatermarkPosition, apply_pdf_password,
};
#[cfg(test)]
use super::{RasterPdfMode, write_image_based, write_raster_pdf};
#[cfg(test)]
use scrupulous_studio_doc::Paper;

/// A page-layout preview of the same transformed document used by PDF export.
/// The UI can render these pages without implementing its own pagination rules.
#[derive(Clone, Debug)]
pub struct PdfPreview {
    pub document: Document,
    pub pages: Vec<scrupulous_studio_layout::Page>,
    pub include_title_page: bool,
    pub colored_pages: bool,
    pub watermark: Option<WatermarkOptions>,
    noise_seed: u64,
    print_settings: PrintSettings,
    running_pages: Vec<RunningPage>,
}

/// A randomized watermark texture at a specific page position, for PDF and raster previews.
#[derive(Clone, Debug)]
pub struct WatermarkNoiseStamp {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub center_x: f32,
    pub center_y: f32,
    pub angle: f32,
    pub pixel_width: u32,
    pub pixel_height: u32,
    pub rgba: Arc<Vec<u8>>,
    image: Image,
}

impl PdfPreview {
    /// Running text with the same positions and token expansion as the PDF.
    pub fn running_text(&self, page: &Page) -> Vec<RunningTextLine> {
        let Some(context) = page
            .number
            .checked_sub(1)
            .and_then(|index| self.running_pages.get(index))
        else {
            return Vec::new();
        };
        running_text(
            &self.document,
            page,
            self.print_settings,
            first_scene(&self.document, page),
            context,
            self.pages.len() + usize::from(self.include_title_page),
        )
    }
}

#[derive(Debug, PartialEq)]
pub struct RunningTextLine {
    pub text: String,
    pub x: f32,
    pub baseline: f32,
}

pub fn write(d: &Document) -> Result<Vec<u8>> {
    write_with_options(d, &PdfExportOptions::default())
}

/// A printable PDF containing just the title page.
pub fn write_title_page(d: &Document) -> Result<Vec<u8>> {
    let mut opts = PdfExportOptions::default();
    opts.include_title_page = Some(true);
    opts.include_bookmarks = false;
    write_mode(d, true, &opts)
}

/// Export PDF with customized options.
pub fn write_with_options(d: &Document, options: &PdfExportOptions) -> Result<Vec<u8>> {
    write_mode(d, false, options)
}

/// Generate multiple personalized, watermarked distribution copies of a screenplay PDF.
///
/// Returns a list of `(recipient_name, pdf_bytes)` pairs.
pub fn write_distribution_copies(
    d: &Document,
    base_options: &PdfExportOptions,
    recipients: &[&str],
) -> Result<Vec<(String, Vec<u8>)>> {
    let mut results = Vec::with_capacity(recipients.len());
    for &recipient in recipients {
        let mut opts = base_options.clone();
        let mut wm = opts.watermark_options.unwrap_or_else(|| {
            let text = opts
                .watermark
                .clone()
                .unwrap_or_else(|| "CONFIDENTIAL - {{Recipient}}".into());
            WatermarkOptions {
                text,
                opacity: opts.watermark_opacity,
                ..Default::default()
            }
        });
        wm.recipient = Some(recipient.to_string());
        opts.watermark_options = Some(wm);
        opts.watermark = None;
        let pdf_bytes = write_with_options(d, &opts)?;
        results.push((recipient.to_string(), pdf_bytes));
    }
    Ok(results)
}

fn parse_date_for_metadata(s: &str) -> DateTime {
    for word in s.split(|c: char| !c.is_ascii_digit()) {
        if word.len() == 4 {
            if let Ok(y) = word.parse::<u16>() {
                if (1900..=2100).contains(&y) {
                    return DateTime::new(y);
                }
            }
        }
    }
    DateTime::new(2026)
}

fn expand_tokens(
    template: &str,
    d: &Document,
    _page_num: usize,
    page_label: &str,
    page_revision: Option<scrupulous_studio_doc::Id>,
    page_scene: Option<&str>,
    recipient: Option<&str>,
) -> String {
    let mut result = template.to_string();
    result = result.replace("{{Page}}", page_label);
    result = result.replace("{{Page #}}", page_label);
    result = result.replace("{{Label}}", page_label);

    let title_str = d.title_page.title.trim();
    result = result.replace("{{Title}}", title_str);
    result = result.replace("{{File Name}}", title_str);
    result = result.replace("{{FileName}}", title_str);

    let author_str = d.title_page.author.trim();
    result = result.replace("{{Author}}", author_str);
    let academic_name = d
        .paragraphs
        .iter()
        .find(|paragraph| d.element_name(paragraph) == "MLA Name")
        .map(|paragraph| paragraph.text.trim())
        .filter(|name| !name.is_empty())
        .unwrap_or(author_str);
    let last_name = academic_name.split_whitespace().last().unwrap_or("");
    result = result.replace("{{Last Name}}", last_name);

    let date_str = if !d.title_page.draft_date.trim().is_empty() {
        d.title_page.draft_date.trim()
    } else {
        ""
    };
    result = result.replace("{{Date}}", date_str);
    result = result.replace("{{Last Revised}}", date_str);

    result = result.replace("{{Scene}}", page_scene.unwrap_or(""));

    let active_rev_label = d
        .active_revision
        .and_then(|id| d.revisions.iter().find(|r| r.id == id))
        .map(|r| r.label())
        .unwrap_or_default();
    result = result.replace("{{Active Revision}}", &active_rev_label);
    result = result.replace("{{Draft}}", &active_rev_label);

    // A collated revision label belongs only to pages that actually carry that revision.
    // Falling back to the active set incorrectly stamped every clean page "Red".
    let collated_label = page_revision
        .and_then(|id| d.revisions.iter().find(|r| r.id == id))
        .map(|r| r.label())
        .unwrap_or_default();
    result = result.replace("{{Collated Revisions}}", &collated_label);

    if let Some(r) = recipient {
        result = result.replace("{{Recipient}}", r);
    } else {
        result = result.replace("{{Recipient}}", "");
    }

    crate::typography::smart_apostrophes(&result, d.writer_preferences.smart_quotes).into_owned()
}

fn first_scene<'a>(doc: &'a Document, page: &Page) -> Option<&'a str> {
    page.lines.iter().find_map(|line| {
        doc.paragraphs
            .iter()
            .find(|p| p.id == line.paragraph && p.kind == Element::SceneHeading)
            .and_then(|p| p.scene_number.as_deref())
    })
}

#[derive(Clone, Debug)]
struct RunningPage {
    settings: scrupulous_studio_doc::HeaderFooterSettings,
    section: String,
}

fn running_pages(doc: &Document, pages: &mut [Page]) -> Vec<RunningPage> {
    let mut first_page = std::collections::HashMap::new();
    for (index, page) in pages.iter().enumerate() {
        for line in page
            .lines
            .iter()
            .filter(|line| !line.generated && !line.text.is_empty())
        {
            first_page.entry(line.paragraph).or_insert(index);
        }
    }
    let mut events = vec![Vec::new(); pages.len()];
    let mut next_page = pages.len();
    for paragraph in doc.paragraphs.iter().rev() {
        if let Some(&page) = first_page.get(&paragraph.id) {
            next_page = page;
        }
        if let Some(events) = events.get_mut(next_page)
            && (paragraph.has_markup_directive() || paragraph.markup_heading_level.is_some())
        {
            events.push(paragraph);
        }
    }
    let mut settings = doc.header_footer.clone();
    settings.header = doc.running_header_template().to_owned();
    let mut section = String::new();
    let mut next_label: Option<i64> = None;
    let mut fixed_label: Option<String> = None;
    let mut contexts = Vec::with_capacity(pages.len());
    for (page, events) in pages.iter_mut().zip(events) {
        for paragraph in events.into_iter().rev() {
            if paragraph.markup_heading_level.is_some() {
                let title = scrupulous_studio_doc::markup::heading(&paragraph.text)
                    .map_or(paragraph.text.as_str(), |(_, title)| title);
                section = scrupulous_studio_doc::emphasis::display_chars(
                    title,
                    doc.writer_preferences.markup,
                )
                .into_iter()
                .map(|item| item.character)
                .collect();
            } else if let Some((name, value)) =
                scrupulous_studio_doc::markup::directive(&paragraph.text)
            {
                if name.eq_ignore_ascii_case("PAGENUMBER") && !value.is_empty() {
                    if let Ok(number) = value.parse::<i64>() {
                        next_label = Some(number);
                        fixed_label = None;
                    } else {
                        next_label = None;
                        fixed_label = Some(value.to_owned());
                    }
                } else {
                    crate::highland::apply_directive(&mut settings, &paragraph.text);
                }
            }
        }
        if let Some(number) = &mut next_label {
            page.label = number.to_string();
            *number = number.saturating_add(1);
        }
        if let Some(label) = &fixed_label {
            page.label.clone_from(label);
        }
        contexts.push(RunningPage {
            settings: settings.clone(),
            section: section.clone(),
        });
    }
    contexts
}

fn running_text(
    doc: &Document,
    page: &Page,
    settings: PrintSettings,
    page_scene: Option<&str>,
    context: &RunningPage,
    page_count: usize,
) -> Vec<RunningTextLine> {
    if !doc.writer_preferences.markup.running_text {
        return Vec::new();
    }
    let hf = &context.settings;
    let mut lines = Vec::new();
    for (visible, template, metrics, is_footer) in [
        (
            hf.show_header && (page.number > 1 || hf.header_first_page),
            &hf.header,
            settings.header,
            false,
        ),
        (
            hf.show_footer && (page.number > 1 || hf.footer_first_page),
            &hf.footer,
            settings.footer,
            true,
        ),
    ] {
        if !visible || template.trim().is_empty() {
            continue;
        }
        // The template uses tabs to identify the left, centered and right zones.
        let parts: Vec<_> = template.split('\t').collect();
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
        let screenplay = doc.kind.is_screenplay();
        let inset = metrics.margin.unwrap_or(36.0) + 9.0;
        let baseline = if is_footer {
            page.height - inset
        } else {
            inset
        };
        let right_indent = metrics.right.map(|value| {
            if value < 0.0 {
                page.width + value
            } else {
                value
            }
        });
        let left_x = metrics.left.unwrap_or(if screenplay { 90.0 } else { 54.0 });
        let right_x = metrics.right_tab.or(right_indent).unwrap_or(
            page.width
                - if screenplay {
                    90.0
                } else if doc.kind.is_novel() {
                    108.0
                } else {
                    72.0
                },
        );
        for (template, anchor, align) in [
            (left, left_x, 0.0),
            (center, metrics.center_tab.unwrap_or(page.width * 0.5), 0.5),
            (right, right_x, 1.0),
        ] {
            let template = template
                .replace("{{Pages}}", &page_count.to_string())
                .replace("{{Section}}", &context.section)
                .replace("{{Chapter}}", &page.chapter);
            let text = expand_tokens(
                &template,
                doc,
                page.number,
                &page.label,
                page.revision,
                page_scene,
                None,
            );
            for (row, text) in text
                .lines()
                .enumerate()
                .filter(|(_, text)| !text.trim().is_empty())
            {
                let x = anchor - align * pdf_text_width(doc, text, FONT_SIZE);
                lines.push(RunningTextLine {
                    text: text.to_owned(),
                    x: if screenplay { x.round() } else { x },
                    baseline: baseline + row as f32 * FONT_SIZE,
                });
            }
        }
    }
    lines
}

fn pdf_text_width(doc: &Document, text: &str, font_size: f32) -> f32 {
    if doc.kind.is_screenplay() {
        UnicodeWidthStr::width(text) as f32 * character_width(doc, font_size)
    } else if doc.kind.is_novel() {
        scrupulous_studio_layout::book_text_width(doc, text, font_size, Default::default())
    } else {
        text.graphemes(true)
            .map(|grapheme| {
                if crate::noto_emoji::png_for_emoji(grapheme).is_ok_and(|image| image.is_some()) {
                    UnicodeWidthStr::width(grapheme).max(1) as f32
                } else {
                    grapheme.chars().count() as f32
                }
            })
            .sum::<f32>()
            * CHAR_WIDTH
            * font_size
            / FONT_SIZE
    }
}

fn draw_document_text(
    surface: &mut krilla::surface::Surface<'_>,
    doc: &Document,
    at: Point,
    face: Font,
    font_size: f32,
    text: &str,
) -> Result<()> {
    let mut cursor_x = at.x;
    let mut text_chunk = String::new();
    for grapheme in text.graphemes(true) {
        let Some(png) = crate::noto_emoji::png_for_emoji(grapheme)? else {
            text_chunk.push_str(grapheme);
            continue;
        };

        if !text_chunk.is_empty() {
            draw_plain_document_text(
                surface,
                doc,
                Point::from_xy(cursor_x, at.y),
                face.clone(),
                font_size,
                &text_chunk,
            );
            cursor_x += pdf_text_width(doc, &text_chunk, font_size);
            text_chunk.clear();
        }

        let advance = pdf_text_width(doc, grapheme, font_size);
        let image_size = font_size.max(4.0);
        let image = Image::from_png(png.as_ref().to_vec().into(), true).map_err(Error::Invalid)?;
        let size = Size::from_wh(image_size, image_size)
            .ok_or_else(|| Error::Invalid("Invalid Noto emoji image size".into()))?;
        surface.push_transform(&Transform::from_translate(
            cursor_x + (advance - image_size) * 0.5,
            at.y - image_size * 0.88,
        ));
        surface.draw_image(image, size);
        surface.pop();
        cursor_x += advance;
    }

    if !text_chunk.is_empty() {
        draw_plain_document_text(
            surface,
            doc,
            Point::from_xy(cursor_x, at.y),
            face,
            font_size,
            &text_chunk,
        );
    }
    Ok(())
}

fn draw_plain_document_text(
    surface: &mut krilla::surface::Surface<'_>,
    doc: &Document,
    at: Point,
    face: Font,
    font_size: f32,
    text: &str,
) {
    if doc.kind.is_screenplay() {
        // Scrupulous Screenplay's embedded advance is 614 font units per 1024-unit em.
        // Keep the type size and use the same horizontal grid as pagination.
        let scale = character_width(doc, FONT_SIZE) / (FONT_SIZE * 614.0 / 1024.0);
        surface.push_transform(&Transform::from_row(scale, 0.0, 0.0, 1.0, at.x, at.y));
        surface.draw_text(
            Point::from_xy(0.0, 0.0),
            face,
            font_size,
            text,
            false,
            TextDirection::Auto,
        );
        surface.pop();
    } else {
        surface.draw_text(at, face, font_size, text, false, TextDirection::Auto);
    }
}

fn watermark_angle(orientation: WatermarkOrientation) -> f32 {
    match orientation {
        WatermarkOrientation::DiagonalDescending => -35.0,
        WatermarkOrientation::DiagonalAscending => 35.0,
        WatermarkOrientation::Horizontal => 0.0,
        WatermarkOrientation::Vertical => -90.0,
        WatermarkOrientation::Custom(angle) => angle,
    }
}

fn watermark_font_size(
    options: &WatermarkOptions,
    lines: &[&str],
    document: &Document,
    page_width: f32,
) -> f32 {
    if let Some(font_size) = options.font_size {
        return font_size.max(6.0);
    }
    if options.position == WatermarkPosition::Tiled {
        return 18.0;
    }
    let max_width = lines
        .iter()
        .map(|line| pdf_text_width(document, line, FONT_SIZE))
        .fold(0.0_f32, f32::max);
    let target_width = (page_width * 0.78).min(500.0);
    if max_width <= 0.0 {
        54.0
    } else {
        (target_width * FONT_SIZE / max_width).clamp(18.0, 54.0)
    }
}

fn watermark_block_positions(
    position: WatermarkPosition,
    lines: &[&str],
    document: &Document,
    font_size: f32,
    page_width: f32,
    page_height: f32,
) -> Vec<(f32, f32)> {
    match position {
        WatermarkPosition::Tiled => {
            let mut positions = Vec::new();
            let mut row = 0;
            let mut y = -60.0;
            while y < page_height + 120.0 {
                let offset_x = if row % 2 == 1 { 120.0 } else { 0.0 };
                let mut x = -60.0 + offset_x;
                while x < page_width + 120.0 {
                    positions.push((x, y));
                    x += 240.0;
                }
                y += 150.0;
                row += 1;
            }
            positions
        }
        WatermarkPosition::Center => vec![(page_width * 0.5, page_height * 0.5)],
        WatermarkPosition::Top => vec![(page_width * 0.5, page_height * 0.22)],
        WatermarkPosition::Bottom => vec![(page_width * 0.5, page_height * 0.78)],
        WatermarkPosition::LowerRight => {
            let max_width = lines
                .iter()
                .map(|line| pdf_text_width(document, line, font_size))
                .fold(0.0_f32, f32::max);
            vec![(
                (page_width - 72.0 - max_width * 0.5).max(24.0),
                page_height - 72.0,
            )]
        }
        WatermarkPosition::Triple => vec![
            (page_width * 0.5, page_height * 0.25),
            (page_width * 0.5, page_height * 0.5),
            (page_width * 0.5, page_height * 0.75),
        ],
    }
}

fn draw_watermark(
    surface: &mut krilla::surface::Surface<'_>,
    fonts: &[Font],
    options: &WatermarkOptions,
    d: &Document,
    page_num: usize,
    page_label: &str,
    page_revision: Option<scrupulous_studio_doc::Id>,
    page_scene: Option<&str>,
    w: f32,
    h: f32,
) -> Result<()> {
    if options.text.trim().is_empty() {
        return Ok(());
    }
    let expanded = expand_tokens(
        &options.text,
        d,
        page_num,
        page_label,
        page_revision,
        page_scene,
        options.recipient.as_deref(),
    );
    if expanded.trim().is_empty() {
        return Ok(());
    }

    let opacity = options.opacity.clamp(0.01, 1.0);
    let Some(opacity_norm) = NormalizedF32::new(opacity) else {
        return Ok(());
    };

    let font_idx = usize::from(options.bold) + 2 * usize::from(options.italic);
    let face = fonts[font_idx.min(fonts.len() - 1)].clone();

    let angle = watermark_angle(options.orientation);

    let lines: Vec<&str> = expanded.split('\n').collect();
    let font_size = watermark_font_size(options, &lines, d, w);

    let line_height = font_size * 1.25;
    let total_block_h = (lines.len().saturating_sub(1)) as f32 * line_height;
    let c = options.color;

    surface.push_opacity(opacity_norm);
    surface.set_fill(Some(Fill {
        paint: rgb::Color::new(c.0, c.1, c.2).into(),
        ..Fill::default()
    }));

    let positions = watermark_block_positions(options.position, &lines, d, font_size, w, h);
    let noise_template = if options.random_noise {
        if let Some((cx, cy)) = positions.first().copied() {
            let max_width = lines
                .iter()
                .map(|line| pdf_text_width(d, line, font_size))
                .fold(0.0_f32, f32::max);
            let image_x = cx - max_width * 0.5 - 4.0;
            let image_y = cy - total_block_h * 0.5 - font_size * 0.65 - 4.0;
            watermark_noise_fill(
                d,
                options,
                &lines,
                font_size,
                line_height,
                total_block_h,
                cx,
                cy,
                image_x,
                image_y,
                max_width + 8.0,
                total_block_h + font_size * 1.4 + 8.0,
                angle,
                rand::rng().random::<u64>(),
            )?
        } else {
            None
        }
    } else {
        None
    };
    for (cx, cy) in positions {
        let noise_stamp = noise_template
            .as_ref()
            .map(|stamp| translated_noise_stamp(stamp, cx, cy));
        draw_watermark_block(
            surface,
            d,
            &face,
            &lines,
            font_size,
            line_height,
            total_block_h,
            cx,
            cy,
            angle,
            noise_stamp.as_ref(),
        )?;
    }

    surface.set_fill(Some(Fill::default()));
    surface.pop();
    Ok(())
}

fn draw_watermark_block(
    surface: &mut krilla::surface::Surface<'_>,
    d: &Document,
    face: &Font,
    lines: &[&str],
    font_size: f32,
    line_height: f32,
    total_block_h: f32,
    cx: f32,
    cy: f32,
    angle: f32,
    noise_stamp: Option<&WatermarkNoiseStamp>,
) -> Result<()> {
    surface.push_transform(&Transform::from_rotate_at(angle, cx, cy));
    let start_y = cy - total_block_h * 0.5 + font_size * 0.35;
    if let Some(stamp) = noise_stamp {
        let size = Size::from_wh(stamp.width, stamp.height)
            .ok_or_else(|| Error::Invalid("Invalid watermark texture size".into()))?;
        surface.push_transform(&Transform::from_translate(stamp.x, stamp.y));
        surface.draw_image(stamp.image.clone(), size);
        surface.pop();
        surface.pop();
        return Ok(());
    }
    for (i, line) in lines.iter().enumerate() {
        let text_w = pdf_text_width(d, line, font_size);
        let x = cx - text_w * 0.5;
        let y = start_y + i as f32 * line_height;
        draw_document_text(
            surface,
            d,
            Point::from_xy(x, y),
            face.clone(),
            font_size,
            line,
        )?;
    }
    surface.pop();
    Ok(())
}

fn translated_noise_stamp(
    template: &WatermarkNoiseStamp,
    center_x: f32,
    center_y: f32,
) -> WatermarkNoiseStamp {
    let offset_x = center_x - template.center_x;
    let offset_y = center_y - template.center_y;
    let mut stamp = template.clone();
    stamp.x += offset_x;
    stamp.y += offset_y;
    stamp.center_x = center_x;
    stamp.center_y = center_y;
    stamp
}

struct WatermarkGlyphOutline<'a> {
    path: &'a mut resvg::tiny_skia::PathBuilder,
    origin_x: f32,
    baseline: f32,
    scale_x: f32,
    scale_y: f32,
    image_x: f32,
    image_y: f32,
}

impl OutlineBuilder for WatermarkGlyphOutline<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        let _ = self.path.move_to(
            self.origin_x + x * self.scale_x - self.image_x,
            self.baseline - y * self.scale_y - self.image_y,
        );
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let _ = self.path.line_to(
            self.origin_x + x * self.scale_x - self.image_x,
            self.baseline - y * self.scale_y - self.image_y,
        );
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let _ = self.path.quad_to(
            self.origin_x + x1 * self.scale_x - self.image_x,
            self.baseline - y1 * self.scale_y - self.image_y,
            self.origin_x + x * self.scale_x - self.image_x,
            self.baseline - y * self.scale_y - self.image_y,
        );
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let _ = self.path.cubic_to(
            self.origin_x + x1 * self.scale_x - self.image_x,
            self.baseline - y1 * self.scale_y - self.image_y,
            self.origin_x + x2 * self.scale_x - self.image_x,
            self.baseline - y2 * self.scale_y - self.image_y,
            self.origin_x + x * self.scale_x - self.image_x,
            self.baseline - y * self.scale_y - self.image_y,
        );
    }

    fn close(&mut self) {
        self.path.close();
    }
}

#[allow(clippy::too_many_arguments)]
fn watermark_noise_fill(
    d: &Document,
    options: &WatermarkOptions,
    lines: &[&str],
    font_size: f32,
    line_height: f32,
    total_block_h: f32,
    cx: f32,
    cy: f32,
    image_x: f32,
    image_y: f32,
    image_width: f32,
    image_height: f32,
    angle: f32,
    noise_seed: u64,
) -> Result<Option<WatermarkNoiseStamp>> {
    let (upright, italic, _, _, weights, _) = document_pdf_fonts(d);
    let source = if options.italic { italic } else { upright };
    let weight = f32::from(weights.weight(options.bold));
    let mut shaping_face = rustybuzz::Face::from_slice(source.bytes, source.index)
        .ok_or_else(|| Error::Invalid("Unable to load watermark font".into()))?;
    shaping_face.set_variations(&[Variation {
        tag: ttf_parser::Tag::from_bytes(b"wght"),
        value: weight,
    }]);
    let mut outline_face = ttf_parser::Face::parse(source.bytes, source.index)
        .map_err(|error| Error::Invalid(format!("Unable to load watermark font: {error}")))?;
    outline_face
        .set_variation(ttf_parser::Tag::from_bytes(b"wght"), weight)
        .ok_or_else(|| Error::Invalid("Unable to set watermark font weight".into()))?;

    let units_per_em = f32::from(outline_face.units_per_em());
    let scale = font_size / units_per_em;
    let horizontal_scale = if d.kind.is_screenplay() {
        character_width(d, FONT_SIZE) / (FONT_SIZE * 614.0 / 1024.0)
    } else {
        1.0
    };
    let mut path = resvg::tiny_skia::PathBuilder::new();
    let start_y = cy - total_block_h * 0.5 + font_size * 0.35;
    for (line_index, line) in lines.iter().enumerate() {
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(line);
        buffer.guess_segment_properties();
        let shaped = rustybuzz::shape(&shaping_face, &[], buffer);
        let line_width = pdf_text_width(d, line, font_size);
        let mut pen_x = cx - line_width * 0.5;
        let baseline = start_y + line_index as f32 * line_height;
        for (glyph, position) in shaped.glyph_infos().iter().zip(shaped.glyph_positions()) {
            let mut outline = WatermarkGlyphOutline {
                path: &mut path,
                origin_x: pen_x + position.x_offset as f32 * scale * horizontal_scale,
                baseline: baseline - position.y_offset as f32 * scale,
                scale_x: scale * horizontal_scale,
                scale_y: scale,
                image_x,
                image_y,
            };
            let _ = outline_face
                .outline_glyph(ttf_parser::GlyphId(glyph.glyph_id as u16), &mut outline);
            pen_x += position.x_advance as f32 * scale * horizontal_scale;
        }
    }
    let Some(path) = path.finish() else {
        return Ok(None);
    };

    let pixel_scale = (2.0_f32)
        .min(2048.0 / image_width.max(1.0))
        .min(2048.0 / image_height.max(1.0));
    let pixel_width = (image_width * pixel_scale).ceil().max(1.0) as u32;
    let pixel_height = (image_height * pixel_scale).ceil().max(1.0) as u32;
    let pixel_count = (pixel_width as usize).saturating_mul(pixel_height as usize);
    let Some(mut mask) = resvg::tiny_skia::Mask::new(pixel_width, pixel_height) else {
        return Ok(None);
    };
    mask.fill_path(
        &path,
        resvg::tiny_skia::FillRule::Winding,
        true,
        resvg::tiny_skia::Transform::from_scale(pixel_scale, pixel_scale),
    );
    let mut randomness = vec![0_u8; pixel_count];
    StdRng::seed_from_u64(noise_seed).fill(randomness.as_mut_slice());
    let color = options.color;
    let mut pixels = vec![0_u8; pixel_count.saturating_mul(4)];
    for ((noise, coverage), pixel) in randomness
        .into_iter()
        .zip(mask.data())
        .zip(pixels.chunks_exact_mut(4))
    {
        pixel[0] = color.0;
        pixel[1] = color.1;
        pixel[2] = color.2;
        pixel[3] = if noise > 128 {
            0
        } else {
            ((u16::from(*coverage) * 220) / 255) as u8
        };
    }
    let image = Image::from_rgba8(pixels.clone(), pixel_width, pixel_height);
    Ok(Some(WatermarkNoiseStamp {
        x: image_x,
        y: image_y,
        width: image_width,
        height: image_height,
        center_x: cx,
        center_y: cy,
        angle,
        pixel_width,
        pixel_height,
        rgba: Arc::new(pixels),
        image,
    }))
}

struct PdfParagraphLinks<'a> {
    visible: Vec<scrupulous_studio_doc::emphasis::StyledChar>,
    labels: Vec<(std::ops::Range<usize>, &'a str)>,
}

fn pdf_links(doc: &Document) -> std::collections::HashMap<u64, PdfParagraphLinks<'_>> {
    if !doc.writer_preferences.markup.links {
        return Default::default();
    }
    doc.paragraphs
        .iter()
        .filter_map(|paragraph| {
            let text = paragraph.text.as_str();
            if !text.contains("](") {
                return None;
            }
            let mut offsets: Vec<_> = text.char_indices().map(|(byte, _)| byte).collect();
            offsets.push(text.len());
            let labels: Vec<_> = scrupulous_studio_doc::markup::links(text)
                .into_iter()
                .map(|link| {
                    let start = offsets.partition_point(|&byte| byte < link.label.start);
                    let end = offsets.partition_point(|&byte| byte < link.label.end);
                    (start..end, text[link.destination].trim())
                })
                .collect();
            if labels.is_empty() {
                return None;
            }
            let visible =
                scrupulous_studio_doc::emphasis::display_chars(text, doc.writer_preferences.markup);
            Some((paragraph.id, PdfParagraphLinks { visible, labels }))
        })
        .collect()
}

fn link_rects<'a>(
    doc: &Document,
    line: &scrupulous_studio_layout::Line,
    links: &'a PdfParagraphLinks<'a>,
) -> Vec<(krilla::geom::Rect, &'a str)> {
    let start = links
        .visible
        .partition_point(|item| item.source < line.source_start);
    let end = links
        .visible
        .partition_point(|item| item.source < line.source_end);
    let visible = &links.visible[start..end];
    if visible.len() != line.text.chars().count() {
        return Vec::new();
    }
    let mut positions: Vec<_> = line.text.char_indices().map(|(byte, _)| byte).collect();
    positions.push(line.text.len());
    let mut rects = Vec::new();
    for (label, url) in &links.labels {
        let start = visible.partition_point(|item| item.source < label.start);
        let end = visible.partition_point(|item| item.source < label.end);
        if start >= end {
            continue;
        }
        let x = line.x + pdf_text_width(doc, &line.text[..positions[start]], line.font_size);
        let width = pdf_text_width(
            doc,
            &line.text[positions[start]..positions[end]],
            line.font_size,
        );
        if let Some(rect) =
            krilla::geom::Rect::from_ltrb(x, line.y, x + width, line.y + line.font_size)
        {
            rects.push((rect, *url));
        }
    }
    rects
}

fn draw_highlight(
    surface: &mut krilla::surface::Surface<'_>,
    x: f32,
    baseline: f32,
    width: f32,
    size: f32,
) {
    let Some(rect) =
        krilla::geom::Rect::from_ltrb(x, baseline - size * 0.82, x + width, baseline + size * 0.17)
    else {
        return;
    };
    let mut path = PathBuilder::new();
    path.push_rect(rect);
    if let Some(path) = path.finish() {
        surface.set_fill(Some(Fill {
            paint: rgb::Color::new(255, 232, 139).into(),
            ..Fill::default()
        }));
        surface.draw_path(&path);
        surface.set_fill(Some(Fill::default()));
    }
}

fn draw_underline(
    surface: &mut krilla::surface::Surface<'_>,
    x: f32,
    y: f32,
    length: f32,
    font_size: f32,
    color: Option<scrupulous_studio_doc::Color>,
) {
    let mut path = PathBuilder::new();
    let y_pos = y + 11.5 * font_size / FONT_SIZE;
    path.move_to(x, y_pos);
    path.line_to(x + length, y_pos);
    if let Some(path) = path.finish() {
        surface.set_fill(None);
        let c = color.unwrap_or(scrupulous_studio_doc::Color(0, 0, 0));
        surface.set_stroke(Some(Stroke {
            paint: rgb::Color::new(c.0, c.1, c.2).into(),
            width: 0.5,
            ..Stroke::default()
        }));
        surface.draw_path(&path);
        surface.set_stroke(None);
        surface.set_fill(Some(Fill::default()));
    }
}

fn draw_strikethrough(
    surface: &mut krilla::surface::Surface<'_>,
    x: f32,
    y: f32,
    length: f32,
    font_size: f32,
    color: Option<scrupulous_studio_doc::Color>,
) {
    let y_pos = y + 5.5 * font_size / FONT_SIZE;
    let mut path = PathBuilder::new();
    path.move_to(x, y_pos);
    path.line_to(x + length, y_pos);
    if let Some(path) = path.finish() {
        surface.set_fill(None);
        let c = color.unwrap_or(scrupulous_studio_doc::Color(0, 0, 0));
        surface.set_stroke(Some(Stroke {
            paint: rgb::Color::new(c.0, c.1, c.2).into(),
            width: 0.5,
            ..Stroke::default()
        }));
        surface.draw_path(&path);
        surface.set_stroke(None);
        surface.set_fill(Some(Fill::default()));
    }
}

fn is_act_break(text: &str) -> bool {
    let upper = text.trim().to_uppercase();
    if upper.is_empty() || upper.len() > 36 {
        return false;
    }
    upper == "ACT I"
        || upper == "ACT 1"
        || upper == "ACT ONE"
        || upper == "ACT II"
        || upper == "ACT 2"
        || upper == "ACT TWO"
        || upper == "ACT III"
        || upper == "ACT 3"
        || upper == "ACT THREE"
        || upper == "ACT IV"
        || upper == "ACT 4"
        || upper == "ACT FOUR"
        || upper == "ACT V"
        || upper == "ACT 5"
        || upper == "ACT FIVE"
        || upper == "NEW ACT"
        || upper == "END OF ACT"
        || upper.starts_with("END OF ACT ")
        || upper.starts_with("END OF ACT")
        || upper == "PROLOGUE"
        || upper == "EPILOGUE"
        || upper == "TEASER"
        || upper == "END OF TEASER"
        || upper == "TAG"
        || upper == "END OF TAG"
}

fn build_outline(
    d: &Document,
    pages_to_export: &[&scrupulous_studio_layout::Page],
    include_title_page: bool,
    title_only: bool,
) -> Option<Outline> {
    if title_only {
        return None;
    }
    let mut outline = Outline::new();
    let mut count = 0;
    if include_title_page {
        outline.push_child(OutlineNode::new(
            "Title Page".to_string(),
            XyzDestination::new(0, Point::from_xy(0.0, 0.0)),
        ));
        count += 1;
    }

    let page_offset = if include_title_page { 1 } else { 0 };

    // Resolve each paragraph to its first printed line in the final PDF page order. The
    // title-page offset and the filtered page list keep bookmarks on the right page in a
    // revised-pages-only export.
    let mut printed_pos: std::collections::BTreeMap<scrupulous_studio_doc::Id, (usize, f32)> =
        std::collections::BTreeMap::new();
    for (p_idx, p) in pages_to_export.iter().enumerate() {
        let pdf_page_idx = p_idx + page_offset;
        for l in &p.lines {
            printed_pos
                .entry(l.paragraph)
                .or_insert((pdf_page_idx, l.y));
        }
    }

    for (para_idx, para) in d.paragraphs.iter().enumerate() {
        let (label, pos) = match para.kind {
            Element::SceneHeading => {
                if let Some(&dest) = printed_pos.get(&para.id) {
                    let mut heading = para.text.trim().to_string();
                    if let Some(scene_num) = &para.scene_number {
                        let sn = scene_num.trim();
                        if !sn.is_empty() && !heading.starts_with(sn) {
                            heading = format!("{sn} {heading}");
                        }
                    }
                    if !heading.is_empty() {
                        (Some(heading), Some(dest))
                    } else {
                        (None, None)
                    }
                } else {
                    (None, None)
                }
            }
            Element::Section => {
                let heading = para.text.trim().to_string();
                if !heading.is_empty() {
                    let dest = d.paragraphs[para_idx..]
                        .iter()
                        .find_map(|p| printed_pos.get(&p.id).copied())
                        .or_else(|| {
                            d.paragraphs[..para_idx]
                                .iter()
                                .rev()
                                .find_map(|p| printed_pos.get(&p.id).copied())
                        });
                    (Some(heading), dest)
                } else {
                    (None, None)
                }
            }
            Element::Centered | Element::Action | Element::General => {
                let trimmed = para.text.trim();
                if is_act_break(trimmed) {
                    if let Some(&dest) = printed_pos.get(&para.id) {
                        (Some(trimmed.to_string()), Some(dest))
                    } else {
                        (None, None)
                    }
                } else {
                    (None, None)
                }
            }
            _ => (None, None),
        };

        if let (Some(text), Some((page_idx, y))) = (label, pos) {
            outline.push_child(OutlineNode::new(
                text,
                XyzDestination::new(page_idx, Point::from_xy(0.0, y)),
            ));
            count += 1;
        }
    }

    if count > 0 { Some(outline) } else { None }
}

struct PreparedPdf {
    document: Document,
    options: PdfExportOptions,
    layout: scrupulous_studio_layout::Layout,
    print_settings: PrintSettings,
    running_pages: Vec<RunningPage>,
    watermark: Option<WatermarkOptions>,
    include_title_page: bool,
    page_indices: Vec<usize>,
}

fn document_pdf_fonts(
    document: &Document,
) -> (
    scrupulous_studio_fonts::FontFace,
    scrupulous_studio_fonts::FontFace,
    &'static str,
    fn(&str) -> Option<char>,
    DisplayFontWeights,
    bool,
) {
    if document.kind.is_long_form() {
        let (font, weights) = if document.kind.is_academic_writing() {
            (
                document.writer_preferences.academic_font,
                document.writer_preferences.academic_font_weights,
            )
        } else {
            (
                document.writer_preferences.novel_font,
                document.writer_preferences.novel_font_weights,
            )
        };
        match font {
            NovelFont::ScrupulousNovel => (
                scrupulous_studio_fonts::NOVEL_VARIABLE_UPRIGHT,
                scrupulous_studio_fonts::NOVEL_VARIABLE_ITALIC,
                "Scrupulous Novel",
                scrupulous_studio_fonts::unsupported_novel,
                weights,
                true,
            ),
            NovelFont::ScrupulousNovelSans => (
                scrupulous_studio_fonts::NOVEL_SANS_VARIABLE_UPRIGHT,
                scrupulous_studio_fonts::NOVEL_SANS_VARIABLE_ITALIC,
                "Scrupulous Novel Sans",
                scrupulous_studio_fonts::unsupported_novel_sans,
                weights,
                true,
            ),
            NovelFont::ScrupulousAcademic => (
                scrupulous_studio_fonts::ACADEMIC_VARIABLE_UPRIGHT,
                scrupulous_studio_fonts::ACADEMIC_VARIABLE_ITALIC,
                "Scrupulous Academic",
                scrupulous_studio_fonts::unsupported_academic,
                weights,
                true,
            ),
        }
    } else {
        let weights = document.writer_preferences.screenplay_font_weights;
        match document.writer_preferences.screenplay_font {
            ScreenplayFont::ScrupulousScreenplay => (
                scrupulous_studio_fonts::REGULAR,
                scrupulous_studio_fonts::ITALIC,
                "Scrupulous Screenplay",
                scrupulous_studio_fonts::unsupported,
                weights,
                false,
            ),
            ScreenplayFont::ScrupulousScreenplaySans => (
                scrupulous_studio_fonts::SANS_REGULAR,
                scrupulous_studio_fonts::SANS_ITALIC,
                "Scrupulous Screenplay Sans",
                scrupulous_studio_fonts::unsupported_sans,
                weights,
                false,
            ),
        }
    }
}

fn validate_pdf_glyphs(
    document: &Document,
    layout: &scrupulous_studio_layout::Layout,
    title_only: bool,
    watermark: Option<&WatermarkOptions>,
) -> Result<()> {
    let (_, _, font_name, unsupported, _, _) = document_pdf_fonts(document);

    // Reject missing glyphs before embedding fonts so text cannot silently disappear. The
    // current check sees every laid-out page and title field. Passing the final render scope
    // would let it validate the selected pages and the title fields that will be drawn.
    for text in layout
        .pages
        .iter()
        .filter(|_| !title_only)
        .flat_map(|page| page.lines.iter().map(|line| line.text.as_str()))
        .chain([
            document.title_page.title.as_str(),
            document.title_page.author.as_str(),
            document.title_page.credit.as_str(),
            document.title_page.source.as_str(),
            document.title_page.contact.as_str(),
            document.title_page.draft_date.as_str(),
        ])
    {
        let mut font_text = String::with_capacity(text.len());
        for grapheme in text.graphemes(true) {
            if crate::noto_emoji::png_for_emoji(grapheme)?.is_none() {
                font_text.push_str(grapheme);
            }
        }
        if let Some(character) = unsupported(&font_text) {
            return Err(Error::Invalid(format!(
                "{font_name} does not contain U+{:04X} ({character}); PDF export stopped to avoid losing text",
                character as u32
            )));
        }
    }

    for revision in &document.revisions {
        for text in [revision.label(), revision.mark.clone()] {
            let mut font_text = String::with_capacity(text.len());
            for grapheme in text.graphemes(true) {
                if crate::noto_emoji::png_for_emoji(grapheme)?.is_none() {
                    font_text.push_str(grapheme);
                }
            }
            if let Some(character) = unsupported(&font_text) {
                return Err(Error::Invalid(format!(
                    "{font_name} does not contain U+{:04X}",
                    character as u32
                )));
            }
        }
    }

    if let Some(watermark) = watermark {
        let mut font_text = String::with_capacity(watermark.text.len());
        for grapheme in watermark.text.graphemes(true) {
            if crate::noto_emoji::png_for_emoji(grapheme)?.is_none() {
                font_text.push_str(grapheme);
            }
        }
        if let Some(character) = unsupported(&font_text) {
            return Err(Error::Invalid(format!(
                "{font_name} does not contain U+{:04X}",
                character as u32
            )));
        }
        if let Some(recipient) = &watermark.recipient {
            let mut font_text = String::with_capacity(recipient.len());
            for grapheme in recipient.graphemes(true) {
                if crate::noto_emoji::png_for_emoji(grapheme)?.is_none() {
                    font_text.push_str(grapheme);
                }
            }
            if let Some(character) = unsupported(&font_text) {
                return Err(Error::Invalid(format!(
                    "{font_name} does not contain U+{:04X}",
                    character as u32
                )));
            }
        }
    }
    Ok(())
}

fn prepare_pdf_output(
    d: &Document,
    title_only: bool,
    options: &PdfExportOptions,
) -> Result<PreparedPdf> {
    let mut document = if let Some(apply_smart_apostrophes) = options.apply_smart_apostrophes
        && apply_smart_apostrophes != d.writer_preferences.smart_quotes
    {
        let mut source = d.clone();
        source.writer_preferences.smart_quotes = apply_smart_apostrophes;
        crate::typography::export_document(&source)?.into_owned()
    } else {
        crate::typography::export_document(d)?.into_owned()
    };
    if !title_only {
        crate::markup::prepare_print(&mut document)?;
    }
    if options.preserve_inline_formatting == Some(false) {
        let defaults: Vec<_> = document
            .paragraphs
            .iter()
            .map(|paragraph| document.element_format_ref(paragraph).style)
            .collect();
        for (paragraph, style) in document.paragraphs.iter_mut().zip(defaults) {
            paragraph.style = style;
            paragraph.style_override = false;
            paragraph.style_ranges.clear();
        }
        scrupulous_studio_doc::emphasis::project_document(&mut document, false);
    }
    if let Some(paper) = options.paper {
        document.paper = paper;
    }
    // Scene numbers are a document display/production setting. Final Draft's print dialog
    // treats printing them as a separate opt-in, so PDF export defaults to an unnumbered draft.
    document.show_scene_numbers = options.include_scene_numbers.unwrap_or(false);
    if !document.show_scene_numbers {
        document.scene_numbers_locked = false;
    }
    if options.preserve_page_breaks == Some(false) {
        document
            .paragraphs
            .retain(|paragraph| paragraph.kind != Element::PageBreak);
        let paragraph_ids: std::collections::HashSet<_> = document
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.id)
            .collect();
        document
            .notes
            .retain(|note| paragraph_ids.contains(&note.paragraph));
    }
    if !options.include_omitted_scenes {
        let mut inside_omitted_scene = false;
        document.paragraphs.retain(|paragraph| {
            if paragraph.kind == Element::SceneHeading {
                inside_omitted_scene = paragraph.omitted;
                !paragraph.omitted
            } else {
                !inside_omitted_scene && !paragraph.omitted
            }
        });
        let paragraph_ids: std::collections::HashSet<_> = document
            .paragraphs
            .iter()
            .map(|paragraph| paragraph.id)
            .collect();
        document
            .notes
            .retain(|note| paragraph_ids.contains(&note.paragraph));
    }
    if !options.include_notes {
        document.notes.clear();
    } else if !options.include_resolved_notes {
        document.notes.retain(|note| !note.resolved);
    }
    crate::prune_export_references(&mut document);
    if !title_only && options.include_notes && !document.notes.is_empty() {
        let notes = std::mem::take(&mut document.notes);
        let heading = document.allocate_id()?;
        document
            .paragraphs
            .push(scrupulous_studio_doc::Paragraph::new(
                heading,
                Element::Section,
                "Notes",
            ));
        for note in notes {
            let id = document.allocate_id()?;
            document
                .paragraphs
                .push(scrupulous_studio_doc::Paragraph::new(
                    id,
                    Element::General,
                    format!(
                        "{}{}",
                        if note.resolved { "[Resolved] " } else { "" },
                        note.text
                    ),
                ));
        }
    }
    if let Some(chapters_start_new_page) = options.chapters_start_new_page
        && document.kind.is_novel()
    {
        for definition in &mut document.element_definitions {
            if matches!(definition.name.as_str(), "Chapter Title" | "Part Heading") {
                definition.start_new_page = chapters_start_new_page;
            }
        }
    }
    document.validate()?;

    let mut normalized_options = options.clone();
    if document.writer_preferences.smart_quotes {
        for text in [
            &mut normalized_options.watermark,
            &mut normalized_options.creator,
            &mut normalized_options.producer,
        ]
        .into_iter()
        .flatten()
        {
            *text = crate::typography::smart_apostrophes(text, true).into_owned();
        }
        if let Some(watermark) = &mut normalized_options.watermark_options {
            watermark.text =
                crate::typography::smart_apostrophes(&watermark.text, true).into_owned();
            if let Some(recipient) = &mut watermark.recipient {
                *recipient = crate::typography::smart_apostrophes(recipient, true).into_owned();
            }
        }
    }
    let include_title_page = title_only
        || normalized_options
            .include_title_page
            .unwrap_or(document.include_title_page);
    let watermark = normalized_options.watermark_options.clone().or_else(|| {
        normalized_options
            .watermark
            .as_ref()
            .map(|text| WatermarkOptions {
                text: text.clone(),
                opacity: normalized_options.watermark_opacity,
                layer: WatermarkLayer::InFrontOfText,
                ..Default::default()
            })
    });
    // Apply paper and content options before pagination so preview and export wrap and number
    // lines the same way. Revised-only output then selects pages from that finished layout,
    // preserving the original page labels in the smaller PDF.
    let print_settings = PrintSettings::for_document(&document);
    let mut metrics = print_settings.page_metrics(&document);
    if let Some(pitch) = normalized_options.line_pitch {
        metrics.leading_scale = pitch.scale();
    }
    let mut layout = paginate_with_metrics(&document, metrics);
    let running_pages = running_pages(&document, &mut layout.pages);
    if document.writer_preferences.smart_quotes {
        for line in layout.pages.iter_mut().flat_map(|page| &mut page.lines) {
            line.text = crate::typography::smart_apostrophes(&line.text, true).into_owned();
            for run in &mut line.runs {
                run.text = crate::typography::smart_apostrophes(&run.text, true).into_owned();
            }
        }
    }

    let revised_pages_only = normalized_options
        .revised_pages_only
        .unwrap_or(document.revision_settings.revised_pages_only);
    let page_indices: Vec<_> = layout
        .pages
        .iter()
        .enumerate()
        .filter(|(_, page)| {
            !revised_pages_only
                || page.lines.iter().any(|line| line.revision.is_some())
                || page
                    .revision
                    .and_then(|id| document.revisions.iter().find(|revision| revision.id == id))
                    .is_some_and(|revision| {
                        revision.full_draft && document.visible_revision(revision.id, page.revision)
                    })
        })
        .map(|(index, _)| index)
        .collect();
    if !title_only && revised_pages_only && page_indices.is_empty() {
        return Err(Error::Invalid(
            "No revised pages match the current revision display".into(),
        ));
    }

    Ok(PreparedPdf {
        document,
        options: normalized_options,
        layout,
        print_settings,
        running_pages,
        watermark,
        include_title_page,
        page_indices,
    })
}

/// Prepare the same output document, pagination, page filtering and options used by export.
pub fn preview_with_options(d: &Document, options: &PdfExportOptions) -> Result<PdfPreview> {
    let prepared = prepare_pdf_output(d, false, options)?;
    validate_pdf_glyphs(
        &prepared.document,
        &prepared.layout,
        false,
        prepared.watermark.as_ref(),
    )?;
    let colored_pages = prepared
        .options
        .colored_pages
        .unwrap_or(prepared.document.revision_settings.pdf_page_colors);
    let pages = prepared
        .page_indices
        .iter()
        .map(|index| prepared.layout.pages[*index].clone())
        .collect();
    Ok(PdfPreview {
        document: prepared.document,
        pages,
        include_title_page: prepared.include_title_page,
        colored_pages,
        watermark: prepared.watermark,
        noise_seed: rand::rng().random::<u64>(),
        print_settings: prepared.print_settings,
        running_pages: prepared.running_pages,
    })
}

/// Returns the noise texture stamps for one page of a PDF preview.
pub fn watermark_noise_stamps_for_preview(
    preview: &PdfPreview,
    output_page_index: usize,
) -> Vec<WatermarkNoiseStamp> {
    let Some(options) = preview
        .watermark
        .as_ref()
        .filter(|options| options.random_noise)
    else {
        return Vec::new();
    };
    let title_page = preview.include_title_page && output_page_index == 0;
    let page = if title_page {
        None
    } else {
        preview
            .pages
            .get(output_page_index.saturating_sub(usize::from(preview.include_title_page)))
    };
    if !title_page && page.is_none() {
        return Vec::new();
    }
    let applies = match options.pages {
        WatermarkPages::All => true,
        WatermarkPages::ScriptOnly => !title_page,
        WatermarkPages::TitlePageOnly => title_page,
        WatermarkPages::FirstScriptPageOnly => {
            !title_page && page.is_some_and(|page| page.number == 1)
        }
    };
    if !applies {
        return Vec::new();
    }
    let page_num = page.map_or(0, |page| page.number);
    let page_label = page.map_or("", |page| page.label.as_str());
    let page_revision = page.and_then(|page| page.revision);
    let page_scene = page.and_then(|page| first_scene(&preview.document, page));
    let text = expand_tokens(
        &options.text,
        &preview.document,
        page_num,
        page_label,
        page_revision,
        page_scene,
        options.recipient.as_deref(),
    );
    if text.trim().is_empty() {
        return Vec::new();
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let (width, height) = preview.document.paper.size();
    let font_size = watermark_font_size(options, &lines, &preview.document, width);
    let line_height = font_size * 1.25;
    let total_block_h = (lines.len().saturating_sub(1)) as f32 * line_height;
    let angle = watermark_angle(options.orientation);
    let positions = watermark_block_positions(
        options.position,
        &lines,
        &preview.document,
        font_size,
        width,
        height,
    );
    let Some((cx, cy)) = positions.first().copied() else {
        return Vec::new();
    };
    let max_width = lines
        .iter()
        .map(|line| pdf_text_width(&preview.document, line, font_size))
        .fold(0.0_f32, f32::max);
    let image_x = cx - max_width * 0.5 - 4.0;
    let image_y = cy - total_block_h * 0.5 - font_size * 0.65 - 4.0;
    let Some(template) = watermark_noise_fill(
        &preview.document,
        options,
        &lines,
        font_size,
        line_height,
        total_block_h,
        cx,
        cy,
        image_x,
        image_y,
        max_width + 8.0,
        total_block_h + font_size * 1.4 + 8.0,
        angle,
        preview.noise_seed ^ (output_page_index as u64).rotate_left(17),
    )
    .ok()
    .flatten() else {
        return Vec::new();
    };
    positions
        .into_iter()
        .map(|(center_x, center_y)| translated_noise_stamp(&template, center_x, center_y))
        .collect()
}

/// Give Krilla a distinct name for the bold instance. It derives PDF subset
/// names from the PostScript name and glyph set, leaving weight out of the tag.
fn novel_bold_pdf_data(
    bytes: &'static [u8],
    index: u32,
    postscript_name: &str,
) -> Result<krilla::Data> {
    let invalid_font = |message: &dyn std::fmt::Display| {
        Error::Invalid(format!(
            "Could not prepare {postscript_name} for PDF: {message}"
        ))
    };
    let face = FontRef::from_index(bytes, index).map_err(|e| invalid_font(&e))?;
    let mut names: Name = face.name().map_err(|e| invalid_font(&e))?.to_owned_table();
    for entry in &mut names.name_record {
        if entry.name_id == NameId::POSTSCRIPT_NAME {
            entry.string = postscript_name.to_owned().into();
        }
    }
    let mut metrics: Os2 = face.os2().map_err(|e| invalid_font(&e))?.to_owned_table();
    metrics.us_weight_class = 700;
    let mut builder = FontBuilder::new();
    builder.add_table(&names).map_err(|e| invalid_font(&e))?;
    builder.add_table(&metrics).map_err(|e| invalid_font(&e))?;
    builder.copy_missing_tables(face);
    Ok(builder.build().into())
}

fn write_mode(d: &Document, title_only: bool, options: &PdfExportOptions) -> Result<Vec<u8>> {
    let PreparedPdf {
        document,
        options: normalized_options,
        layout,
        print_settings,
        running_pages,
        watermark: watermark_opts,
        include_title_page: include_title,
        page_indices,
    } = prepare_pdf_output(d, title_only, options)?;
    let d = &document;
    let options = &normalized_options;
    let colored_pages = options
        .colored_pages
        .unwrap_or(d.revision_settings.pdf_page_colors);
    let (upright, italic, font_name, _, weights, uses_long_form) = document_pdf_fonts(d);
    let bold_data = |font: scrupulous_studio_fonts::FontFace, postscript_name| {
        if uses_long_form {
            novel_bold_pdf_data(font.bytes, font.index, postscript_name).map(|data| (data, 0))
        } else {
            Ok((font.bytes.into(), font.index))
        }
    };
    let (bold_name, bold_italic_name) = match font_name {
        "Scrupulous Novel Sans" => (
            "Scrupulous-Novel-Sans-Bold",
            "Scrupulous-Novel-Sans-BoldItalic",
        ),
        "Scrupulous Academic" => ("Scrupulous-Academic-Bold", "Scrupulous-Academic-BoldItalic"),
        _ => ("Scrupulous-Novel-Bold", "Scrupulous-Novel-BoldItalic"),
    };
    let (bold, bold_index) = bold_data(upright, bold_name)?;
    let (bold_italic, bold_italic_index) = bold_data(italic, bold_italic_name)?;
    let [regular, bold, italic, bold_italic] = [
        (
            upright.bytes.into(),
            upright.index,
            f32::from(weights.weight(false)),
        ),
        (bold, bold_index, f32::from(weights.weight(true))),
        (
            italic.bytes.into(),
            italic.index,
            f32::from(weights.weight(false)),
        ),
        (
            bold_italic,
            bold_italic_index,
            f32::from(weights.weight(true)),
        ),
    ]
    .map(|(data, index, weight)| {
        Font::new_variable(data, index, &[(Tag::new(b"wght"), weight)])
            .ok_or_else(|| Error::Invalid(format!("Unable to load bundled {font_name} font")))
    });
    let fonts = [regular?, bold?, italic?, bold_italic?];
    let font = fonts[0].clone();
    validate_pdf_glyphs(d, &layout, title_only, watermark_opts.as_ref())?;

    let mut pdf = krilla::Document::new();

    // Set Document Metadata (Final Draft 12/13 standard)
    let creator_str = options
        .creator
        .clone()
        .unwrap_or_else(|| "Final Draft 13 (Scrupulous)".into());
    let producer_str = options
        .producer
        .clone()
        .unwrap_or_else(|| "Scrupulous".into());

    let mut metadata = Metadata::new().creator(creator_str).producer(producer_str);

    if !d.title_page.title.trim().is_empty() {
        metadata = metadata.title(d.title_page.title.trim().to_string());
    }
    if !d.title_page.author.trim().is_empty() {
        metadata = metadata.authors(vec![d.title_page.author.trim().to_string()]);
    }
    if !d.title_page.source.trim().is_empty() {
        metadata = metadata.description(d.title_page.source.trim().to_string());
    }
    metadata = metadata.creation_date(parse_date_for_metadata(&d.title_page.draft_date));
    pdf.set_metadata(metadata);

    let (w, h) = d.paper.size();
    let settings =
        || PageSettings::from_wh(w, h).ok_or_else(|| Error::Invalid("Invalid paper size".into()));

    if include_title {
        let mut page = pdf.start_page_with(settings()?);
        let mut surface = page.surface();
        if let Some(wm) = &watermark_opts {
            if matches!(
                wm.pages,
                WatermarkPages::All | WatermarkPages::TitlePageOnly
            ) && wm.layer == WatermarkLayer::BehindText
            {
                draw_watermark(&mut surface, &fonts, wm, d, 0, "", None, None, w, h)?;
            }
        }
        if let Some(image) = &d.title_page.image {
            let png = if let Some(svg) = &image.svg {
                crate::svg::render_svg_to_png(svg.as_bytes(), 2048)?
            } else {
                image.png.clone()
            };
            let raster = Image::from_png(png.into(), true).map_err(Error::Invalid)?;
            let (iw, ih) = raster.size();
            let (x, y, width, height) = image.layout((w, h), (iw as f32, ih as f32));
            let size = Size::from_wh(width, height)
                .ok_or_else(|| Error::Invalid("Invalid title image size".into()))?;
            surface.push_transform(&Transform::from_translate(x, y));
            surface.draw_image(raster, size);
            surface.pop();
        }
        for field in TitleField::ALL {
            let text = d.title_page.text(field);
            if text.is_empty() {
                continue;
            }
            let format = d.title_page.format(field);
            let face = fonts[usize::from(format.style.bold) + 2 * usize::from(format.style.italic)]
                .clone();
            let mut y = h * field.position();
            let lines = wrap(text, ((w - 144.0) / CHAR_WIDTH) as usize);
            for (index, line) in lines.iter().enumerate() {
                let length = pdf_text_width(d, line, FONT_SIZE);
                let x = match format.alignment {
                    TitleAlignment::Left | TitleAlignment::Justify => 72.0,
                    TitleAlignment::Center => (w - length) * 0.5,
                    TitleAlignment::Right => w - 72.0 - length,
                };
                if format.alignment == TitleAlignment::Justify
                    && index + 1 < lines.len()
                    && line.split_whitespace().count() > 1
                {
                    let words: Vec<_> = line.split_whitespace().collect();
                    let words_width = words
                        .iter()
                        .map(|word| pdf_text_width(d, word, FONT_SIZE))
                        .sum::<f32>();
                    let gap = (w - 144.0 - words_width) / (words.len() - 1) as f32;
                    let mut x = x;
                    for word in words {
                        draw_document_text(
                            &mut surface,
                            d,
                            Point::from_xy(x, y),
                            face.clone(),
                            FONT_SIZE,
                            word,
                        )?;
                        x += pdf_text_width(d, word, FONT_SIZE) + gap;
                    }
                } else {
                    draw_document_text(
                        &mut surface,
                        d,
                        Point::from_xy(x, y),
                        face.clone(),
                        FONT_SIZE,
                        line,
                    )?;
                }
                for (enabled, offset) in
                    [(format.style.underline, 1.5), (format.strikethrough, -3.5)]
                {
                    if enabled {
                        let mut path = PathBuilder::new();
                        path.move_to(x, y + offset);
                        path.line_to(x + length, y + offset);
                        if let Some(path) = path.finish() {
                            surface.set_fill(None);
                            surface.set_stroke(Some(Stroke {
                                width: 0.5,
                                ..Stroke::default()
                            }));
                            surface.draw_path(&path);
                            surface.set_stroke(None);
                            surface.set_fill(Some(Fill::default()));
                        }
                    }
                }
                y += 12.0;
            }
        }
        if let Some(wm) = &watermark_opts {
            if matches!(
                wm.pages,
                WatermarkPages::All | WatermarkPages::TitlePageOnly
            ) && wm.layer == WatermarkLayer::InFrontOfText
            {
                draw_watermark(&mut surface, &fonts, wm, d, 0, "", None, None, w, h)?;
            }
        }
        surface.finish();
        page.finish();
    }

    if title_only {
        return pdf
            .finish()
            .map_err(|e| Error::Invalid(format!("PDF export failed: {e:?}")));
    }

    let pages_to_export: Vec<&scrupulous_studio_layout::Page> = page_indices
        .iter()
        .map(|index| &layout.pages[*index])
        .collect();

    // Generate Bookmarks / Outlines (Final Draft 12/13 feature)
    if options.include_bookmarks {
        if let Some(outline) = build_outline(d, &pages_to_export, include_title, title_only) {
            pdf.set_outline(outline);
        }
    }

    let links = pdf_links(d);
    for p in &pages_to_export {
        let mut page = pdf.start_page_with(settings()?);
        for line in p.lines.iter().filter(|line| !line.generated) {
            if let Some(links) = links.get(&line.paragraph) {
                for (rect, url) in link_rects(d, line, links) {
                    use krilla::{
                        action::LinkAction,
                        annotation::{LinkAnnotation, Target},
                    };
                    let target = Target::Action(LinkAction::new(url.to_owned()).into());
                    page.add_annotation(LinkAnnotation::new(rect, target).into());
                }
            }
        }
        let mut surface = page.surface();

        // Colored Page Background for Revision Drafts
        if let Some(revision) = p
            .revision
            .and_then(|id| d.revisions.iter().find(|r| r.id == id))
        {
            if colored_pages {
                let c = revision.color;
                surface.set_fill(Some(Fill {
                    paint: rgb::Color::new(c.0, c.1, c.2).into(),
                    ..Fill::default()
                }));
                let mut path = PathBuilder::new();
                path.move_to(0.0, 0.0);
                path.line_to(w, 0.0);
                path.line_to(w, h);
                path.line_to(0.0, h);
                path.close();
                if let Some(path) = path.finish() {
                    surface.draw_path(&path);
                }
                surface.set_fill(Some(Fill::default()));
            }
        }

        let page_scene = first_scene(d, p);

        let page_has_watermark = watermark_opts.as_ref().is_some_and(|wm| {
            matches!(wm.pages, WatermarkPages::All | WatermarkPages::ScriptOnly)
                || (wm.pages == WatermarkPages::FirstScriptPageOnly && p.number == 1)
        });

        if let Some(wm) = &watermark_opts {
            if page_has_watermark && wm.layer == WatermarkLayer::BehindText {
                draw_watermark(
                    &mut surface,
                    &fonts,
                    wm,
                    d,
                    p.number,
                    &p.label,
                    p.revision,
                    page_scene,
                    w,
                    h,
                )?;
            }
        }

        for line in running_text(
            d,
            p,
            print_settings,
            page_scene,
            &running_pages[p.number - 1],
            pages_to_export.len() + usize::from(include_title),
        ) {
            draw_document_text(
                &mut surface,
                d,
                Point::from_xy(line.x, line.baseline),
                font.clone(),
                FONT_SIZE,
                &line.text,
            )?;
        }

        // Script Lines
        for l in &p.lines {
            surface.set_fill(Some(Fill::default()));
            let line_font_size = if l.font_size > 0.0 {
                l.font_size
            } else {
                FONT_SIZE
            };
            let baseline = if d.kind.is_screenplay() { 9.0 } else { 10.0 };
            let text_y = l.y + line_font_size * baseline / FONT_SIZE;
            let decoration_y = text_y - line_font_size * 10.0 / FONT_SIZE;

            if l.runs.is_empty() {
                if l.style.highlight {
                    draw_highlight(
                        &mut surface,
                        l.x,
                        text_y,
                        pdf_text_width(d, &l.text, line_font_size),
                        line_font_size,
                    );
                }
                // Generated lines like Scene Numbers, (MORE), (CONT'D), (CONTINUED)
                if !l.text.is_empty() {
                    let face =
                        fonts[usize::from(l.style.bold) + 2 * usize::from(l.style.italic)].clone();
                    draw_document_text(
                        &mut surface,
                        d,
                        Point::from_xy(l.x, text_y),
                        face,
                        line_font_size,
                        &l.text,
                    )?;
                    if l.style.underline {
                        let length = pdf_text_width(d, &l.text, line_font_size);
                        draw_underline(
                            &mut surface,
                            l.x,
                            decoration_y,
                            length,
                            line_font_size,
                            None,
                        );
                    }
                    if l.style.strikethrough {
                        let length = pdf_text_width(d, &l.text, line_font_size);
                        draw_strikethrough(
                            &mut surface,
                            l.x,
                            decoration_y,
                            length,
                            line_font_size,
                            None,
                        );
                    }
                }
            } else {
                let mut x = l.x;
                for run in &l.runs {
                    let revision = run
                        .revision
                        .and_then(|id| d.revisions.iter().find(|r| r.id == id));
                    let mut style = run.style.unwrap_or(l.style);
                    if let Some(r) = revision {
                        style.bold |= r.style.bold;
                        style.italic |= r.style.italic;
                        style.underline |= r.style.underline;
                        style.strikethrough |= r.style.strikethrough;
                    }
                    let face =
                        fonts[usize::from(style.bold) + 2 * usize::from(style.italic)].clone();
                    let length = pdf_text_width(d, &run.text, line_font_size);
                    if style.highlight {
                        draw_highlight(&mut surface, x, text_y, length, line_font_size);
                    }
                    let c = revision
                        .and_then(|r| r.text_color)
                        .unwrap_or(scrupulous_studio_doc::Color(0, 0, 0));
                    surface.set_fill(Some(Fill {
                        paint: rgb::Color::new(c.0, c.1, c.2).into(),
                        ..Fill::default()
                    }));
                    draw_document_text(
                        &mut surface,
                        d,
                        Point::from_xy(x, text_y),
                        face,
                        line_font_size,
                        &run.text,
                    )?;
                    if style.underline {
                        draw_underline(
                            &mut surface,
                            x,
                            decoration_y,
                            length,
                            line_font_size,
                            revision.and_then(|r| r.text_color),
                        );
                    }
                    if style.strikethrough {
                        draw_strikethrough(
                            &mut surface,
                            x,
                            decoration_y,
                            length,
                            line_font_size,
                            revision.and_then(|r| r.text_color),
                        );
                    }
                    x += length;
                }
                surface.set_fill(Some(Fill::default()));
                if l.style.underline
                    && !l.runs.iter().any(|r| {
                        r.revision
                            .and_then(|id| d.revisions.iter().find(|rev| rev.id == id))
                            .is_some_and(|rev| rev.style.underline)
                    })
                {
                    let whole_line_length = pdf_text_width(d, &l.text, line_font_size);
                    draw_underline(
                        &mut surface,
                        l.x,
                        decoration_y,
                        whole_line_length,
                        line_font_size,
                        None,
                    );
                }
                if l.style.strikethrough
                    && !l.runs.iter().any(|r| {
                        r.revision
                            .and_then(|id| d.revisions.iter().find(|rev| rev.id == id))
                            .is_some_and(|rev| rev.style.strikethrough)
                    })
                {
                    let whole_line_length = pdf_text_width(d, &l.text, line_font_size);
                    draw_strikethrough(
                        &mut surface,
                        l.x,
                        decoration_y,
                        whole_line_length,
                        line_font_size,
                        None,
                    );
                }
            }

            // Revision mark (e.g. '*') in right margin
            if let Some(id) = l.revision {
                let mark = d
                    .revisions
                    .iter()
                    .find(|r| r.id == id)
                    .map_or("*", |r| r.mark.as_str());
                surface.set_fill(Some(Fill::default()));
                draw_document_text(
                    &mut surface,
                    d,
                    Point::from_xy(d.revision_settings.mark_location * 72.0, text_y),
                    font.clone(),
                    FONT_SIZE,
                    mark,
                )?;
            }
        }

        // Watermarking (InFrontOfText)
        if let Some(wm) = &watermark_opts {
            if page_has_watermark && wm.layer == WatermarkLayer::InFrontOfText {
                draw_watermark(
                    &mut surface,
                    &fonts,
                    wm,
                    d,
                    p.number,
                    &p.label,
                    p.revision,
                    page_scene,
                    w,
                    h,
                )?;
            }
        }

        surface.finish();
        page.finish();
    }

    let bytes = pdf
        .finish()
        .map_err(|e| Error::Invalid(format!("PDF export failed: {e:?}")))?;
    if let Some(password) = &options.password {
        apply_pdf_password(&bytes, password)
    } else {
        Ok(bytes)
    }
}

#[cfg(test)]
#[allow(clippy::field_reassign_with_default)]
#[allow(clippy::unwrap_used)]
mod tests;
