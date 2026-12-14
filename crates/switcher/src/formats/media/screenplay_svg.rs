//! Vector SVG pages rendered from the shared screenplay pagination layout.
use crate::{Error, Result, typography};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use scrupulous_studio_doc::{
    Color, Document, Element, Paper, TextStyle, TitleAlignment, TitleField,
};
use scrupulous_studio_layout::{CHAR_WIDTH, FONT_SIZE, Page, paginate, wrap};
use std::fmt::{self, Write as _};
use ttf_parser::{Face, OutlineBuilder, Tag};
use unicode_width::UnicodeWidthChar;

struct Fonts {
    faces: [Face<'static>; 4],
}

impl Fonts {
    fn new() -> Result<Self> {
        let parsed = [
            (scrupulous_studio_fonts::SANS_REGULAR, 400.0),
            (scrupulous_studio_fonts::SANS_REGULAR, 700.0),
            (scrupulous_studio_fonts::SANS_ITALIC, 400.0),
            (scrupulous_studio_fonts::SANS_ITALIC, 700.0),
        ]
        .map(|(font, weight)| {
            let mut face = Face::parse(font.bytes, font.index).map_err(|error| {
                Error::Invalid(format!("Could not load screenplay font: {error}"))
            })?;
            face.set_variation(Tag::from_bytes(b"wght"), weight)
                .ok_or_else(|| {
                    Error::Invalid("Unable to set the Scrupulous Screenplay Sans weight".into())
                })?;
            Ok::<_, Error>(face)
        });
        let [regular, bold, italic, bold_italic] = parsed;
        Ok(Self {
            faces: [regular?, bold?, italic?, bold_italic?],
        })
    }

    fn face(&self, style: TextStyle) -> &Face<'static> {
        &self.faces[usize::from(style.bold) + 2 * usize::from(style.italic)]
    }
}

struct SvgGlyphOutline {
    path: String,
    origin_x: f32,
    baseline: f32,
    scale: f32,
}

impl SvgGlyphOutline {
    fn new(origin_x: f32, baseline: f32, scale: f32) -> Self {
        Self {
            path: String::new(),
            origin_x,
            baseline,
            scale,
        }
    }

    fn x(&self, x: f32) -> f32 {
        self.origin_x + x * self.scale
    }

    fn y(&self, y: f32) -> f32 {
        self.baseline - y * self.scale
    }
}

impl OutlineBuilder for SvgGlyphOutline {
    fn move_to(&mut self, x: f32, y: f32) {
        let x = self.x(x);
        let y = self.y(y);
        append_fmt(&mut self.path, format_args!("M{x:.3} {y:.3} "));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        let x = self.x(x);
        let y = self.y(y);
        append_fmt(&mut self.path, format_args!("L{x:.3} {y:.3} "));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let x1 = self.x(x1);
        let y1 = self.y(y1);
        let x = self.x(x);
        let y = self.y(y);
        append_fmt(
            &mut self.path,
            format_args!("Q{x1:.3} {y1:.3} {x:.3} {y:.3} "),
        );
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let x1 = self.x(x1);
        let y1 = self.y(y1);
        let x2 = self.x(x2);
        let y2 = self.y(y2);
        let x = self.x(x);
        let y = self.y(y);
        append_fmt(
            &mut self.path,
            format_args!("C{x1:.3} {y1:.3} {x2:.3} {y2:.3} {x:.3} {y:.3} "),
        );
    }

    fn close(&mut self) {
        self.path.push_str("Z ");
    }
}

fn append_fmt(output: &mut String, args: fmt::Arguments<'_>) {
    output.write_fmt(args).unwrap_or(());
}

