//! SVG artwork import for editable Scrupulous storyboard drawings.
use crate::{Error, Result};
use quick_xml::{Reader, events::Event};
use scrupulous_studio_doc::{BezierHandles, Color, DrawingTool, MAX_FILE_BYTES, VectorShape};
use std::sync::{Arc, OnceLock};

const CANVAS_WIDTH: f32 = 640.0;
const CANVAS_HEIGHT: f32 = 360.0;
const MAX_XML_EVENTS: usize = 100_000;
const MAX_XML_DEPTH: usize = 64;
const MAX_SHAPES: usize = 10_000;
const MAX_POINTS_PER_SHAPE: usize = 4_096;

#[derive(Clone, Debug)]
pub struct StoryboardSvgImport {
    pub shapes: Vec<VectorShape>,
    pub warnings: Vec<String>,
}

#[derive(Default)]
struct ImportNotes {
    omitted_images: usize,
    approximated_paints: usize,
    different_paint_opacity: usize,
    compound_paths: usize,
    unsupported_effects: usize,
    deep_groups: bool,
    clamped_strokes: usize,
}

#[derive(Clone, Copy)]
struct Paint {
    color: Color,
    opacity: f32,
}

struct Subpath {
    points: Vec<[f32; 2]>,
    handles: Vec<BezierHandles>,
    closed: bool,
}

impl Subpath {
    fn new() -> Self {
        Self {
            points: Vec::new(),
            handles: Vec::new(),
            closed: false,
        }
    }

    fn add_point(&mut self, point: [f32; 2], incoming: Option<[f32; 2]>) -> Result<()> {
        if self.points.len() >= MAX_POINTS_PER_SHAPE {
            return Err(invalid("an SVG path exceeds the 4096 point limit"));
        }
        self.points.push(point);
        self.handles.push(BezierHandles {
            incoming,
            ..Default::default()
        });
        Ok(())
    }
}

fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(format!("Invalid SVG: {}", message.into()))
}