/// Renders all included screenplay pages as self-contained SVG documents.
pub fn render_pages(document: &Document, max_pages: usize) -> Result<Vec<Vec<u8>>> {
    if document.kind != scrupulous_studio_doc::DocumentKind::Screenplay {
        return Err(Error::Invalid(
            "SVG page export is only supported for Screenplay documents.".into(),
        ));
    }
    let exported = typography::export_document(document)?;
    let document = exported.as_ref();
    let layout = paginate(document);
    let page_count = layout.pages.len() + usize::from(document.include_title_page);
    if page_count > max_pages {
        return Err(Error::Invalid(format!(
            "SVG page ZIP export supports at most {max_pages} pages"
        )));
    }

    // SVG pages embed glyph outlines instead of font-family references, so their appearance
    // does not depend on the viewer having the bundled typeface installed.
    let fonts = Fonts::new()?;
    let mut pages = Vec::with_capacity(page_count);
    if document.include_title_page {
        pages.push(render_title_page(document, &fonts, document.paper)?);
    }
    for page in &layout.pages {
        pages.push(render_body_page(document, page, &fonts)?);
    }
    Ok(pages)
}

fn render_title_page(document: &Document, fonts: &Fonts, paper: Paper) -> Result<Vec<u8>> {
    let (width, height) = paper.size();
    let mut svg = svg_start(width, height, Color(255, 255, 255));
    if let Some(image) = &document.title_page.image {
        let (image_bytes, mime, decoded) = if let Some(svg_image) = &image.svg {
            let preview = crate::svg::render_svg_to_png(svg_image.as_bytes(), 2048)?;
            let decoded = image::load_from_memory(&preview).map_err(|error| {
                Error::Invalid(format!("Could not read title-page SVG image: {error}"))
            })?;
            (svg_image.as_bytes(), "image/svg+xml", decoded)
        } else {
            let decoded = image::load_from_memory(&image.png).map_err(|error| {
                Error::Invalid(format!("Could not read title-page image: {error}"))
            })?;
            (image.png.as_slice(), "image/png", decoded)
        };
        let image_width = decoded.width() as f32;
        let image_height = decoded.height() as f32;
        let scale = (216.0 / image_width).min(120.0 / image_height);
        let rendered_width = image_width * scale;
        let rendered_height = image_height * scale;
        let x = (width - rendered_width) * 0.5;
        let y = height * 0.2 - rendered_height * 0.5;
        let data = STANDARD.encode(image_bytes);
        append_fmt(
            &mut svg,
            format_args!(
                "<image x=\"{x:.3}\" y=\"{y:.3}\" width=\"{rendered_width:.3}\" height=\"{rendered_height:.3}\" href=\"data:{mime};base64,{data}\"/>"
            ),
        );
    }

    for field in TitleField::ALL {
        let original = document.title_page.text(field);
        if original.is_empty() {
            continue;
        }
        let format = document.title_page.format(field);
        let text = if format.uppercase {
            original.to_uppercase()
        } else {
            original.to_owned()
        };
        let lines = wrap(&text, ((width - 144.0) / CHAR_WIDTH).max(1.0) as usize);
        let mut baseline = height * field.position();
        for (index, line) in lines.iter().enumerate() {
            let line_width = text_width(line, FONT_SIZE);
            let x = match format.alignment {
                TitleAlignment::Left | TitleAlignment::Justify => 72.0,
                TitleAlignment::Center => (width - line_width) * 0.5,
                TitleAlignment::Right => width - 72.0 - line_width,
            };
            if format.alignment == TitleAlignment::Justify
                && index + 1 < lines.len()
                && line.split_whitespace().count() > 1
            {
                let words: Vec<_> = line.split_whitespace().collect();
                let word_width = words
                    .iter()
                    .map(|word| text_width(word, FONT_SIZE))
                    .sum::<f32>();
                let gap = ((width - 144.0 - word_width) / (words.len() - 1) as f32).max(0.0);
                let mut word_x = x;
                for word in words {
                    write_text(
                        &mut svg,
                        fonts,
                        word,
                        word_x,
                        baseline,
                        FONT_SIZE,
                        format.style,
                        Color(0, 0, 0),
                    )?;
                    word_x += text_width(word, FONT_SIZE) + gap;
                }
            } else {
                write_text(
                    &mut svg,
                    fonts,
                    line,
                    x,
                    baseline,
                    FONT_SIZE,
                    format.style,
                    Color(0, 0, 0),
                )?;
            }
            write_marks(
                &mut svg,
                x,
                baseline - 10.0,
                line_width,
                FONT_SIZE,
                format.style.underline,
                format.strikethrough,
                Color(0, 0, 0),
            );
            baseline += 12.0;
        }
    }
    svg.push_str("</svg>");
    Ok(svg.into_bytes())
}