/// Validate XML size, nesting and document type before handing untrusted markup to the SVG parser.
fn preflight(bytes: &[u8]) -> Result<usize> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(invalid("file exceeds 16 MiB"));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| invalid("file is not UTF-8 XML"))?;
    let mut reader = Reader::from_str(text.trim_start_matches('\u{feff}'));
    reader.config_mut().check_comments = true;
    let mut depth = 0usize;
    let mut events = 0usize;
    let mut root_seen = false;
    let mut image_elements = 0usize;
    loop {
        match reader
            .read_event()
            .map_err(|error| invalid(error.to_string()))?
        {
            Event::Start(element) => {
                events += 1;
                if events > MAX_XML_EVENTS || depth >= MAX_XML_DEPTH {
                    return Err(invalid("XML structure limit exceeded"));
                }
                if depth == 0 {
                    if element.local_name().as_ref() != "svg" || root_seen {
                        return Err(invalid("root element must be <svg>"));
                    }
                    root_seen = true;
                }
                if element.local_name().as_ref() == "image" {
                    image_elements += 1;
                }
                depth += 1;
            }
            Event::Empty(element) => {
                events += 1;
                if events > MAX_XML_EVENTS || depth >= MAX_XML_DEPTH {
                    return Err(invalid("XML structure limit exceeded"));
                }
                if depth == 0 {
                    if element.local_name().as_ref() != "svg" || root_seen {
                        return Err(invalid("root element must be <svg>"));
                    }
                    root_seen = true;
                }
                if element.local_name().as_ref() == "image" {
                    image_elements += 1;
                }
            }
            Event::End(_) => {
                depth = depth
                    .checked_sub(1)
                    .ok_or_else(|| invalid("unexpected closing tag"))?;
            }
            Event::DocType(_) => {
                return Err(invalid("DOCTYPE and entity declarations are not allowed"));
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !root_seen || depth != 0 {
        return Err(invalid("incomplete SVG document"));
    }
    Ok(image_elements)
}

fn svg_options() -> &'static usvg::Options {
    static OPTIONS: OnceLock<usvg::Options> = OnceLock::new();
    OPTIONS.get_or_init(|| usvg::Options {
        font_family: "Scrupulous Screenplay".into(),
        ..Default::default()
    })
}

fn svg_font_resolver() -> &'static usvg::FontdbResolver {
    static RESOLVER: OnceLock<usvg::FontdbResolver> = OnceLock::new();
    RESOLVER.get_or_init(|| {
        usvg::FontdbResolver::new(|| {
            let mut fontdb = usvg::fontdb::Database::new();
            for (collection, aliases, register_bold) in [
                (
                    scrupulous_studio_fonts::REGULAR.bytes,
                    &[
                        "Scrupulous Screenplay",
                        "Scrupulous Mono",
                        "Scrupulous-Mono",
                        "Courier Prime",
                    ][..],
                    false,
                ),
                (
                    scrupulous_studio_fonts::SANS_REGULAR.bytes,
                    &[
                        "Scrupulous Screenplay Sans",
                        "Scrupulous Sans",
                        "Scrupulous-Sans",
                        "Courier Prime Sans",
                    ][..],
                    false,
                ),
                (
                    scrupulous_studio_fonts::NOVEL_VARIABLE_UPRIGHT.bytes,
                    &["Scrupulous Novel", "Scrupulous Book"][..],
                    true,
                ),
                (
                    scrupulous_studio_fonts::NOVEL_SANS_VARIABLE_UPRIGHT.bytes,
                    &["Scrupulous Novel Sans"][..],
                    true,
                ),
            ] {
                for id in
                    fontdb.load_font_source(usvg::fontdb::Source::Binary(Arc::new(collection)))
                {
                    if let Some(mut face) = fontdb.face(id).cloned() {
                        // Preserve text in existing SVGs that use a legacy font family name.
                        face.families.extend(aliases.iter().map(|&name| {
                            (name.into(), usvg::fontdb::Language::English_UnitedStates)
                        }));
                        fontdb.remove_face(id);
                        fontdb.push_face_info(face.clone());
                        if register_bold {
                            // Prefer the bundled variable face for bold SVG manuscript text.
                            face.weight = usvg::fontdb::Weight::BOLD;
                            fontdb.push_face_info(face);
                        }
                    }
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            fontdb.load_system_fonts();
            fontdb
        })
    })
}

fn svg_resolvers() -> &'static usvg::Resolvers<'static> {
    static RESOLVERS: OnceLock<usvg::Resolvers<'static>> = OnceLock::new();
    RESOLVERS.get_or_init(|| usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_data: Box::new(|_, _, _, _| None),
            resolve_string: Box::new(|_, _, _| None),
        },
        font: svg_font_resolver(),
    })
}

/// Rasterize an SVG to a transparent PNG while preserving its aspect ratio.
///
/// The SVG is bounded and checked as XML before parsing. External resources are disabled by
/// `svg_options`, so rendering a document image never reads files or URLs from the SVG.
pub fn render_svg_to_png(bytes: &[u8], max_dimension: u32) -> Result<Vec<u8>> {
    use image::ImageEncoder as _;

    if max_dimension == 0 {
        return Err(invalid("render size must be positive"));
    }
    preflight(bytes)?;
    let tree = usvg::Tree::from_data(bytes, svg_options(), svg_resolvers())
        .map_err(|error| invalid(format!("could not parse document ({error})")))?;
    let size = tree.size();
    let (width, height) = (size.width(), size.height());
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return Err(invalid("viewBox or dimensions must be positive and finite"));
    }
    let max_dimension = max_dimension.min(4096);
    let scale = max_dimension as f32 / width.max(height);
    let pixel_width = (width * scale).round().clamp(1.0, max_dimension as f32) as u32;
    let pixel_height = (height * scale).round().clamp(1.0, max_dimension as f32) as u32;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(pixel_width, pixel_height)
        .ok_or_else(|| invalid("render dimensions are too large"))?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );

    let rgba = pixmap.take_demultiplied();
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(
            &rgba,
            pixel_width,
            pixel_height,
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|error| invalid(format!("could not encode rendered image ({error})")))?;
    Ok(png)
}

fn point_to_panel(
    point: usvg::tiny_skia_path::Point,
    transform: usvg::Transform,
    scale: f32,
    offset: [f32; 2],
) -> Result<[f32; 2]> {
    let x = transform.sx * point.x + transform.kx * point.y + transform.tx;
    let y = transform.ky * point.x + transform.sy * point.y + transform.ty;
    let panel_x = (x * scale + offset[0]) / CANVAS_WIDTH;
    let panel_y = (y * scale + offset[1]) / CANVAS_HEIGHT;
    if !panel_x.is_finite()
        || !panel_y.is_finite()
        || !(-4.0..=5.0).contains(&panel_x)
        || !(-4.0..=5.0).contains(&panel_y)
    {
        return Err(invalid("artwork is outside the supported drawing area"));
    }
    Ok([panel_x, panel_y])
}

fn resolve_paint(paint: &usvg::Paint, opacity: f32, notes: &mut ImportNotes) -> Option<Paint> {
    let color = match paint {
        usvg::Paint::Color(color) => Color(color.red, color.green, color.blue),
        usvg::Paint::LinearGradient(gradient) => {
            notes.approximated_paints += 1;
            let stop = gradient.stops().first()?;
            let color = stop.color();
            Color(color.red, color.green, color.blue)
        }
        usvg::Paint::RadialGradient(gradient) => {
            notes.approximated_paints += 1;
            let stop = gradient.stops().first()?;
            let color = stop.color();
            Color(color.red, color.green, color.blue)
        }
        usvg::Paint::Pattern(_) => {
            notes.approximated_paints += 1;
            return None;
        }
    };
    Some(Paint { color, opacity })
}

fn push_subpath(
    subpath: Subpath,
    fill: Option<Paint>,
    stroke: Option<Paint>,
    stroke_width: f32,
    opacity: f32,
    notes: &mut ImportNotes,
    shapes: &mut Vec<VectorShape>,
) -> Result<()> {
    if subpath.points.len() < 2 {
        return Ok(());
    }
    if shapes.len() >= MAX_SHAPES {
        return Err(invalid("drawing exceeds the 10000 shape limit"));
    }
    if let (Some(fill), Some(stroke)) = (fill, stroke)
        && (fill.opacity - stroke.opacity).abs() > f32::EPSILON
    {
        notes.different_paint_opacity += 1;
    }
    let shape_opacity = opacity * fill.or(stroke).map_or(1.0, |paint| paint.opacity);
    let closed = subpath.closed || fill.is_some();
    shapes.push(VectorShape {
        tool: DrawingTool::Bezier,
        points: subpath.points,
        color: stroke
            .or(fill)
            .map_or(Color(25, 28, 32), |paint| paint.color),
        width: stroke_width,
        handles: subpath.handles,
        closed,
        fill: fill.map(|paint| paint.color),
        opacity: shape_opacity.clamp(0.0, 1.0),
        ..Default::default()
    });
    Ok(())
}