fn render_body_page(document: &Document, page: &Page, fonts: &Fonts) -> Result<Vec<u8>> {
    let background = if document.revision_settings.pdf_page_colors {
        page.revision
            .and_then(|id| document.revisions.iter().find(|revision| revision.id == id))
            .map_or(Color(255, 255, 255), |revision| revision.color)
    } else {
        Color(255, 255, 255)
    };
    let mut svg = svg_start(page.width, page.height, background);
    let page_scene_number = page.lines.iter().find_map(|line| {
        document
            .paragraphs
            .iter()
            .find(|paragraph| {
                paragraph.id == line.paragraph && paragraph.kind == Element::SceneHeading
            })
            .and_then(|paragraph| paragraph.scene_number.as_deref())
    });
    let first_page = page.number == 1;
    if document.header_footer.show_header
        && (!first_page || document.header_footer.header_first_page)
    {
        write_header_or_footer(
            &mut svg,
            fonts,
            document,
            page,
            &document.header_footer.header,
            45.0,
            page_scene_number,
        )?;
    }
    if document.header_footer.show_footer
        && (!first_page || document.header_footer.footer_first_page)
    {
        write_header_or_footer(
            &mut svg,
            fonts,
            document,
            page,
            &document.header_footer.footer,
            page.height - 45.0,
            page_scene_number,
        )?;
    }

    for line in &page.lines {
        let size = if line.font_size > 0.0 {
            line.font_size
        } else {
            FONT_SIZE
        };
        let baseline = line.y + size * 10.0 / FONT_SIZE;
        if line.runs.is_empty() {
            if !line.text.is_empty() {
                write_text(
                    &mut svg,
                    fonts,
                    &line.text,
                    line.x,
                    baseline,
                    size,
                    line.style,
                    Color(0, 0, 0),
                )?;
                write_marks(
                    &mut svg,
                    line.x,
                    line.y,
                    text_width(&line.text, size),
                    size,
                    line.style.underline,
                    line.style.strikethrough,
                    Color(0, 0, 0),
                );
            }
        } else {
            let mut x = line.x;
            for run in &line.runs {
                let revision = run
                    .revision
                    .and_then(|id| document.revisions.iter().find(|revision| revision.id == id));
                let mut style = line.style;
                if let Some(revision) = revision {
                    style.bold |= revision.style.bold;
                    style.italic |= revision.style.italic;
                    style.underline |= revision.style.underline;
                    style.strikethrough |= revision.style.strikethrough;
                }
                let color = revision
                    .and_then(|revision| revision.text_color)
                    .unwrap_or(Color(0, 0, 0));
                write_text(&mut svg, fonts, &run.text, x, baseline, size, style, color)?;
                let run_width = text_width(&run.text, size);
                write_marks(
                    &mut svg,
                    x,
                    line.y,
                    run_width,
                    size,
                    style.underline,
                    style.strikethrough,
                    color,
                );
                x += run_width;
            }
        }
        if let Some(id) = line.revision {
            let mark = document
                .revisions
                .iter()
                .find(|revision| revision.id == id)
                .map_or("*", |revision| revision.mark.as_str());
            write_text(
                &mut svg,
                fonts,
                mark,
                document.revision_settings.mark_location * 72.0,
                baseline,
                FONT_SIZE,
                TextStyle::default(),
                Color(0, 0, 0),
            )?;
        }
    }
    svg.push_str("</svg>");
    Ok(svg.into_bytes())
}