fn import_path(
    path: &usvg::Path,
    scale: f32,
    offset: [f32; 2],
    inherited_opacity: f32,
    notes: &mut ImportNotes,
    shapes: &mut Vec<VectorShape>,
) -> Result<()> {
    if !path.is_visible() || path.data().is_empty() {
        return Ok(());
    }
    let fill = path
        .fill()
        .and_then(|fill| resolve_paint(fill.paint(), fill.opacity().get(), notes));
    let stroke = path
        .stroke()
        .and_then(|stroke| resolve_paint(stroke.paint(), stroke.opacity().get(), notes));
    if fill.is_none() && stroke.is_none() {
        return Ok(());
    }
    let transform = path.abs_transform();
    let transform_scale = (transform.sx * transform.sy - transform.kx * transform.ky)
        .abs()
        .sqrt();
    if !transform_scale.is_finite() {
        return Err(invalid("path has an invalid transform"));
    }
    let mut stroke_width = path
        .stroke()
        .filter(|_| stroke.is_some())
        .map_or(0.0, |stroke| stroke.width().get() * transform_scale * scale);
    if !stroke_width.is_finite() || stroke_width < 0.0 {
        return Err(invalid("path has an invalid stroke width"));
    }
    if stroke_width > 40.0 {
        stroke_width = 40.0;
        notes.clamped_strokes += 1;
    }
    let opacity = inherited_opacity;
    let mut subpath = Subpath::new();
    let mut subpath_count = 0usize;
    for segment in path.data().segments() {
        use usvg::tiny_skia_path::PathSegment as Segment;
        match segment {
            Segment::MoveTo(point) => {
                push_subpath(subpath, fill, stroke, stroke_width, opacity, notes, shapes)?;
                subpath = Subpath::new();
                subpath.add_point(point_to_panel(point, transform, scale, offset)?, None)?;
                subpath_count += 1;
            }
            Segment::LineTo(point) => {
                subpath.add_point(point_to_panel(point, transform, scale, offset)?, None)?;
            }
            Segment::QuadTo(control, point) => {
                let end = point_to_panel(point, transform, scale, offset)?;
                let control = point_to_panel(control, transform, scale, offset)?;
                if let Some(start) = subpath.points.last().copied()
                    && let Some(handle) = subpath.handles.last_mut()
                {
                    handle.outgoing = Some([
                        start[0] + (control[0] - start[0]) * (2.0 / 3.0),
                        start[1] + (control[1] - start[1]) * (2.0 / 3.0),
                    ]);
                }
                subpath.add_point(
                    end,
                    Some([
                        end[0] + (control[0] - end[0]) * (2.0 / 3.0),
                        end[1] + (control[1] - end[1]) * (2.0 / 3.0),
                    ]),
                )?;
            }
            Segment::CubicTo(control1, control2, point) => {
                let end = point_to_panel(point, transform, scale, offset)?;
                let control1 = point_to_panel(control1, transform, scale, offset)?;
                let control2 = point_to_panel(control2, transform, scale, offset)?;
                if let Some(handle) = subpath.handles.last_mut() {
                    handle.outgoing = Some(control1);
                }
                subpath.add_point(end, Some(control2))?;
            }
            Segment::Close => subpath.closed = true,
        }
    }
    push_subpath(subpath, fill, stroke, stroke_width, opacity, notes, shapes)?;
    if subpath_count > 1 {
        notes.compound_paths += 1;
    }
    Ok(())
}

fn import_group(
    group: &usvg::Group,
    depth: usize,
    scale: f32,
    offset: [f32; 2],
    inherited_opacity: f32,
    notes: &mut ImportNotes,
    shapes: &mut Vec<VectorShape>,
) -> Result<()> {
    if depth > MAX_XML_DEPTH {
        notes.deep_groups = true;
        return Ok(());
    }
    if group.clip_path().is_some() || group.mask().is_some() || !group.filters().is_empty() {
        notes.unsupported_effects += 1;
    }
    for node in group.children() {
        match node {
            usvg::Node::Path(path) => {
                import_path(path, scale, offset, inherited_opacity, notes, shapes)?;
            }
            usvg::Node::Group(child) => {
                import_group(
                    child,
                    depth + 1,
                    scale,
                    offset,
                    inherited_opacity * child.opacity().get(),
                    notes,
                    shapes,
                )?;
            }
            usvg::Node::Text(text) => {
                import_group(
                    text.flattened(),
                    depth + 1,
                    scale,
                    offset,
                    inherited_opacity,
                    notes,
                    shapes,
                )?;
            }
            usvg::Node::Image(_) => {}
        }
    }
    Ok(())
}