fn svg_start(width: f32, height: f32, background: Color) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width:.3}pt\" height=\"{height:.3}pt\" viewBox=\"0 0 {width:.3} {height:.3}\"><rect width=\"100%\" height=\"100%\" fill=\"{}\"/>",
        color_hex(background)
    )
}

fn write_text(
    svg: &mut String,
    fonts: &Fonts,
    text: &str,
    x: f32,
    baseline: f32,
    size: f32,
    style: TextStyle,
    color: Color,
) -> Result<f32> {
    let face = fonts.face(style);
    let scale = size / f32::from(face.units_per_em());
    let mut outline = SvgGlyphOutline::new(x, baseline, scale);
    let mut advance = 0.0;
    for character in text.chars() {
        if character.is_control() {
            continue;
        }
        let glyph = face.glyph_index(character).ok_or_else(|| {
            Error::Invalid(format!(
                "Scrupulous Screenplay Sans does not contain U+{:04X} ({character}); SVG export stopped to avoid losing text",
                character as u32
            ))
        })?;
        outline.origin_x = x + advance;
        face.outline_glyph(glyph, &mut outline);
        advance +=
            CHAR_WIDTH * size / FONT_SIZE * UnicodeWidthChar::width(character).unwrap_or(1) as f32;
    }
    if !outline.path.is_empty() {
        append_fmt(
            svg,
            format_args!(
                "<path fill=\"{}\" d=\"{}\"/>",
                color_hex(color),
                outline.path
            ),
        );
    }
    Ok(advance)
}

fn text_width(text: &str, size: f32) -> f32 {
    text.chars()
        .filter(|character| !character.is_control())
        .map(|character| UnicodeWidthChar::width(character).unwrap_or(1) as f32)
        .sum::<f32>()
        * CHAR_WIDTH
        * size
        / FONT_SIZE
}

fn write_marks(
    svg: &mut String,
    x: f32,
    top: f32,
    width: f32,
    size: f32,
    underline: bool,
    strikethrough: bool,
    color: Color,
) {
    let color = color_hex(color);
    for (enabled, y) in [
        (underline, top + 11.5 * size / FONT_SIZE),
        (strikethrough, top + 5.5 * size / FONT_SIZE),
    ] {
        if enabled {
            append_fmt(
                svg,
                format_args!(
                    "<path d=\"M{x:.3} {y:.3}h{width:.3}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"0.5\"/>",
                ),
            );
        }
    }
}

fn color_hex(color: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", color.0, color.1, color.2)
}

fn write_header_or_footer(
    svg: &mut String,
    fonts: &Fonts,
    document: &Document,
    page: &Page,
    template: &str,
    baseline: f32,
    page_scene_number: Option<&str>,
) -> Result<()> {
    if template.trim().is_empty() {
        return Ok(());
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
    for (index, text) in values.into_iter().enumerate() {
        if text.trim().is_empty() {
            continue;
        }
        let width = text_width(&text, FONT_SIZE);
        let x = match index {
            0 => 54.0,
            1 => (page.width - width) * 0.5,
            _ => page.width - 72.0 - width,
        };
        write_text(
            svg,
            fonts,
            &text,
            x,
            baseline,
            FONT_SIZE,
            TextStyle::default(),
            Color(0, 0, 0),
        )?;
    }
    Ok(())
}

fn expand_page_tokens(
    template: &str,
    document: &Document,
    page: &Page,
    page_scene_number: Option<&str>,
) -> String {
    let mut text = template.to_owned();
    for token in ["{{Page}}", "{{Page #}}", "{{Label}}"] {
        text = text.replace(token, &page.label);
    }
    let title = document.title_page.title.trim();
    for token in ["{{Title}}", "{{File Name}}", "{{FileName}}"] {
        text = text.replace(token, title);
    }
    text = text.replace("{{Author}}", document.title_page.author.trim());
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