/// Parse vector artwork into editable storyboard paths. SVG images are omitted, gradients use
/// their first stop as a solid color, and individual subpaths become independent objects.
pub fn read_storyboard_drawing(bytes: &[u8]) -> Result<StoryboardSvgImport> {
    let image_elements = preflight(bytes)?;
    let tree = usvg::Tree::from_data(bytes, svg_options(), svg_resolvers())
        .map_err(|error| invalid(format!("could not parse document ({error})")))?;
    let size = tree.size();
    let (width, height) = (size.width(), size.height());
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return Err(invalid("viewBox or dimensions must be positive and finite"));
    }
    let scale = (CANVAS_WIDTH / width).min(CANVAS_HEIGHT / height);
    if !scale.is_finite() || scale <= 0.0 {
        return Err(invalid("dimensions are outside the supported range"));
    }
    let offset = [
        (CANVAS_WIDTH - width * scale) * 0.5,
        (CANVAS_HEIGHT - height * scale) * 0.5,
    ];
    let mut notes = ImportNotes {
        omitted_images: image_elements,
        ..Default::default()
    };
    let mut shapes = Vec::new();
    import_group(tree.root(), 0, scale, offset, 1.0, &mut notes, &mut shapes)?;
    if shapes.is_empty() {
        return Err(invalid("no supported vector paths were found"));
    }
    let mut warnings = Vec::new();
    if notes.omitted_images > 0 {
        warnings.push(format!(
            "{} embedded or linked image(s) were omitted.",
            notes.omitted_images
        ));
    }
    if notes.approximated_paints > 0 {
        warnings.push(format!(
            "{} gradient or pattern paint(s) were simplified to solid colors or omitted.",
            notes.approximated_paints
        ));
    }
    if notes.different_paint_opacity > 0 {
        warnings.push(format!(
            "{} path(s) use different fill and stroke opacity; one opacity was applied to both.",
            notes.different_paint_opacity
        ));
    }
    if notes.compound_paths > 0 {
        warnings.push(format!(
            "{} path(s) contain multiple subpaths; each subpath was imported as a separate object.",
            notes.compound_paths
        ));
    }
    if notes.unsupported_effects > 0 {
        warnings.push(format!(
            "{} group(s) use clipping, masks, or filters that are not represented in storyboard drawings.",
            notes.unsupported_effects
        ));
    }
    if notes.deep_groups {
        warnings.push("Objects nested more than 64 groups deep were omitted.".into());
    }
    if notes.clamped_strokes > 0 {
        warnings.push(format!(
            "{} stroke width(s) were capped at 40 drawing units.",
            notes.clamped_strokes
        ));
    }
    Ok(StoryboardSvgImport { shapes, warnings })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn storyboard_svg_text_uses_novel_variations_and_accepts_the_legacy_book_name() {
        let import = |family, style, weight| {
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 640 360">
                <text x="40" y="100" font-family="{family}" font-size="48"
                    font-style="{style}" font-weight="{weight}">A</text></svg>"#
            );
            read_storyboard_drawing(svg.as_bytes()).unwrap()
        };
        let width = |result: StoryboardSvgImport| {
            let (left, right) = result.shapes.iter().flat_map(|shape| &shape.points).fold(
                (f32::INFINITY, f32::NEG_INFINITY),
                |(left, right), point| (left.min(point[0]), right.max(point[0])),
            );
            right - left
        };
        for family in [
            "Scrupulous Novel",
            "Scrupulous Novel Sans",
            "Scrupulous Book",
        ] {
            for style in ["normal", "italic"] {
                let [regular, medium, bold] =
                    [400, 500, 700].map(|weight| width(import(family, style, weight)));
                assert!(
                    regular < medium && medium < bold,
                    "{family} {style}: {regular}, {medium}, {bold}"
                );
            }
        }
        assert_ne!(
            import("Scrupulous Novel", "normal", 700).shapes[0].points,
            import("Scrupulous Novel", "italic", 700).shapes[0].points
        );
    }
}
